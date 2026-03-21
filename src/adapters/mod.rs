pub mod claude_code;

use crate::db::Db;
use crate::error::Result;

/// Trait for product-specific trace adapters.
///
/// Each adapter knows how to parse its product's format
/// and write traces into the efms database.
pub trait Adapter: Send + Sync {
    /// Name of the product this adapter handles.
    fn name(&self) -> &str;

    /// Ingest raw data from the product and store traces in the DB.
    fn ingest(&self, db: &Db, input: &serde_json::Value) -> Result<()>;
}
