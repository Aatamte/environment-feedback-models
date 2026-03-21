pub mod filesystem;

use crate::error::Result;
use crate::models::EnvironmentEvent;
use tokio::sync::mpsc;

/// Trait for pluggable environment sources.
///
/// Each environment observes some aspect of the world and emits events
/// through the provided channel.
pub trait Environment: Send + Sync {
    /// Returns the name of this environment source.
    fn name(&self) -> &str;

    /// Start observing and sending events to `tx`.
    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()>;

    /// Stop observing.
    fn stop(&mut self) -> Result<()>;
}
