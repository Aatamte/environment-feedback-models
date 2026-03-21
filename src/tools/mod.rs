mod status;
mod test;

use rmcp::{
    handler::server::router::tool::ToolRouter,
    model::{ServerCapabilities, ServerInfo},
    tool, tool_router, ServerHandler,
};
use std::path::PathBuf;

/// MCP server that exposes efms tools to agents.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct EfmsTools {
    root: PathBuf,
    tool_router: ToolRouter<Self>,
}

impl EfmsTools {
    /// Create a new EfmsTools service rooted at the given project directory.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl EfmsTools {
    #[tool(
        description = "Check the efms environment status — config, active services, server state, and recent events"
    )]
    async fn efms_status(&self) -> String {
        status::run(&self.root).await
    }

    #[tool(
        description = "Run all test modules and report results — pass/fail, test counts, failure details"
    )]
    async fn efms_test(&self) -> String {
        test::run(&self.root).await
    }
}

impl ServerHandler for EfmsTools {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions("EFMS — Environment Feedback Models. Observe your development environment and get feedback.")
    }
}
