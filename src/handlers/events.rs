use crate::models::EnvironmentEvent;
use crate::services::EventBus;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::IntoResponse,
    Json,
};
use tokio::sync::broadcast;
use tracing::info;

/// GET /events — upgrade to WebSocket for live event streaming.
pub async fn events_ws(ws: WebSocketUpgrade, State(bus): State<EventBus>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, bus))
}

async fn handle_ws(mut socket: WebSocket, bus: EventBus) {
    info!("websocket client connected");
    let mut rx = bus.subscribe();

    loop {
        tokio::select! {
            result = rx.recv() => {
                match result {
                    Ok(event) => {
                        let json = serde_json::to_string(&event).unwrap();
                        if socket.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        info!("websocket client lagged by {n} events");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }

    info!("websocket client disconnected");
}

/// GET /events/history — return recent events as JSON.
pub async fn events_history(State(bus): State<EventBus>) -> Json<Vec<EnvironmentEvent>> {
    Json(bus.history().await)
}
