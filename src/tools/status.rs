use crate::display;
use crate::status;
use std::path::Path;

/// Run the status check and return formatted text for the agent.
pub async fn run(root: &Path) -> String {
    match status::check(root).await {
        Ok(s) => display::status::format(&s),
        Err(e) => format!("error checking status: {e}"),
    }
}
