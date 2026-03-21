use crate::models::EnvironmentEvent;
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

/// Maximum number of events retained in the history ring buffer.
const EVENT_HISTORY_SIZE: usize = 100;

/// Central event bus that stores history and broadcasts to subscribers.
#[derive(Clone)]
pub struct EventBus {
    /// Broadcast channel for live event streaming.
    tx: broadcast::Sender<EnvironmentEvent>,
    /// Ring buffer of recent events.
    history: Arc<RwLock<VecDeque<EnvironmentEvent>>>,
}

impl EventBus {
    /// Create a new event bus with an empty history.
    #[must_use]
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            tx,
            history: Arc::new(RwLock::new(VecDeque::with_capacity(EVENT_HISTORY_SIZE))),
        }
    }

    /// Push an event into the history and broadcast it to subscribers.
    pub async fn push(&self, event: EnvironmentEvent) {
        let mut history = self.history.write().await;
        if history.len() >= EVENT_HISTORY_SIZE {
            history.pop_front();
        }
        history.push_back(event.clone());
        drop(history);

        let _ = self.tx.send(event);
    }

    /// Subscribe to live events.
    pub fn subscribe(&self) -> broadcast::Receiver<EnvironmentEvent> {
        self.tx.subscribe()
    }

    /// Return a snapshot of the event history.
    pub async fn history(&self) -> Vec<EnvironmentEvent> {
        self.history.read().await.iter().cloned().collect()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::EventKind;
    use chrono::Utc;
    use std::path::PathBuf;

    fn make_event(service: &str, kind: EventKind) -> EnvironmentEvent {
        EnvironmentEvent {
            service: service.to_string(),
            kind,
            timestamp: Utc::now(),
            metadata: serde_json::Value::Null,
        }
    }

    #[test]
    fn default_creates_usable_bus() {
        let bus = EventBus::default();
        let _rx = bus.subscribe();
    }

    #[tokio::test]
    async fn push_adds_to_history() {
        let bus = EventBus::new();
        bus.push(make_event(
            "test",
            EventKind::FileCreated {
                path: PathBuf::from("/tmp/a.txt"),
            },
        ))
        .await;

        let history = bus.history().await;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].service, "test");
    }

    #[tokio::test]
    async fn history_ring_buffer_evicts_oldest() {
        let bus = EventBus::new();

        for i in 0..EVENT_HISTORY_SIZE + 10 {
            bus.push(make_event(
                &format!("src-{i}"),
                EventKind::FileModified {
                    path: PathBuf::from(format!("/tmp/{i}")),
                },
            ))
            .await;
        }

        let history = bus.history().await;
        assert_eq!(history.len(), EVENT_HISTORY_SIZE);
        assert_eq!(history[0].service, "src-10");
    }

    #[tokio::test]
    async fn push_broadcasts_to_subscriber() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();

        bus.push(make_event(
            "test",
            EventKind::FileDeleted {
                path: PathBuf::from("/tmp/gone"),
            },
        ))
        .await;

        let received = rx.recv().await.unwrap();
        assert_eq!(received.service, "test");
    }

    #[tokio::test]
    async fn history_returns_empty_initially() {
        let bus = EventBus::new();
        assert!(bus.history().await.is_empty());
    }
}
