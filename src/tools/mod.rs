mod eval;
mod classify;
mod label;
pub(crate) mod state;
mod status;

use rmcp::{
    handler::server::{
        router::tool::ToolRouter,
        tool::ToolCallContext,
        wrapper::Parameters,
    },
    model::{
        CallToolRequestParams, CallToolResult, ListToolsResult, PaginatedRequestParams,
        ServerCapabilities, ServerInfo, Tool,
    },
    service::RequestContext,
    ErrorData as McpError,
    tool, tool_router, RoleServer, ServerHandler,
};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use state::MlState;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// MCP server that exposes efms tools to agents.
#[derive(Clone)]
#[allow(dead_code)]
pub struct EfmsTools {
    root: PathBuf,
    ml: Arc<OnceLock<MlState>>,
    tool_router: ToolRouter<Self>,
}

impl std::fmt::Debug for EfmsTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EfmsTools")
            .field("root", &self.root)
            .finish()
    }
}

impl EfmsTools {
    /// Create a new EfmsTools service rooted at the given project directory.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            ml: Arc::new(OnceLock::new()),
            tool_router: Self::tool_router(),
        }
    }

    /// Get or initialize the ML state (lazy load on first use).
    fn get_ml(&self) -> Result<&MlState, String> {
        // OnceLock::get_or_try_init is unstable, so use get_or_init with a panic-safe wrapper.
        static INIT_ERROR: Mutex<Option<String>> = Mutex::new(None);

        if let Some(state) = self.ml.get() {
            return Ok(state);
        }

        // Try to initialize. If it fails, we store the error.
        let result = MlState::init(&self.root);
        match result {
            Ok(state) => {
                let _ = self.ml.set(state);
                Ok(self.ml.get().unwrap())
            }
            Err(e) => {
                let mut err = INIT_ERROR.lock().unwrap();
                *err = Some(e.clone());
                Err(e)
            }
        }
    }
}

/// Parameters for the classify tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ClassifyParams {
    /// The tool name (e.g., "Edit", "Write", "Bash").
    pub tool_name: String,
    /// The tool input JSON (same shape as the agent would send).
    pub tool_input: serde_json::Value,
    /// Which classifier to use (defaults to "default").
    #[serde(default)]
    pub classifier: Option<String>,
}

/// Parameters for the label tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct LabelParams {
    /// The code snippet to label.
    pub code: String,
    /// The label (e.g., "good", "bad").
    pub label: String,
    /// Classifier name to train (defaults to "default").
    #[serde(default)]
    pub name: Option<String>,
}

/// Parameters for the eval tool.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct EvalParams {
    /// The tool name (e.g., "Edit", "Write", "Bash").
    pub tool_name: String,
    /// The tool input JSON (same shape as the agent would send).
    pub tool_input: serde_json::Value,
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
        description = "Classify a tool action — extract code from the action, check against project instructions, and return classification if trained. Pass the tool name and tool input JSON exactly as the agent would use them."
    )]
    async fn efms_classify(&self, params: Parameters<ClassifyParams>) -> String {
        match self.get_ml() {
            Ok(state) => classify::run(state, &params.0.tool_name, &params.0.tool_input, params.0.classifier.as_deref()),
            Err(e) => e,
        }
    }

    #[tool(
        description = "Label a code example for classifier training. Provide a code snippet and a label (e.g., 'good' or 'bad'). The classifier learns incrementally from each labeled example."
    )]
    async fn efms_label(&self, params: Parameters<LabelParams>) -> String {
        match self.get_ml() {
            Ok(state) => label::run(state, &params.0.code, &params.0.label, params.0.name.as_deref()),
            Err(e) => e,
        }
    }

    #[tool(
        description = "Evaluate a tool action against project instructions — show which instruction directives the action relates to, with similarity scores. Pass the tool name and tool input JSON."
    )]
    async fn efms_eval(&self, params: Parameters<EvalParams>) -> String {
        match self.get_ml() {
            Ok(state) => eval::run(state, &params.0.tool_name, &params.0.tool_input),
            Err(e) => e,
        }
    }
}

impl ServerHandler for EfmsTools {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions("EFMS — Environment Feedback Models. Observe your development environment and get feedback. Use efms_classify to check code, efms_label to train the classifier, and efms_eval to map actions to instructions.")
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl std::future::Future<Output = Result<ListToolsResult, McpError>> + Send + '_ {
        let tools = self.tool_router.list_all();
        std::future::ready(Ok(ListToolsResult {
            tools,
            ..Default::default()
        }))
    }

    fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> impl std::future::Future<Output = Result<CallToolResult, McpError>> + Send + '_ {
        async move {
            let tool_context = ToolCallContext::new(self, request, context);
            self.tool_router
                .call(tool_context)
                .await
                .map_err(|e| McpError::internal_error(format!("{e:?}"), None))
        }
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tool_router.get(name).cloned()
    }
}
