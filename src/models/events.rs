use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// An event emitted by an environment source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentEvent {
    /// Name of the environment that produced this event.
    pub source: String,
    /// What happened.
    pub kind: EventKind,
    /// When it happened.
    pub timestamp: DateTime<Utc>,
    /// Optional extra data attached to the event.
    #[serde(default)]
    pub metadata: serde_json::Value,
}

/// The kind of change that occurred in an environment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "path")]
pub enum EventKind {
    /// A file was created.
    FileCreated(PathBuf),
    /// A file was modified.
    FileModified(PathBuf),
    /// A file was deleted.
    FileDeleted(PathBuf),
}

impl std::fmt::Display for EventKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventKind::FileCreated(p) => write!(f, "created {}", p.display()),
            EventKind::FileModified(p) => write!(f, "modified {}", p.display()),
            EventKind::FileDeleted(p) => write!(f, "deleted {}", p.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_kind_display() {
        let kind = EventKind::FileCreated(PathBuf::from("/tmp/test.txt"));
        assert_eq!(kind.to_string(), "created /tmp/test.txt");

        let kind = EventKind::FileModified(PathBuf::from("/tmp/test.txt"));
        assert_eq!(kind.to_string(), "modified /tmp/test.txt");

        let kind = EventKind::FileDeleted(PathBuf::from("/tmp/test.txt"));
        assert_eq!(kind.to_string(), "deleted /tmp/test.txt");
    }

    #[test]
    fn event_kind_serde_roundtrip() {
        let kind = EventKind::FileCreated(PathBuf::from("/tmp/hello.rs"));
        let json = serde_json::to_string(&kind).unwrap();
        let deserialized: EventKind = serde_json::from_str(&json).unwrap();
        assert_eq!(kind, deserialized);
    }

    #[test]
    fn environment_event_serde_roundtrip() {
        let event = EnvironmentEvent {
            source: "filesystem".to_string(),
            kind: EventKind::FileModified(PathBuf::from("/src/main.rs")),
            timestamp: Utc::now(),
            metadata: serde_json::json!({"size": 1024}),
        };
        let json = serde_json::to_string(&event).unwrap();
        let deserialized: EnvironmentEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(event, deserialized);
    }

    #[test]
    fn environment_event_default_metadata() {
        let json = r#"{
            "source": "test",
            "kind": {"type": "FileCreated", "path": "/tmp/a"},
            "timestamp": "2025-01-01T00:00:00Z"
        }"#;
        let event: EnvironmentEvent = serde_json::from_str(json).unwrap();
        assert_eq!(event.metadata, serde_json::Value::Null);
    }
}
