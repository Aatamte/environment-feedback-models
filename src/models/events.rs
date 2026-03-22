use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// An event emitted by a service within the environment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentEvent {
    /// Name of the service that produced this event.
    pub service: String,
    /// What happened.
    pub kind: EventKind,
    /// When it happened.
    pub timestamp: DateTime<Utc>,
    /// Optional extra data attached to the event.
    #[serde(default)]
    pub metadata: serde_json::Value,
}

/// The kind of change that occurred.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EventKind {
    // -- Filesystem events --
    /// A file was created.
    FileCreated { path: PathBuf },
    /// A file was modified.
    FileModified { path: PathBuf },
    /// A file was deleted.
    FileDeleted { path: PathBuf },

    // -- Git events --
    /// A file was modified according to git status (working tree change).
    GitFileChanged { path: PathBuf, status: String },
    /// A new commit was made.
    GitNewCommit { hash: String, message: String },
}

impl EventKind {
    /// Return the type name of this event kind (matches the serde tag).
    pub fn type_name(&self) -> &'static str {
        match self {
            EventKind::FileCreated { .. } => "FileCreated",
            EventKind::FileModified { .. } => "FileModified",
            EventKind::FileDeleted { .. } => "FileDeleted",
            EventKind::GitFileChanged { .. } => "GitFileChanged",
            EventKind::GitNewCommit { .. } => "GitNewCommit",
        }
    }
}

impl std::fmt::Display for EventKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventKind::FileCreated { path } => write!(f, "created {}", path.display()),
            EventKind::FileModified { path } => write!(f, "modified {}", path.display()),
            EventKind::FileDeleted { path } => write!(f, "deleted {}", path.display()),
            EventKind::GitFileChanged { path, status } => {
                write!(f, "git {status} {}", path.display())
            }
            EventKind::GitNewCommit { hash, message } => {
                write!(f, "commit {} {message}", &hash[..8.min(hash.len())])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_kind_display() {
        let kind = EventKind::FileCreated {
            path: PathBuf::from("/tmp/test.txt"),
        };
        assert_eq!(kind.to_string(), "created /tmp/test.txt");

        let kind = EventKind::FileModified {
            path: PathBuf::from("/tmp/test.txt"),
        };
        assert_eq!(kind.to_string(), "modified /tmp/test.txt");

        let kind = EventKind::FileDeleted {
            path: PathBuf::from("/tmp/test.txt"),
        };
        assert_eq!(kind.to_string(), "deleted /tmp/test.txt");
    }

    #[test]
    fn event_kind_type_name() {
        assert_eq!(
            EventKind::FileCreated {
                path: PathBuf::from("/x")
            }
            .type_name(),
            "FileCreated"
        );
        assert_eq!(
            EventKind::FileModified {
                path: PathBuf::from("/x")
            }
            .type_name(),
            "FileModified"
        );
        assert_eq!(
            EventKind::FileDeleted {
                path: PathBuf::from("/x")
            }
            .type_name(),
            "FileDeleted"
        );
    }

    #[test]
    fn event_kind_serde_roundtrip() {
        let kind = EventKind::FileCreated {
            path: PathBuf::from("/tmp/hello.rs"),
        };
        let json = serde_json::to_string(&kind).unwrap();
        let deserialized: EventKind = serde_json::from_str(&json).unwrap();
        assert_eq!(kind, deserialized);
    }

    #[test]
    fn environment_event_serde_roundtrip() {
        let event = EnvironmentEvent {
            service: "filesystem".to_string(),
            kind: EventKind::FileModified {
                path: PathBuf::from("/src/main.rs"),
            },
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
            "service": "test",
            "kind": {"type": "FileCreated", "path": "/tmp/a"},
            "timestamp": "2025-01-01T00:00:00Z"
        }"#;
        let event: EnvironmentEvent = serde_json::from_str(json).unwrap();
        assert_eq!(event.metadata, serde_json::Value::Null);
    }
}
