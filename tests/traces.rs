use efms::adapters::claude_code::ClaudeCodeAdapter;
use efms::adapters::{get_adapter, Adapter};
use efms::db::Db;
use efms::models::{TraceAction, TraceOutcome};
use std::io::Write;

/// Helper: open a DB in a temp dir.
fn test_db() -> (Db, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).unwrap();
    (db, dir)
}

#[test]
fn ingest_hook_json() {
    let (db, _dir) = test_db();
    let adapter = ClaudeCodeAdapter;

    let input = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": {"command": "cargo test", "description": "Run tests"},
        "tool_response": {"success": true}
    });

    adapter.ingest(&db, &input).unwrap();

    let sessions = db.list_sessions(10).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].adapter, "claude-code");

    let traces = db.get_traces(&sessions[0].id).unwrap();
    assert_eq!(traces.len(), 1);
    match &traces[0].action {
        TraceAction::ToolCall { tool, input } => {
            assert_eq!(tool, "Bash");
            assert_eq!(input["command"], "cargo test");
        }
        other => panic!("expected ToolCall, got {other:?}"),
    }
    assert_eq!(traces[0].outcome, Some(TraceOutcome::Success));
}

#[test]
fn ingest_multiple_reuses_session() {
    let (db, _dir) = test_db();
    let adapter = ClaudeCodeAdapter;

    for tool in &["Read", "Edit", "Write"] {
        let input = serde_json::json!({
            "tool_name": tool,
            "tool_input": {},
            "tool_response": {"success": true}
        });
        adapter.ingest(&db, &input).unwrap();
    }

    let sessions = db.list_sessions(10).unwrap();
    assert_eq!(sessions.len(), 1);

    let traces = db.get_traces(&sessions[0].id).unwrap();
    assert_eq!(traces.len(), 3);
}

#[test]
fn ingest_failed_tool_call() {
    let (db, _dir) = test_db();
    let adapter = ClaudeCodeAdapter;

    let input = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": {"command": "false"},
        "tool_response": {"success": false}
    });

    adapter.ingest(&db, &input).unwrap();

    let traces = db.get_traces(&db.list_sessions(1).unwrap()[0].id).unwrap();
    assert_eq!(traces[0].outcome, Some(TraceOutcome::Failure));
}

#[test]
fn import_transcript_file() {
    let (db, _dir) = test_db();
    let adapter = ClaudeCodeAdapter;

    let mut tmpfile = tempfile::NamedTempFile::new().unwrap();
    let lines = vec![
        serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": "fix the bug"},
            "sessionId": "test-session-1",
            "timestamp": "2026-03-21T10:00:00Z",
            "uuid": "msg-1"
        }),
        serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{"type": "text", "text": "I'll look into it."}]
            },
            "sessionId": "test-session-1",
            "timestamp": "2026-03-21T10:00:01Z",
            "uuid": "msg-2"
        }),
        serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{
                    "type": "tool_use",
                    "name": "Read",
                    "input": {"file_path": "src/main.rs"}
                }]
            },
            "sessionId": "test-session-1",
            "timestamp": "2026-03-21T10:00:02Z",
            "uuid": "msg-3"
        }),
        serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{"type": "thinking", "thinking": "Let me analyze the code..."}]
            },
            "sessionId": "test-session-1",
            "timestamp": "2026-03-21T10:00:03Z",
            "uuid": "msg-4"
        }),
        serde_json::json!({
            "type": "file-history-snapshot",
            "messageId": "msg-1"
        }),
    ];

    for line in &lines {
        writeln!(tmpfile, "{}", serde_json::to_string(line).unwrap()).unwrap();
    }
    tmpfile.flush().unwrap();

    let result = adapter.import_transcript(&db, tmpfile.path()).unwrap();
    assert_eq!(result.session_id, "test-session-1");
    assert_eq!(result.traces_imported, 4);

    let session = db.get_session("test-session-1").unwrap().unwrap();
    assert_eq!(session.adapter, "claude-code");

    let traces = db.get_traces("test-session-1").unwrap();
    assert_eq!(traces.len(), 4);

    match &traces[0].action {
        TraceAction::UserMessage { content } => assert_eq!(content, "fix the bug"),
        other => panic!("expected UserMessage, got {other:?}"),
    }
    match &traces[1].action {
        TraceAction::AssistantMessage { content } => assert_eq!(content, "I'll look into it."),
        other => panic!("expected AssistantMessage, got {other:?}"),
    }
    match &traces[2].action {
        TraceAction::ToolCall { tool, input } => {
            assert_eq!(tool, "Read");
            assert_eq!(input["file_path"], "src/main.rs");
        }
        other => panic!("expected ToolCall, got {other:?}"),
    }
    match &traces[3].action {
        TraceAction::Thinking { content } => assert!(content.contains("analyze")),
        other => panic!("expected Thinking, got {other:?}"),
    }
}

#[test]
fn import_transcript_idempotent_session() {
    let (db, _dir) = test_db();
    let adapter = ClaudeCodeAdapter;

    let mut tmpfile = tempfile::NamedTempFile::new().unwrap();
    writeln!(
        tmpfile,
        "{}",
        serde_json::to_string(&serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": "hello"},
            "sessionId": "dup-session",
            "timestamp": "2026-03-21T10:00:00Z"
        }))
        .unwrap()
    )
    .unwrap();
    tmpfile.flush().unwrap();

    adapter.import_transcript(&db, tmpfile.path()).unwrap();
    adapter.import_transcript(&db, tmpfile.path()).unwrap();

    let sessions = db.list_sessions(10).unwrap();
    assert_eq!(sessions.len(), 1);

    // Traces are additive.
    let traces = db.get_traces("dup-session").unwrap();
    assert_eq!(traces.len(), 2);
}

#[test]
fn get_adapter_by_name() {
    assert!(get_adapter("claude-code").is_some());
    assert!(get_adapter("codex").is_some());
    assert!(get_adapter("nonexistent").is_none());
}

#[test]
fn trace_counts_by_action() {
    let (db, _dir) = test_db();
    let sid = db.create_session("test", None).unwrap();

    db.insert_trace(
        &sid,
        &TraceAction::ToolCall {
            tool: "Edit".into(),
            input: serde_json::Value::Null,
        },
        Some(&TraceOutcome::Success),
    )
    .unwrap();
    db.insert_trace(
        &sid,
        &TraceAction::ToolCall {
            tool: "Read".into(),
            input: serde_json::Value::Null,
        },
        None,
    )
    .unwrap();
    db.insert_trace(
        &sid,
        &TraceAction::UserMessage {
            content: "hi".into(),
        },
        None,
    )
    .unwrap();

    let counts = db.trace_counts_by_action(&sid).unwrap();
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[0], ("tool_call".to_string(), 2));
    assert_eq!(counts[1], ("user_message".to_string(), 1));
}

#[test]
fn resolve_latest_session() {
    let (db, _dir) = test_db();
    db.create_session("a", None).unwrap();
    let second = db.create_session("b", None).unwrap();

    let resolved = db.resolve_session_id("latest").unwrap();
    assert_eq!(resolved, second);
}

#[test]
fn resolve_specific_session() {
    let (db, _dir) = test_db();
    let id = db.create_session("test", None).unwrap();
    assert_eq!(db.resolve_session_id(&id).unwrap(), id);
}

#[test]
fn get_traces_limited() {
    let (db, _dir) = test_db();
    let sid = db.create_session("test", None).unwrap();

    for i in 0..20 {
        db.insert_trace(
            &sid,
            &TraceAction::AssistantMessage {
                content: format!("msg-{i}"),
            },
            None,
        )
        .unwrap();
    }

    let traces = db.get_traces_limited(&sid, 5).unwrap();
    assert_eq!(traces.len(), 5);
    // Should be the last 5, in chronological order.
    match &traces[0].action {
        TraceAction::AssistantMessage { content } => assert_eq!(content, "msg-15"),
        other => panic!("expected AssistantMessage, got {other:?}"),
    }
    match &traces[4].action {
        TraceAction::AssistantMessage { content } => assert_eq!(content, "msg-19"),
        other => panic!("expected AssistantMessage, got {other:?}"),
    }
}
