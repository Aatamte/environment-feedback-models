use crate::config::EnvironmentConfig;
use crate::error::Result;
use crate::models::EnvironmentEvent;
use crate::services::filesystem::FilesystemService;
use crate::services::git::GitService;
use crate::services::{EventBus, Service};
use std::collections::HashSet;
use std::path::Path;
use tokio::sync::mpsc;
use tracing::info;

/// The environment is a singleton that owns and orchestrates all services.
/// It reads the config to determine which services to start and which
/// events to forward to the event bus.
pub struct Environment {
    services: Vec<Box<dyn Service>>,
    event_filters: Vec<EventFilter>,
    bus: EventBus,
    env_tx: Option<mpsc::UnboundedSender<EnvironmentEvent>>,
}

/// Filter that decides which events from a service should be forwarded.
struct EventFilter {
    service_name: String,
    /// `None` means all events (wildcard).
    allowed_events: Option<HashSet<String>>,
}

impl EventFilter {
    fn accepts(&self, event: &EnvironmentEvent) -> bool {
        if event.service != self.service_name {
            return false;
        }
        match &self.allowed_events {
            None => true,
            Some(allowed) => allowed.contains(event.kind.type_name()),
        }
    }
}

impl Environment {
    /// Build an environment from config, rooted at the given path.
    pub fn from_config(config: &EnvironmentConfig, root: &Path, bus: EventBus) -> Self {
        let mut services: Vec<Box<dyn Service>> = Vec::new();
        let mut event_filters = Vec::new();

        if let Some(fs_config) = &config.services.filesystem {
            let watch_path = root.join(&fs_config.watch);
            let ignore_file = root.join(&fs_config.ignore_file);
            services.push(Box::new(FilesystemService::new(watch_path, ignore_file)));
            event_filters.push(EventFilter {
                service_name: "filesystem".to_string(),
                allowed_events: parse_event_filter(&fs_config.events),
            });
        }

        if let Some(git_config) = &config.services.git {
            services.push(Box::new(GitService::new(root.to_path_buf())));
            event_filters.push(EventFilter {
                service_name: "git".to_string(),
                allowed_events: parse_event_filter(&git_config.events),
            });
        }

        Self {
            services,
            event_filters,
            bus,
            env_tx: None,
        }
    }

    /// Start all services and begin forwarding filtered events to the bus.
    pub fn start(&mut self) -> Result<()> {
        let (env_tx, mut env_rx) = mpsc::unbounded_channel::<EnvironmentEvent>();

        // Spawn the filter/bridge task.
        let bus = self.bus.clone();
        let filters = std::mem::take(&mut self.event_filters);
        tokio::spawn(async move {
            while let Some(event) = env_rx.recv().await {
                if filters.iter().any(|f| f.accepts(&event)) {
                    info!("event: {}", event.kind);
                    bus.push(event).await;
                }
            }
        });
        // Put filters back (they were moved into the task, so recreate from scratch isn't needed;
        // we keep event_filters empty after start since the task owns them now).

        for service in &mut self.services {
            service.start(env_tx.clone())?;
        }

        self.env_tx = Some(env_tx);
        Ok(())
    }

    /// Stop all services.
    pub fn stop(&mut self) -> Result<()> {
        for service in &mut self.services {
            service.stop()?;
        }
        self.env_tx = None;
        Ok(())
    }
}

/// Parse the optional `events` list from config into a filter.
/// `None` or `["*"]` means all events.
fn parse_event_filter(events: &Option<Vec<String>>) -> Option<HashSet<String>> {
    match events {
        None => None,
        Some(list) if list.iter().any(|e| e == "*") => None,
        Some(list) => Some(list.iter().cloned().collect()),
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
    fn filter_accepts_all_when_wildcard() {
        let filter = EventFilter {
            service_name: "filesystem".to_string(),
            allowed_events: None,
        };
        let event = make_event(
            "filesystem",
            EventKind::FileCreated {
                path: PathBuf::from("/x"),
            },
        );
        assert!(filter.accepts(&event));
    }

    #[test]
    fn filter_rejects_wrong_service() {
        let filter = EventFilter {
            service_name: "git".to_string(),
            allowed_events: None,
        };
        let event = make_event(
            "filesystem",
            EventKind::FileCreated {
                path: PathBuf::from("/x"),
            },
        );
        assert!(!filter.accepts(&event));
    }

    #[test]
    fn filter_accepts_matching_event_type() {
        let mut allowed = HashSet::new();
        allowed.insert("FileCreated".to_string());
        let filter = EventFilter {
            service_name: "filesystem".to_string(),
            allowed_events: Some(allowed),
        };
        let event = make_event(
            "filesystem",
            EventKind::FileCreated {
                path: PathBuf::from("/x"),
            },
        );
        assert!(filter.accepts(&event));
    }

    #[test]
    fn filter_rejects_non_matching_event_type() {
        let mut allowed = HashSet::new();
        allowed.insert("FileCreated".to_string());
        let filter = EventFilter {
            service_name: "filesystem".to_string(),
            allowed_events: Some(allowed),
        };
        let event = make_event(
            "filesystem",
            EventKind::FileDeleted {
                path: PathBuf::from("/x"),
            },
        );
        assert!(!filter.accepts(&event));
    }

    #[test]
    fn parse_filter_none_means_all() {
        assert!(parse_event_filter(&None).is_none());
    }

    #[test]
    fn parse_filter_wildcard_means_all() {
        let events = Some(vec!["*".to_string()]);
        assert!(parse_event_filter(&events).is_none());
    }

    #[test]
    fn parse_filter_specific_events() {
        let events = Some(vec!["FileCreated".to_string(), "FileDeleted".to_string()]);
        let filter = parse_event_filter(&events).unwrap();
        assert!(filter.contains("FileCreated"));
        assert!(filter.contains("FileDeleted"));
        assert!(!filter.contains("FileModified"));
    }
}
