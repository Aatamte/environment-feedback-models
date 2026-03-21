use crate::db::Db;
use crate::error::Result;
use chrono::{DateTime, Utc};

/// A single trace entry within a session.
#[derive(Debug, Clone)]
pub struct Trace {
    pub id: i64,
    pub session_id: String,
    pub timestamp: DateTime<Utc>,
    pub action: String,
    pub detail: serde_json::Value,
    pub outcome: Option<String>,
}

impl Db {
    /// Insert a trace entry.
    pub fn insert_trace(
        &self,
        session_id: &str,
        action: &str,
        detail: &serde_json::Value,
        outcome: Option<&str>,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let detail_str = serde_json::to_string(detail).unwrap_or_default();

        self.conn().execute(
            "INSERT INTO traces (session_id, timestamp, action, detail, outcome) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![session_id, now, action, detail_str, outcome],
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
}

fn parse_trace_row(row: &rusqlite::Row) -> rusqlite::Result<Trace> {
    Ok(Trace {
        id: row.get(0)?,
        session_id: row.get(1)?,
        timestamp: row
            .get::<_, String>(2)?
            .parse()
            .unwrap_or_else(|_| Utc::now()),
        action: row.get(3)?,
        detail: row
            .get::<_, String>(4)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::Value::Null),
        outcome: row.get(5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_get_traces() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();

        let detail = serde_json::json!({"tool": "Edit", "file": "src/main.rs"});
        db.insert_trace(&sid, "tool_call", &detail, Some("success"))
            .unwrap();
        db.insert_trace(
            &sid,
            "file_write",
            &serde_json::json!({"path": "src/lib.rs"}),
            Some("success"),
        )
        .unwrap();

        let traces = db.get_traces(&sid).unwrap();
        assert_eq!(traces.len(), 2);
        assert_eq!(traces[0].action, "tool_call");
        assert_eq!(traces[0].detail["tool"], "Edit");
        assert_eq!(traces[1].action, "file_write");
    }

    #[test]
    fn trace_count() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();

        for i in 0..5 {
            db.insert_trace(&sid, "action", &serde_json::json!({"i": i}), None)
                .unwrap();
        }

        assert_eq!(db.trace_count(&sid).unwrap(), 5);
    }

    #[test]
    fn recent_traces_across_sessions() {
        let db = Db::open_memory().unwrap();
        let s1 = db.create_session("a", None).unwrap();
        let s2 = db.create_session("b", None).unwrap();

        db.insert_trace(&s1, "x", &serde_json::json!({}), None)
            .unwrap();
        db.insert_trace(&s2, "y", &serde_json::json!({}), None)
            .unwrap();

        let recent = db.recent_traces(10).unwrap();
        assert_eq!(recent.len(), 2);
    }
}
