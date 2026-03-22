pub mod claude_code;
pub mod codex;

use crate::db::Db;
use crate::error::Result;
use std::path::Path;

/// Trait for product-specific trace adapters.
///
/// Each adapter knows how to parse its product's format
/// and write traces into the efms database.
pub trait Adapter: Send + Sync {
    /// Name of the product this adapter handles.
    fn name(&self) -> &str;

    /// Ingest a single event (e.g., from a hook) and store as trace(s) in the DB.
    fn ingest(&self, db: &Db, input: &serde_json::Value) -> Result<()>;

    /// Import a full transcript file and store all traces in the DB.
    fn import_transcript(&self, db: &Db, path: &Path) -> Result<ImportResult>;

    /// Find the latest transcript for the current project.
    fn find_latest_transcript(&self, project_root: &Path) -> Result<std::path::PathBuf>;
}

/// Summary of a transcript import.
#[derive(Debug)]
pub struct ImportResult {
    pub session_id: String,
    pub traces_imported: u64,
}

/// Get an adapter by name.
pub fn get_adapter(name: &str) -> Option<Box<dyn Adapter>> {
    match name {
        "claude-code" => Some(Box::new(claude_code::ClaudeCodeAdapter)),
        "codex" => Some(Box::new(codex::CodexAdapter)),
        _ => None,
    }
}

/// Detect the adapter from the shape of the input JSON.
///
/// - Claude Code hook inputs have `hook_event_name`, `tool_name`, or `tool_input`.
/// - Codex hook inputs have `type: "response_item"` with a `payload`.
pub fn detect_adapter(input: &serde_json::Value) -> Box<dyn Adapter> {
    // Codex: { "type": "response_item", "payload": { ... } }
    if input.get("type").and_then(|v| v.as_str()) == Some("response_item") {
        return Box::new(codex::CodexAdapter);
    }

    // Default to Claude Code (handles hook_event_name, tool_name, etc.)
    Box::new(claude_code::ClaudeCodeAdapter)
}
