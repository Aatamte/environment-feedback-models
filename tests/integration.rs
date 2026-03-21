use efm::environment::{filesystem::FilesystemEnvironment, Environment};
use efm::models::{EnvironmentEvent, EventKind};
use efm::server::create_router;
use efm::services::EventBus;
use std::time::Duration;
use tokio::net::TcpListener;

/// Start the server on a random available port and return the base URL.
async fn start_test_server(bus: EventBus) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = create_router(bus);

    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    // Give the server a moment to bind.
    tokio::time::sleep(Duration::from_millis(50)).await;

    format!("http://127.0.0.1:{port}")
}

/// Poll a condition up to `max_attempts` times with `interval` between each.
async fn poll_until<F, Fut>(max_attempts: u32, interval: Duration, f: F) -> bool
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..max_attempts {
        if f().await {
            return true;
        }
        tokio::time::sleep(interval).await;
    }
    false
}

#[tokio::test]
async fn health_endpoint_returns_ok() {
    let bus = EventBus::new();
    let base = start_test_server(bus).await;

    let resp = reqwest::get(format!("{base}/health")).await.unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn events_history_initially_empty() {
    let bus = EventBus::new();
    let base = start_test_server(bus).await;

    let resp = reqwest::get(format!("{base}/events/history"))
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    let events: Vec<EnvironmentEvent> = resp.json().await.unwrap();
    assert!(events.is_empty());
}

#[tokio::test]
async fn events_history_returns_pushed_events() {
    let bus = EventBus::new();

    bus.push(EnvironmentEvent {
        source: "test".to_string(),
        kind: EventKind::FileCreated("/tmp/test.txt".into()),
        timestamp: chrono::Utc::now(),
        metadata: serde_json::Value::Null,
    })
    .await;

    let base = start_test_server(bus).await;

    let resp = reqwest::get(format!("{base}/events/history"))
        .await
        .unwrap();
    let events: Vec<EnvironmentEvent> = resp.json().await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].source, "test");
}

#[tokio::test]
async fn filesystem_events_appear_in_history() {
    let dir = tempfile::tempdir().unwrap();
    let bus = EventBus::new();

    // Wire up the filesystem environment to the event bus.
    let (env_tx, mut env_rx) = tokio::sync::mpsc::unbounded_channel::<EnvironmentEvent>();
    let bridge_bus = bus.clone();
    tokio::spawn(async move {
        while let Some(event) = env_rx.recv().await {
            bridge_bus.push(event).await;
        }
    });

    let mut fs_env = FilesystemEnvironment::new(dir.path().to_path_buf());
    fs_env.start(env_tx).unwrap();

    let base = start_test_server(bus.clone()).await;

    // Create a file in the watched directory.
    std::fs::write(dir.path().join("hello.txt"), "world").unwrap();

    // Poll until the event appears (avoids flaky sleep).
    let found = poll_until(20, Duration::from_millis(50), || {
        let url = format!("{base}/events/history");
        async move {
            let resp = reqwest::get(&url).await.unwrap();
            let events: Vec<EnvironmentEvent> = resp.json().await.unwrap();
            !events.is_empty()
        }
    })
    .await;

    assert!(found, "expected at least one filesystem event");

    fs_env.stop().unwrap();
}

#[tokio::test]
async fn websocket_receives_events() {
    let bus = EventBus::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = create_router(bus.clone());

    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Connect WebSocket client.
    let ws_url = format!("ws://127.0.0.1:{port}/events");
    let (mut ws_stream, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();

    // Push an event through the event bus.
    bus.push(EnvironmentEvent {
        source: "ws-test".to_string(),
        kind: EventKind::FileModified("/tmp/ws.txt".into()),
        timestamp: chrono::Utc::now(),
        metadata: serde_json::Value::Null,
    })
    .await;

    // Read the message from the WebSocket.
    use futures::StreamExt;
    let msg = tokio::time::timeout(Duration::from_secs(2), ws_stream.next())
        .await
        .expect("timed out waiting for ws message")
        .expect("stream ended")
        .expect("ws error");

    let text = msg.into_text().unwrap();
    let event: EnvironmentEvent = serde_json::from_str(&text).unwrap();
    assert_eq!(event.source, "ws-test");
}
