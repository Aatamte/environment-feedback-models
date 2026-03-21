use crate::adapters::Adapter;
use crate::db::Db;
use crate::error::Result;

/// Adapter for Claude Code agent traces.
pub struct ClaudeCodeAdapter;

impl Adapter for ClaudeCodeAdapter {
    fn name(&self) -> &str {
        "claude-code"
    }

    fn ingest(&self, db: &Db, input: &serde_json::Value) -> Result<()> {
        // Extract tool call info from Claude Code hook input format.
        // Expected shape: {"tool_name": "Edit", "tool_input": {...}, "tool_response": {...}}
        let action = input
            .get("tool_name")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");

        let outcome = input
            .get("tool_response")
            .and_then(|r| r.get("success"))
            .and_then(|v| v.as_bool())
            .map(|b| if b { "success" } else { "failure" });

        // Get or create an active session for this adapter.
        let session_id = get_or_create_session(db)?;

        db.insert_trace(&session_id, action, input, outcome)?;
        Ok(())
    }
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
            "tool_input": {"file_path": "src/main.rs", "old_string": "x", "new_string": "y"},
            "tool_response": {"success": true}
        });

        adapter.ingest(&db, &input).unwrap();

        let sessions = db.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].adapter, "claude-code");

        let traces = db.get_traces(&sessions[0].id).unwrap();
        assert_eq!(traces.len(), 1);
        assert_eq!(traces[0].action, "Edit");
    }

    #[test]
    fn ingest_reuses_open_session() {
        let db = Db::open_memory().unwrap();
        let adapter = ClaudeCodeAdapter;

        let input = serde_json::json!({"tool_name": "Read"});
        adapter.ingest(&db, &input).unwrap();
        adapter.ingest(&db, &input).unwrap();

        let sessions = db.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);

        let traces = db.get_traces(&sessions[0].id).unwrap();
        assert_eq!(traces.len(), 2);
    }
}
