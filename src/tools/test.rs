use crate::display;
use crate::modules;
use std::path::Path;

/// Run all test modules and return formatted results for the agent.
pub async fn run(root: &Path) -> String {
    match modules::run_all(root).await {
        Ok(results) => display::test::format(&results),
        Err(e) => format!("error running tests: {e}"),
    }
}
