use crate::handlers;
use crate::services::EventBus;
use crate::tools::EfmsTools;
use axum::{routing::get, Router};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, tower::StreamableHttpService, StreamableHttpServerConfig,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tower_http::cors::CorsLayer;

/// Build the axum router with all routes.
pub fn create_router(bus: EventBus, mcp_enabled: bool, root: PathBuf) -> Router {
    let mut router = Router::new()
        .route("/health", get(handlers::health::health))
        .route("/events", get(handlers::events::events_ws))
        .route("/events/history", get(handlers::events::events_history))
        .with_state(bus);

    if mcp_enabled {
        let mcp_service = create_mcp_service(root);
        router = router.nest_service("/mcp", mcp_service);
    }

    router.layer(CorsLayer::permissive())
}

/// Create the MCP HTTP service.
fn create_mcp_service(root: PathBuf) -> StreamableHttpService<EfmsTools, LocalSessionManager> {
    let config = StreamableHttpServerConfig {
        stateful_mode: false,
        json_response: true,
        sse_keep_alive: None,
        sse_retry: None,
        cancellation_token: CancellationToken::new(),
    };

    StreamableHttpService::new(
        move || Ok(EfmsTools::new(root.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_router_without_mcp() {
        let bus = EventBus::new();
        let _router = create_router(bus, false, PathBuf::from("/tmp"));
    }

    #[test]
    fn create_router_with_mcp() {
        let bus = EventBus::new();
        let _router = create_router(bus, true, PathBuf::from("/tmp"));
    }
}
