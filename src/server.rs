use crate::handlers;
use crate::services::EventBus;
use axum::{routing::get, Router};
use tower_http::cors::CorsLayer;

/// Build the axum router with all routes.
pub fn create_router(bus: EventBus) -> Router {
    Router::new()
        .route("/health", get(handlers::health::health))
        .route("/events", get(handlers::events::events_ws))
        .route("/events/history", get(handlers::events::events_history))
        .layer(CorsLayer::permissive())
        .with_state(bus)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_router_does_not_panic() {
        let bus = EventBus::new();
        let _router = create_router(bus);
    }
}
