use crate::adapters::{Adapter, ImportResult};
use crate::db::Db;
use crate::error::{EfmError, Result};
use crate::models::{TraceAction, TraceOutcome};
use std::collections::HashMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use tracing::info;

/// Adapter for Codex session transcripts.
pub struct CodexAdapter;

impl Adapter for CodexAdapter {
    fn name(&self) -> &str {
        "codex"
    }

    fn ingest(&self, db: &Db, input: &serde_json::Value) -> Result<()> {
        let session_id = get_or_create_session(db)?;
        let timestamp = input
            .get("timestamp")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let actions = parse_session_line(input, &mut HashMap::new());

        for (action, outcome) in &actions {
            if timestamp.is_empty() {
                db.insert_trace(&session_id, action, outcome.as_ref())?;
            } else {
                db.insert_trace_at(&session_id, timestamp, action, outcome.as_ref())?;
            }
        }

        Ok(())
    }

    fn import_transcript(&self, db: &Db, path: &Path) -> Result<ImportResult> {
        let file = std::fs::File::open(path)?;
        let reader = std::io::BufReader::new(file);

        let mut session_id: Option<String> = None;
        let mut count: u64 = 0;
        let mut pending_calls = HashMap::new();

        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }

            let value: serde_json::Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => continue,
            };

            if session_id.is_none()
                && value.get("type").and_then(|v| v.as_str()) == Some("session_meta")
            {
                if let Some(payload) = value.get("payload") {
                    if let Some(sid) = payload.get("id").and_then(|v| v.as_str()) {
                        let started_at = payload
                            .get("timestamp")
                            .and_then(|v| v.as_str())
                            .or_else(|| value.get("timestamp").and_then(|v| v.as_str()))
                            .unwrap_or("2026-01-01T00:00:00Z");
                        let metadata = session_metadata(payload);
                        db.create_session_with_id(sid, "codex", started_at, metadata.as_ref())?;
                        session_id = Some(sid.to_string());
                    }
                }
            }

            let Some(ref sid) = session_id else {
                continue;
            };

            let timestamp = value
                .get("timestamp")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            let actions = parse_session_line(&value, &mut pending_calls);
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

    fn find_latest_transcript(&self, project_root: &Path) -> Result<PathBuf> {
        find_latest_transcript(project_root)
    }
}

fn parse_session_line(
    line: &serde_json::Value,
    pending_calls: &mut HashMap<String, String>,
) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    match line.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "response_item" => parse_response_item(line.get("payload"), pending_calls),
        _ => vec![],
    }
}

fn parse_response_item(
    payload: Option<&serde_json::Value>,
    pending_calls: &mut HashMap<String, String>,
) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let Some(payload) = payload else {
        return vec![];
    };

    match payload.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "message" => parse_message(payload),
        "reasoning" => parse_reasoning(payload),
        "function_call" => parse_function_call(payload, pending_calls),
        "function_call_output" => parse_function_call_output(payload, pending_calls),
        _ => vec![],
    }
}

fn parse_message(payload: &serde_json::Value) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let role = payload.get("role").and_then(|v| v.as_str()).unwrap_or("");
    let content = payload
        .get("content")
        .and_then(|v| v.as_array())
        .map(|items| extract_message_text(items))
        .unwrap_or_default();

    if content.is_empty() {
        return vec![];
    }

    let action = match role {
        "user" => TraceAction::UserMessage { content },
        "assistant" => TraceAction::AssistantMessage { content },
        _ => return vec![],
    };

    vec![(action, None)]
}

fn parse_reasoning(payload: &serde_json::Value) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let mut chunks = Vec::new();

    if let Some(summary) = payload.get("summary").and_then(|v| v.as_array()) {
        for item in summary {
            if item.get("type").and_then(|v| v.as_str()) == Some("summary_text") {
                if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                    if !text.is_empty() {
                        chunks.push(text.to_string());
                    }
                }
            }
        }
    }

    if let Some(content) = payload.get("content").and_then(|v| v.as_str()) {
        if !content.is_empty() {
            chunks.push(content.to_string());
        }
    }

    let content = chunks.join("\n");
    if content.is_empty() {
        return vec![];
    }

    vec![(TraceAction::Thinking { content }, None)]
}

fn parse_function_call(
    payload: &serde_json::Value,
    pending_calls: &mut HashMap<String, String>,
) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let tool = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let input = payload
        .get("arguments")
        .and_then(|v| v.as_str())
        .map(parse_json_or_string)
        .unwrap_or(serde_json::Value::Null);

    if let Some(call_id) = payload.get("call_id").and_then(|v| v.as_str()) {
        pending_calls.insert(call_id.to_string(), tool.clone());
    }

    vec![(TraceAction::ToolCall { tool, input }, None)]
}

fn parse_function_call_output(
    payload: &serde_json::Value,
    pending_calls: &mut HashMap<String, String>,
) -> Vec<(TraceAction, Option<TraceOutcome>)> {
    let call_id = payload
        .get("call_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let tool = pending_calls
        .get(call_id)
        .cloned()
        .unwrap_or_else(|| "unknown".to_string());
    let output = payload
        .get("output")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let outcome = parse_tool_outcome(payload.get("output").and_then(|v| v.as_str()));

    vec![(TraceAction::ToolResult { tool, output }, outcome)]
}

fn parse_tool_outcome(output: Option<&str>) -> Option<TraceOutcome> {
    let output = output?;
    if output.contains("Process exited with code 0") {
        Some(TraceOutcome::Success)
    } else if output.contains("Process exited with code") {
        Some(TraceOutcome::Failure)
    } else {
        None
    }
}

fn extract_message_text(content: &[serde_json::Value]) -> String {
    content
        .iter()
        .filter_map(|item| {
            let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match item_type {
                "input_text" | "output_text" | "text" => {
                    item.get("text").and_then(|v| v.as_str()).map(String::from)
                }
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_json_or_string(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap_or_else(|_| serde_json::Value::String(s.to_string()))
}

fn session_metadata(payload: &serde_json::Value) -> Option<serde_json::Value> {
    let mut metadata = serde_json::Map::new();

    for key in [
        "cwd",
        "originator",
        "cli_version",
        "source",
        "model_provider",
    ] {
        if let Some(value) = payload.get(key) {
            metadata.insert(key.to_string(), value.clone());
        }
    }

    if metadata.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(metadata))
    }
}

pub fn find_latest_transcript(project_root: &Path) -> Result<PathBuf> {
    let home = std::env::var("HOME").map_err(|_| EfmError::Server("HOME not set".into()))?;
    let sessions_dir = Path::new(&home).join(".codex").join("sessions");

    if !sessions_dir.exists() {
        return Err(EfmError::Server(format!(
            "no Codex session data found at {}",
            sessions_dir.display()
        )));
    }

    let root = project_root.to_string_lossy().to_string();
    let mut latest: Option<(PathBuf, std::time::SystemTime)> = None;

    collect_latest_matching_file(&sessions_dir, &root, &mut latest)?;

    latest
        .map(|(p, _)| p)
        .ok_or_else(|| EfmError::Server("no transcript files found".into()))
}

fn collect_latest_matching_file(
    dir: &Path,
    project_root: &str,
    latest: &mut Option<(PathBuf, std::time::SystemTime)>,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            collect_latest_matching_file(&path, project_root, latest)?;
            continue;
        }

        if !path.extension().is_some_and(|ext| ext == "jsonl") {
            continue;
        }

        if !transcript_matches_project(&path, project_root)? {
            continue;
        }

        let modified = entry.metadata()?.modified()?;
        let replace = match latest {
            None => true,
            Some((_, current)) => modified > *current,
        };

        if replace {
            *latest = Some((path, modified));
        }
    }

    Ok(())
}

fn transcript_matches_project(path: &Path, project_root: &str) -> Result<bool> {
    let file = std::fs::File::open(path)?;
    let mut reader = std::io::BufReader::new(file);
    let mut first_line = String::new();
    if reader.read_line(&mut first_line)? == 0 {
        return Ok(false);
    }

    let value: serde_json::Value = match serde_json::from_str(&first_line) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };

    Ok(value
        .get("payload")
        .and_then(|p| p.get("cwd"))
        .and_then(|v| v.as_str())
        == Some(project_root))
}

fn get_or_create_session(db: &Db) -> Result<String> {
    let sessions = db.list_sessions(1)?;
    if let Some(session) = sessions.first() {
        if session.adapter == "codex" && session.ended_at.is_none() {
            return Ok(session.id.clone());
        }
    }
    db.create_session("codex", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_user_message() {
        let line = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{"type": "input_text", "text": "review this repo"}]
            }
        });

        let actions = parse_session_line(&line, &mut HashMap::new());
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::UserMessage { content } => assert_eq!(content, "review this repo"),
            other => panic!("expected UserMessage, got {other:?}"),
        }
    }

    #[test]
    fn parse_assistant_message() {
        let line = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": "I am checking the repo."}]
            }
        });

        let actions = parse_session_line(&line, &mut HashMap::new());
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::AssistantMessage { content } => {
                assert_eq!(content, "I am checking the repo.")
            }
            other => panic!("expected AssistantMessage, got {other:?}"),
        }
    }

    #[test]
    fn parse_reasoning_summary() {
        let line = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "reasoning",
                "summary": [{"type": "summary_text", "text": "Inspecting test failures"}],
                "content": null
            }
        });

        let actions = parse_session_line(&line, &mut HashMap::new());
        assert_eq!(actions.len(), 1);
        match &actions[0].0 {
            TraceAction::Thinking { content } => assert_eq!(content, "Inspecting test failures"),
            other => panic!("expected Thinking, got {other:?}"),
        }
    }

    #[test]
    fn parse_function_call_and_output() {
        let mut pending = HashMap::new();
        let call = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "function_call",
                "name": "exec_command",
                "arguments": "{\"cmd\":\"pwd\"}",
                "call_id": "call_123"
            }
        });
        let output = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "function_call_output",
                "call_id": "call_123",
                "output": "Command: pwd\nProcess exited with code 0\nOutput:\n/tmp\n"
            }
        });

        let call_actions = parse_session_line(&call, &mut pending);
        assert_eq!(call_actions.len(), 1);
        match &call_actions[0].0 {
            TraceAction::ToolCall { tool, input } => {
                assert_eq!(tool, "exec_command");
                assert_eq!(input["cmd"], "pwd");
            }
            other => panic!("expected ToolCall, got {other:?}"),
        }

        let output_actions = parse_session_line(&output, &mut pending);
        assert_eq!(output_actions.len(), 1);
        match &output_actions[0].0 {
            TraceAction::ToolResult { tool, output } => {
                assert_eq!(tool, "exec_command");
                assert!(output.as_str().unwrap().contains("/tmp"));
            }
            other => panic!("expected ToolResult, got {other:?}"),
        }
        assert_eq!(output_actions[0].1, Some(TraceOutcome::Success));
    }

    #[test]
    fn ingest_codex_message() {
        let db = Db::open_memory().unwrap();
        let adapter = CodexAdapter;
        let input = serde_json::json!({
            "timestamp": "2026-03-21T13:00:00Z",
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{"type": "input_text", "text": "check src/main.rs"}]
            }
        });

        adapter.ingest(&db, &input).unwrap();
        let sessions = db.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);

        let traces = db.get_traces(&sessions[0].id).unwrap();
        assert_eq!(traces.len(), 1);
        match &traces[0].action {
            TraceAction::UserMessage { content } => assert_eq!(content, "check src/main.rs"),
            other => panic!("expected UserMessage, got {other:?}"),
        }
    }

    #[test]
    fn import_codex_transcript_creates_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("codex.jsonl");
        std::fs::write(
            &path,
            concat!(
                "{\"timestamp\":\"2026-03-21T13:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"sess-1\",\"timestamp\":\"2026-03-21T12:59:00Z\",\"cwd\":\"/tmp/project\",\"originator\":\"codex-tui\"}}\n",
                "{\"timestamp\":\"2026-03-21T13:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"hello\"}]}}\n"
            ),
        )
        .unwrap();

        let db = Db::open_memory().unwrap();
        let adapter = CodexAdapter;
        let result = adapter.import_transcript(&db, &path).unwrap();

        assert_eq!(result.session_id, "sess-1");
        assert_eq!(result.traces_imported, 1);
        let session = db.get_session("sess-1").unwrap().unwrap();
        assert_eq!(session.adapter, "codex");
        assert_eq!(session.metadata.unwrap()["originator"], "codex-tui");
    }
}
