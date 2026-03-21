use crate::db::Db;
use crate::error::Result;
use chrono::{DateTime, Utc};

/// A recorded agent session.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub adapter: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub metadata: Option<serde_json::Value>,
}

impl Db {
    /// Create a new session and return its ID.
    pub fn create_session(
        &self,
        adapter: &str,
        metadata: Option<&serde_json::Value>,
    ) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let meta_str = metadata.map(|m| serde_json::to_string(m).unwrap_or_default());

        self.conn().execute(
            "INSERT INTO sessions (id, adapter, started_at, metadata) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![id, adapter, now, meta_str],
        )?;
        Ok(id)
    }

    /// End a session by setting its ended_at timestamp.
    pub fn end_session(&self, session_id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn().execute(
            "UPDATE sessions SET ended_at = ?1 WHERE id = ?2",
            rusqlite::params![now, session_id],
        )?;
        Ok(())
    }

    /// List recent sessions, most recent first.
    pub fn list_sessions(&self, limit: u32) -> Result<Vec<Session>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, adapter, started_at, ended_at, metadata FROM sessions ORDER BY started_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(rusqlite::params![limit], |row| {
            Ok(Session {
                id: row.get(0)?,
                adapter: row.get(1)?,
                started_at: row
                    .get::<_, String>(2)?
                    .parse()
                    .unwrap_or_else(|_| Utc::now()),
                ended_at: row
                    .get::<_, Option<String>>(3)?
                    .and_then(|s| s.parse().ok()),
                metadata: row
                    .get::<_, Option<String>>(4)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Get a session by ID.
    pub fn get_session(&self, session_id: &str) -> Result<Option<Session>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, adapter, started_at, ended_at, metadata FROM sessions WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(rusqlite::params![session_id], |row| {
            Ok(Session {
                id: row.get(0)?,
                adapter: row.get(1)?,
                started_at: row
                    .get::<_, String>(2)?
                    .parse()
                    .unwrap_or_else(|_| Utc::now()),
                ended_at: row
                    .get::<_, Option<String>>(3)?
                    .and_then(|s| s.parse().ok()),
                metadata: row
                    .get::<_, Option<String>>(4)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
            })
        })?;
        Ok(rows.next().and_then(|r| r.ok()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_get_session() {
        let db = Db::open_memory().unwrap();
        let id = db.create_session("claude-code", None).unwrap();
        let session = db.get_session(&id).unwrap().unwrap();
        assert_eq!(session.adapter, "claude-code");
        assert!(session.ended_at.is_none());
    }

    #[test]
    fn end_session() {
        let db = Db::open_memory().unwrap();
        let id = db.create_session("test", None).unwrap();
        db.end_session(&id).unwrap();
        let session = db.get_session(&id).unwrap().unwrap();
        assert!(session.ended_at.is_some());
    }

    #[test]
    fn list_sessions_ordered() {
        let db = Db::open_memory().unwrap();
        db.create_session("a", None).unwrap();
        db.create_session("b", None).unwrap();
        db.create_session("c", None).unwrap();
        let sessions = db.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 3);
        // Most recent first.
        assert_eq!(sessions[0].adapter, "c");
    }

    #[test]
    fn session_with_metadata() {
        let db = Db::open_memory().unwrap();
        let meta = serde_json::json!({"model": "opus"});
        let id = db.create_session("claude-code", Some(&meta)).unwrap();
        let session = db.get_session(&id).unwrap().unwrap();
        assert_eq!(session.metadata.unwrap()["model"], "opus");
    }

    #[test]
    fn get_nonexistent_session() {
        let db = Db::open_memory().unwrap();
        assert!(db.get_session("nope").unwrap().is_none());
    }
}
