pub mod event_bus;
pub mod filesystem;
pub mod git;

pub use event_bus::EventBus;

use crate::error::Result;
use crate::models::EnvironmentEvent;
use tokio::sync::mpsc;

/// Trait for pluggable environment services.
///
/// Each service observes one aspect of the environment (filesystem, git, etc.)
/// and emits typed events through the provided channel.
pub trait Service: Send + Sync {
    /// Returns the name of this service (e.g., "filesystem", "git").
    fn name(&self) -> &str;

    /// Start observing and sending events to `tx`.
    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()>;

    /// Stop observing.
    fn stop(&mut self) -> Result<()>;
}
