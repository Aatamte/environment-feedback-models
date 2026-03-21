use crate::environment::Environment;
use crate::error::Result;
use crate::models::{EnvironmentEvent, EventKind};
use chrono::Utc;
use notify::{Config, EventKind as NotifyEventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use tokio::sync::mpsc;
use tracing::{debug, error, info};

/// Watches a directory for filesystem changes and emits events.
pub struct FilesystemEnvironment {
    watch_path: PathBuf,
    watcher: Option<RecommendedWatcher>,
}

impl FilesystemEnvironment {
    /// Create a new filesystem environment watching the given path.
    pub fn new(watch_path: PathBuf) -> Self {
        Self {
            watch_path,
            watcher: None,
        }
    }
}

impl Environment for FilesystemEnvironment {
    fn name(&self) -> &str {
        "filesystem"
    }

    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()> {
        let source = self.name().to_string();

        let mut watcher = RecommendedWatcher::new(
            move |res: std::result::Result<notify::Event, notify::Error>| match res {
                Ok(event) => {
                    for kind in convert_event(&event) {
                        debug!("filesystem event: {kind}");
                        let env_event = EnvironmentEvent {
                            source: source.clone(),
                            kind,
                            timestamp: Utc::now(),
                            metadata: serde_json::Value::Null,
                        };
                        if tx.send(env_event).is_err() {
                            error!("event channel closed");
                        }
                    }
                }
                Err(e) => error!("watch error: {e}"),
            },
            Config::default(),
        )?;

        watcher.watch(&self.watch_path, RecursiveMode::Recursive)?;
        info!("watching {}", self.watch_path.display());
        self.watcher = Some(watcher);
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        if let Some(mut watcher) = self.watcher.take() {
            watcher.unwatch(&self.watch_path)?;
            info!("stopped watching {}", self.watch_path.display());
        }
        Ok(())
    }
}

/// Convert a `notify::Event` into zero or more [`EventKind`] values.
fn convert_event(event: &notify::Event) -> impl Iterator<Item = EventKind> + '_ {
    event.paths.iter().filter_map(|path| match &event.kind {
        NotifyEventKind::Create(_) => Some(EventKind::FileCreated(path.clone())),
        NotifyEventKind::Modify(_) => Some(EventKind::FileModified(path.clone())),
        NotifyEventKind::Remove(_) => Some(EventKind::FileDeleted(path.clone())),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, ModifyKind, RemoveKind};

    fn make_notify_event(kind: NotifyEventKind, paths: Vec<PathBuf>) -> notify::Event {
        notify::Event {
            kind,
            paths,
            attrs: Default::default(),
        }
    }

    #[test]
    fn convert_create_event() {
        let event = make_notify_event(
            NotifyEventKind::Create(CreateKind::File),
            vec![PathBuf::from("/tmp/new.txt")],
        );
        let kinds: Vec<_> = convert_event(&event).collect();
        assert_eq!(
            kinds,
            vec![EventKind::FileCreated(PathBuf::from("/tmp/new.txt"))]
        );
    }

    #[test]
    fn convert_modify_event() {
        let event = make_notify_event(
            NotifyEventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content)),
            vec![PathBuf::from("/tmp/changed.txt")],
        );
        let kinds: Vec<_> = convert_event(&event).collect();
        assert_eq!(
            kinds,
            vec![EventKind::FileModified(PathBuf::from("/tmp/changed.txt"))]
        );
    }

    #[test]
    fn convert_remove_event() {
        let event = make_notify_event(
            NotifyEventKind::Remove(RemoveKind::File),
            vec![PathBuf::from("/tmp/gone.txt")],
        );
        let kinds: Vec<_> = convert_event(&event).collect();
        assert_eq!(
            kinds,
            vec![EventKind::FileDeleted(PathBuf::from("/tmp/gone.txt"))]
        );
    }

    #[test]
    fn convert_other_event_is_empty() {
        let event = make_notify_event(NotifyEventKind::Other, vec![PathBuf::from("/tmp/x")]);
        let kinds: Vec<_> = convert_event(&event).collect();
        assert!(kinds.is_empty());
    }

    #[test]
    fn convert_event_multiple_paths() {
        let event = make_notify_event(
            NotifyEventKind::Create(CreateKind::File),
            vec![PathBuf::from("/tmp/a.txt"), PathBuf::from("/tmp/b.txt")],
        );
        let kinds: Vec<_> = convert_event(&event).collect();
        assert_eq!(kinds.len(), 2);
    }

    #[test]
    fn filesystem_environment_name() {
        let env = FilesystemEnvironment::new(PathBuf::from("/tmp"));
        assert_eq!(env.name(), "filesystem");
    }

    #[test]
    fn start_and_stop_on_real_dir() {
        let dir = tempfile::tempdir().unwrap();
        let mut env = FilesystemEnvironment::new(dir.path().to_path_buf());
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

        env.start(tx).unwrap();
        assert!(env.watcher.is_some());

        env.stop().unwrap();
        assert!(env.watcher.is_none());
    }

    #[test]
    fn stop_when_not_started_is_ok() {
        let mut env = FilesystemEnvironment::new(PathBuf::from("/tmp"));
        assert!(env.stop().is_ok());
    }
}
