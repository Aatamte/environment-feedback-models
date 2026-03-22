use crate::adapters::{Adapter, ImportResult};
use crate::db::Db;
use crate::error::{EfmError, Result};
use crate::models::{TraceAction, TraceOutcome};
use std::io::BufRead;
use std::path::Path;
use tracing::info;

/// Adapter for Claude Code agent traces.
pub struct ClaudeCodeAdapter;

impl Adapter for ClaudeCodeAdapter {
    fn name(&self) -> &str {
        "claude-code"
    }

    fn ingest(&self, db: &Db, input: &serde_json::Value) -> Result<()> {
        let session_id = get_or_create_session(db)?;
        let (action, outcome) = parse_hook_input(input);
        db.insert_trace(&session_id, &action, outcome.as_ref())?;
        Ok(())
    }

    fn import_transcript(&self, db: &Db, path: &Path) -> Result<ImportResult> {
        let file = std::fs::File::open(path)?;
        let reader = std::io::BufReader::new(file);

        let mut session_id: Option<String> = None;
        let mut count: u64 = 0;

        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }

            let value: serde_json::Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => continue,
            };

            // Extract or create session from the first line that has a sessionId.
            if session_id.is_none() {
                if let Some(sid) = value.get("sessionId").and_then(|v| v.as_str()) {
                    let started_at = value
                        .get("timestamp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("2026-01-01T00:00:00Z");
                    db.create_session_with_id(sid, "claude-code", started_at, None)?;
                    session_id = Some(sid.to_string());
                }
            }

            let Some(ref sid) = session_id else {
                continue;
            };

            let timestamp = value
                .get("timestamp")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            let actions = parse_transcript_line(&value);
            for (action, outcome) in &actions {
                if timestamp.is_empty() {
                    db.insert_trace(sid, action, outcome.as_ref())?;
                } else {
                    db.insert_trace_at(sid, timestamp, action, outcome.as_ref())?;
                }
                count += 1;
            }
        }

        let sid = session_id.unwrap_or_default();
        info!("imported {count} traces from {}", path.display());

        Ok(ImportResult {
            session_id: sid,
            traces_imported: count,
        })
    }

    fn find_latest_transcript(&self, project_root: &Path) -> Result<std::path::PathBuf> {
        find_latest_transcript(project_root)
    }
}

/// Parse a Claude Code hook input JSON into a typed TraceAction + outcome.
fn parse_hook_input(input: &serde_json::Value) -> (TraceAction, Option<TraceOutcome>) {
    // Handle UserPromptSubmit events: { "hook_event_name": "UserPromptSubmit", "prompt": "..." }
    if input
        .get("hook_event_name")
        .and_then(|v| v.as_str())
        == Some("UserPromptSubmit")
    {
        let content = input
            .get("prompt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        return (TraceAction::UserMessage { content }, None);
    }

    // Default: PostToolUse events with tool_name / tool_input / tool_response.
    let tool_name = input
        .get("tool_name")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    let tool_input = input
        .get("tool_input")
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    let outcome = input
        .get("tool_response")
        .and_then(|r| r.get("success"))
        .and_then(|v| v.as_bool())
        .map(|b| {
            if b {
                TraceOutcome::Success
            } else {
                TraceOutcome::Failure
            }
        });

    let action = TraceAction::ToolCall {
        tool: tool_name.to_string(),
        input: tool_input,
    };

    (action, outcome)
}

/// Parse a single JSONL line from a Claude Code transcript into trace(s).
pub fn parse_transcript_line(line: &serde_json::Value) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let msg_type = line.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match msg_type {
        "user" => {
            let content = extract_text_content(line);
            if content.is_empty() {
                return vec![];
            }
            vec![(TraceAction::UserMessage { content }, None)]
        }
        "assistant" => parse_assistant_content(line),
        _ => vec![], // skip file-history-snapshot, etc.
    }
}

/// Parse assistant message content blocks into trace actions.
fn parse_assistant_content(line: &serde_json::Value) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let content = line
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_array());

    let Some(blocks) = content else {
        return vec![];
    };

    let mut actions = Vec::new();

    for block in blocks {
        let block_type = block.get("type").and_then(|v| v.as_str()).unwrap_or("");

        match block_type {
            "text" => {
                let text = block.get("text").and_then(|v| v.as_str()).unwrap_or("");
                if !text.is_empty() {
                    actions.push((
                        TraceAction::AssistantMessage {
                            content: text.to_string(),
                        },
                        None,
                    ));
                }
            }
            "tool_use" => {
                let tool = block
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let input = block
                    .get("input")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                actions.push((TraceAction::ToolCall { tool, input }, None));
            }
            "tool_result" => {
                let tool = block
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let output = block
                    .get("content")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                actions.push((
                    TraceAction::ToolResult { tool, output },
                    Some(TraceOutcome::Success),
                ));
            }
            "thinking" => {
                let content = block
                    .get("thinking")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !content.is_empty() {
                    actions.push((TraceAction::Thinking { content }, None));
                }
            }
            _ => {}
        }
    }

    actions
}

/// Extract text content from a user message.
fn extract_text_content(line: &serde_json::Value) -> String {
    let content = line.get("message").and_then(|m| m.get("content"));

    match content {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|block| {
                if block.get("type").and_then(|v| v.as_str()) == Some("text") {
                    block.get("text").and_then(|v| v.as_str()).map(String::from)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Find the most recent transcript file for the current project.
pub fn find_latest_transcript(project_root: &Path) -> Result<std::path::PathBuf> {
    let home = std::env::var("HOME").map_err(|_| EfmError::Server("HOME not set".into()))?;
    let claude_projects = Path::new(&home).join(".claude").join("projects");

    // Claude Code sanitizes the path: /Users/foo/my-project -> -Users-foo-my-project
    let sanitized = project_root
        .to_string_lossy()
        .replace('/', "-")
        .trim_start_matches('-')
        .to_string();
    let project_dir = claude_projects.join(format!("-{sanitized}"));

    if !project_dir.exists() {
        return Err(EfmError::Server(format!(
            "no Claude Code project data found at {}",
            project_dir.display()
        )));
    }

    // Find the most recent .jsonl file.
    let mut latest: Option<(std::path::PathBuf, std::time::SystemTime)> = None;
    for entry in std::fs::read_dir(&project_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "jsonl") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    let dominated = match &latest {
                        None => true,
                        Some((_, t)) => modified > *t,
                    };
                    if dominated {
                        latest = Some((path, modified));
                    }
                }
            }
        }
    }

    latest
        .map(|(p, _)| p)
        .ok_or_else(|| EfmError::Server("no transcript files found".into()))
}

/// Get the most recent open session for claude-code, or create one.
fn get_or_create_session(db: &Db) -> Result<String> {
    let sessions = db.list_sessions(1)?;
    if let Some(session) = sessions.first() {
        if session.adapter == "claude-code" && session.ended_at.is_none() {
            return Ok(session.id.clone());
        }
    }
    db.create_session("claude-code", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ingest_tool_call() {
        let db = Db::open_memory().unwrap();
        let adapter = ClaudeCodeAdapter;

        let input = serde_json::json!({
            "tool_name": "Edit",
            "tool_input": {"file_path": "src/main.rs"},
            "tool_response": {"success": true}
        });

        adapter.ingest(&db, &input).unwrap();

        let sessions = db.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);

        let traces = db.get_traces(&sessions[0].id).unwrap();
        assert_eq!(traces.len(), 1);
        match &traces[0].action {
            TraceAction::ToolCall { tool, .. } => assert_eq!(tool, "Edit"),
            other => panic!("expected ToolCall, got {other:?}"),
        }
        assert_eq!(traces[0].outcome, Some(TraceOutcome::Success));
    }

    #[test]
    fn ingest_user_prompt_submit() {
        let db = Db::open_memory().unwrap();
        let adapter = ClaudeCodeAdapter;

        let input = serde_json::json!({
            "session_id": "abc123",
            "transcript_path": "/tmp/test.jsonl",
            "cwd": "/Users/test/project",
            "permission_mode": "default",
            "hook_event_name": "UserPromptSubmit",
            "prompt": "fix the bug please"
        });

        adapter.ingest(&db, &input).unwrap();

        let sessions = db.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);

        let traces = db.get_traces(&sessions[0].id).unwrap();
        assert_eq!(traces.len(), 1);
        match &traces[0].action {
            TraceAction::UserMessage { content } => assert_eq!(content, "fix the bug please"),
            other => panic!("expected UserMessage, got {other:?}"),
        }
        assert_eq!(traces[0].outcome, None);
    }

    #[test]
    fn parse_user_transcript_line() {
        let line = serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": "fix the bug please"}
        });
        let actions = parse_transcript_line(&line);
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::UserMessage { content } => assert_eq!(content, "fix the bug please"),
            other => panic!("expected UserMessage, got {other:?}"),
        }
    }

    #[test]
    fn parse_assistant_text_line() {
        let line = serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{"type": "text", "text": "I'll fix that now."}]
            }
        });
        let actions = parse_transcript_line(&line);
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::AssistantMessage { content } => {
                assert_eq!(content, "I'll fix that now.")
            }
            other => panic!("expected AssistantMessage, got {other:?}"),
        }
    }

    #[test]
    fn parse_assistant_tool_use_line() {
        let line = serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{
                    "type": "tool_use",
                    "name": "Bash",
                    "input": {"command": "cargo test"}
                }]
            }
        });
        let actions = parse_transcript_line(&line);
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::ToolCall { tool, input } => {
                assert_eq!(tool, "Bash");
                assert_eq!(input["command"], "cargo test");
            }
            other => panic!("expected ToolCall, got {other:?}"),
        }
    }

    #[test]
    fn parse_thinking_line() {
        let line = serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{"type": "thinking", "thinking": "Let me analyze this..."}]
            }
        });
        let actions = parse_transcript_line(&line);
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::Thinking { content } => assert_eq!(content, "Let me analyze this..."),
            other => panic!("expected Thinking, got {other:?}"),
        }
    }

    #[test]
    fn skip_file_history_snapshot() {
        let line = serde_json::json!({"type": "file-history-snapshot"});
        assert!(parse_transcript_line(&line).is_empty());
    }

    #[test]
    fn skip_empty_thinking() {
        let line = serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{"type": "thinking", "thinking": ""}]
            }
        });
        assert!(parse_transcript_line(&line).is_empty());
    }
}
