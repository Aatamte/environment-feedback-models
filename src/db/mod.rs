pub mod module_results;
pub mod sessions;
pub mod traces;

use crate::config;
use crate::error::Result;
use rusqlite::Connection;
use std::path::Path;
use tracing::info;


/// Core database handle for efms.
pub struct Db {
    conn: Connection,
}

impl Db {
    /// Open (or create) the efms database at `.efms/efms.db`.
    pub fn open(root: &Path) -> Result<Self> {
        let dir = config::Config::dir(root);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("efms.db");
        let conn = Connection::open(&path)?;

        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;

        let db = Self { conn };
        db.migrate()?;
        info!("database open: {}", path.display());
        Ok(db)
    }

    /// Open an in-memory database (for testing).
    #[cfg(test)]
    pub fn open_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    /// Get a reference to the underlying connection.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Run schema migrations.
    fn migrate(&self) -> Result<()> {
        // Create meta table if it doesn't exist.
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;

        let current_version: i32 = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get::<_, String>(0),
            )
            .map(|v| v.parse().unwrap_or(0))
            .unwrap_or(0);

        if current_version < 1 {
            self.migrate_v1()?;
        }

        Ok(())
    }

    fn migrate_v1(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                adapter TEXT NOT NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT,
                metadata TEXT
            );

            CREATE TABLE IF NOT EXISTS traces (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL REFERENCES sessions(id),
                timestamp TEXT NOT NULL,
                action TEXT NOT NULL,
                detail TEXT NOT NULL,
                outcome TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );

            CREATE INDEX IF NOT EXISTS idx_traces_session ON traces(session_id);
            CREATE INDEX IF NOT EXISTS idx_traces_action ON traces(action);
            CREATE INDEX IF NOT EXISTS idx_traces_timestamp ON traces(timestamp);

            CREATE TABLE IF NOT EXISTS module_results (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT REFERENCES sessions(id),
                module_name TEXT NOT NULL,
                passed INTEGER NOT NULL,
                summary TEXT NOT NULL,
                output TEXT,
                duration_ms INTEGER NOT NULL,
                ran_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_module_results_module ON module_results(module_name);

            INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', '1');",
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_memory_and_migrate() {
        let db = Db::open_memory().unwrap();
        let version: String = db
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, "1");
    }

    #[test]
    fn migrate_is_idempotent() {
        let db = Db::open_memory().unwrap();
        db.migrate().unwrap();
        db.migrate().unwrap();
    }

    #[test]
    fn tables_exist() {
        let db = Db::open_memory().unwrap();
        let tables: Vec<String> = db
            .conn()
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        assert!(tables.contains(&"sessions".to_string()));
        assert!(tables.contains(&"traces".to_string()));
        assert!(tables.contains(&"module_results".to_string()));
        assert!(tables.contains(&"meta".to_string()));
    }
}
