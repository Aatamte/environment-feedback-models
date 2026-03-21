use crate::db::Db;
use crate::error::Result;
use crate::modules::ModuleResult;
use chrono::Utc;

/// A stored module result row.
#[derive(Debug, Clone)]
pub struct StoredModuleResult {
    pub id: i64,
    pub session_id: Option<String>,
    pub module_name: String,
    pub passed: bool,
    pub summary: String,
    pub output: Option<String>,
    pub duration_ms: u64,
    pub ran_at: String,
}

impl Db {
    /// Store a module run result.
    pub fn store_module_result(
        &self,
        session_id: Option<&str>,
        result: &ModuleResult,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        self.conn().execute(
            "INSERT INTO module_results (session_id, module_name, passed, summary, output, duration_ms, ran_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                session_id,
                result.name,
                result.passed as i32,
                result.summary,
                result.output,
                result.duration_ms as i64,
                now,
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Get recent module results for a given module name.
    pub fn recent_module_results(
        &self,
        module_name: &str,
        limit: u32,
    ) -> Result<Vec<StoredModuleResult>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, session_id, module_name, passed, summary, output, duration_ms, ran_at
             FROM module_results WHERE module_name = ?1 ORDER BY ran_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![module_name, limit], |row| {
            Ok(StoredModuleResult {
                id: row.get(0)?,
                session_id: row.get(1)?,
                module_name: row.get(2)?,
                passed: row.get::<_, i32>(3)? != 0,
                summary: row.get(4)?,
                output: row.get(5)?,
                duration_ms: row.get::<_, i64>(6)? as u64,
                ran_at: row.get(7)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Get all recent module results across all modules.
    pub fn all_recent_module_results(&self, limit: u32) -> Result<Vec<StoredModuleResult>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, session_id, module_name, passed, summary, output, duration_ms, ran_at
             FROM module_results ORDER BY ran_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(rusqlite::params![limit], |row| {
            Ok(StoredModuleResult {
                id: row.get(0)?,
                session_id: row.get(1)?,
                module_name: row.get(2)?,
                passed: row.get::<_, i32>(3)? != 0,
                summary: row.get(4)?,
                output: row.get(5)?,
                duration_ms: row.get::<_, i64>(6)? as u64,
                ran_at: row.get(7)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_result(name: &str, passed: bool) -> ModuleResult {
        ModuleResult {
            name: name.to_string(),
            passed,
            summary: if passed {
                "passed".to_string()
            } else {
                "failed".to_string()
            },
            output: "test output".to_string(),
            duration_ms: 100,
        }
    }

    #[test]
    fn store_and_query_module_result() {
        let db = Db::open_memory().unwrap();
        let result = make_result("cargo-test", true);
        db.store_module_result(None, &result).unwrap();

        let results = db.recent_module_results("cargo-test", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].passed);
        assert_eq!(results[0].summary, "passed");
    }

    #[test]
    fn store_with_session() {
        let db = Db::open_memory().unwrap();
        let sid = db.create_session("test", None).unwrap();
        let result = make_result("lint", false);
        db.store_module_result(Some(&sid), &result).unwrap();

        let results = db.recent_module_results("lint", 10).unwrap();
        assert_eq!(results[0].session_id.as_deref(), Some(sid.as_str()));
    }

    #[test]
    fn all_recent_across_modules() {
        let db = Db::open_memory().unwrap();
        db.store_module_result(None, &make_result("a", true))
            .unwrap();
        db.store_module_result(None, &make_result("b", false))
            .unwrap();

        let results = db.all_recent_module_results(10).unwrap();
        assert_eq!(results.len(), 2);
    }
}
