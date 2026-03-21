use crate::db::Db;
use crate::error::Result;
use crate::models::{Trace, TraceAction, TraceOutcome};
use chrono::Utc;

impl Db {
    /// Insert a typed trace entry.
    pub fn insert_trace(
        &self,
        session_id: &str,
        action: &TraceAction,
        outcome: Option<&TraceOutcome>,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let action_type = action.type_name();
        let detail = serde_json::to_string(&action.detail_json()).unwrap_or_default();
        let outcome_str = outcome.map(|o| o.as_str().to_string());

        self.conn().execute(
            "INSERT INTO traces (session_id, timestamp, action, detail, outcome) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![session_id, now, action_type, detail, outcome_str],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Insert a trace with a specific timestamp (for transcript import).
    pub fn insert_trace_at(
        &self,
        session_id: &str,
        timestamp: &str,
        action: &TraceAction,
        outcome: Option<&TraceOutcome>,
    ) -> Result<i64> {
        let action_type = action.type_name();
        let detail = serde_json::to_string(&action.detail_json()).unwrap_or_default();
        let outcome_str = outcome.map(|o| o.as_str().to_string());

        self.conn().execute(
            "INSERT INTO traces (session_id, timestamp, action, detail, outcome) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![session_id, timestamp, action_type, detail, outcome_str],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Get traces for a session, ordered by timestamp.
    pub fn get_traces(&self, session_id: &str) -> Result<Vec<Trace>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, session_id, timestamp, action, detail, outcome FROM traces WHERE session_id = ?1 ORDER BY timestamp ASC",
        )?;
        let rows = stmt.query_map(rusqlite::params![session_id], parse_trace_row)?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Get traces for a session with a limit (most recent first).
    pub fn get_traces_limited(&self, session_id: &str, limit: u32) -> Result<Vec<Trace>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, session_id, timestamp, action, detail, outcome FROM traces WHERE session_id = ?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![session_id, limit], parse_trace_row)?;
        let mut results: Vec<_> = rows.filter_map(|r| r.ok()).collect();
        results.reverse(); // chronological order
        Ok(results)
    }

    /// Get recent traces across all sessions.
    pub fn recent_traces(&self, limit: u32) -> Result<Vec<Trace>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, session_id, timestamp, action, detail, outcome FROM traces ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(rusqlite::params![limit], parse_trace_row)?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Count traces for a session.
    pub fn trace_count(&self, session_id: &str) -> Result<u64> {
        let count: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM traces WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| row.get(0),
        )?;
        Ok(count as u64)
    }

    /// Count traces by action type for a session.
    pub fn trace_counts_by_action(&self, session_id: &str) -> Result<Vec<(String, u64)>> {
        let mut stmt = self.conn().prepare(
            "SELECT action, COUNT(*) FROM traces WHERE session_id = ?1 GROUP BY action ORDER BY COUNT(*) DESC",
        )?;
        let rows = stmt.query_map(rusqlite::params![session_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

fn parse_trace_row(row: &rusqlite::Row) -> rusqlite::Result<Trace> {
    let action_type: String = row.get(3)?;
    let detail_str: String = row.get(4)?;
    let detail: serde_json::Value =
        serde_json::from_str(&detail_str).unwrap_or(serde_json::Value::Null);
    let outcome_str: Option<String> = row.get(5)?;

    let action = TraceAction::from_db(&action_type, &detail).unwrap_or(TraceAction::Error {
        message: format!("unknown action type: {action_type}"),
    });

    let outcome = outcome_str.and_then(|s| TraceOutcome::parse(&s));

    Ok(Trace {
        id: row.get(0)?,
        session_id: row.get(1)?,
        timestamp: row
            .get::<_, String>(2)?
            .parse()
            .unwrap_or_else(|_| Utc::now()),
        action,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_get_typed_traces() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();

        db.insert_trace(
            &sid,
            &TraceAction::ToolCall {
                tool: "Edit".into(),
                input: serde_json::json!({"file": "src/main.rs"}),
            },
            Some(&TraceOutcome::Success),
        )
        .unwrap();

        db.insert_trace(
            &sid,
            &TraceAction::UserMessage {
                content: "fix the bug".into(),
            },
            None,
        )
        .unwrap();

        let traces = db.get_traces(&sid).unwrap();
        assert_eq!(traces.len(), 2);

        match &traces[0].action {
            TraceAction::ToolCall { tool, .. } => assert_eq!(tool, "Edit"),
            other => panic!("expected ToolCall, got {other:?}"),
        }
        assert_eq!(traces[0].outcome, Some(TraceOutcome::Success));

        match &traces[1].action {
            TraceAction::UserMessage { content } => assert_eq!(content, "fix the bug"),
            other => panic!("expected UserMessage, got {other:?}"),
        }
    }

    #[test]
    fn insert_trace_at_specific_time() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();

        db.insert_trace_at(
            &sid,
            "2026-01-01T00:00:00Z",
            &TraceAction::Thinking {
                content: "hmm".into(),
            },
            None,
        )
        .unwrap();

        let traces = db.get_traces(&sid).unwrap();
        assert_eq!(traces.len(), 1);
        match &traces[0].action {
            TraceAction::Thinking { content } => assert_eq!(content, "hmm"),
            other => panic!("expected Thinking, got {other:?}"),
        }
    }

    #[test]
    fn trace_count() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();

        for _ in 0..5 {
            db.insert_trace(
                &sid,
                &TraceAction::AssistantMessage {
                    content: "ok".into(),
                },
                None,
            )
            .unwrap();
        }

        assert_eq!(db.trace_count(&sid).unwrap(), 5);
    }

    #[test]
    fn trace_counts_by_action() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();

        for _ in 0..3 {
            db.insert_trace(
                &sid,
                &TraceAction::ToolCall {
                    tool: "Bash".into(),
                    input: serde_json::Value::Null,
                },
                None,
            )
            .unwrap();
        }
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
        assert_eq!(counts[0], ("tool_call".to_string(), 3));
        assert_eq!(counts[1], ("user_message".to_string(), 1));
    }

    #[test]
    fn recent_traces_across_sessions() {
        let db = Db::open_memory().unwrap();
        let s1 = db.create_session("a", None).unwrap();
        let s2 = db.create_session("b", None).unwrap();

        db.insert_trace(
            &s1,
            &TraceAction::ToolCall {
                tool: "Read".into(),
                input: serde_json::Value::Null,
            },
            None,
        )
        .unwrap();
        db.insert_trace(
            &s2,
            &TraceAction::ToolCall {
                tool: "Write".into(),
                input: serde_json::Value::Null,
            },
            None,
        )
        .unwrap();

        let recent = db.recent_traces(10).unwrap();
        assert_eq!(recent.len(), 2);
    }
}
