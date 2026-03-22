use efms::config::{EnvironmentConfig, FilesystemServiceConfig, ServicesConfig};
use efms::environment::Environment;
use efms::models::{EnvironmentEvent, EventKind};
use efms::server::create_router;
use efms::services::EventBus;
use std::time::Duration;
use tokio::net::TcpListener;

/// Start the server on a random available port and return the base URL.
async fn start_test_server(bus: EventBus) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = create_router(bus, false, std::path::PathBuf::from("/tmp"));

    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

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
        service: "test".to_string(),
        kind: EventKind::FileCreated {
            path: "/tmp/test.txt".into(),
        },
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
    assert_eq!(events[0].service, "test");
}

#[tokio::test]
async fn filesystem_events_appear_in_history() {
    let dir = tempfile::tempdir().unwrap();
    let bus = EventBus::new();

    let env_config = EnvironmentConfig {
        services: ServicesConfig {
            filesystem: Some(FilesystemServiceConfig {
                watch: dir.path().to_path_buf(),
                events: None,
                ignore_file: std::path::PathBuf::from(".gitignore"),
            }),
            git: None,
        },
    };

    let mut env = Environment::from_config(&env_config, dir.path(), bus.clone());
    env.start().unwrap();

    let base = start_test_server(bus).await;

    // Create a file in the watched directory.
    std::fs::write(dir.path().join("hello.txt"), "world").unwrap();

    // Poll until the event appears.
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

    env.stop().unwrap();
}

#[tokio::test]
async fn websocket_receives_events() {
    let bus = EventBus::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = create_router(bus.clone(), false, std::path::PathBuf::from("/tmp"));

    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let ws_url = format!("ws://127.0.0.1:{port}/events");
    let (mut ws_stream, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();

    bus.push(EnvironmentEvent {
        service: "ws-test".to_string(),
        kind: EventKind::FileModified {
            path: "/tmp/ws.txt".into(),
        },
        timestamp: chrono::Utc::now(),
        metadata: serde_json::Value::Null,
    })
    .await;

    use futures::StreamExt;
    let msg = tokio::time::timeout(Duration::from_secs(2), ws_stream.next())
        .await
        .expect("timed out waiting for ws message")
        .expect("stream ended")
        .expect("ws error");

    let text = msg.into_text().unwrap();
    let event: EnvironmentEvent = serde_json::from_str(&text).unwrap();
    assert_eq!(event.service, "ws-test");
}
