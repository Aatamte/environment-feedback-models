use crate::error::Result;
use crate::models::{EnvironmentEvent, EventKind};
use crate::services::Service;
use chrono::Utc;
use ignore::gitignore::Gitignore;
use notify::{Config, EventKind as NotifyEventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

/// Watches a directory for filesystem changes and emits events.
pub struct FilesystemService {
    watch_path: PathBuf,
    ignore_file: PathBuf,
    watcher: Option<RecommendedWatcher>,
}

impl FilesystemService {
    /// Create a new filesystem service watching the given path.
    pub fn new(watch_path: PathBuf, ignore_file: PathBuf) -> Self {
        Self {
            watch_path,
            ignore_file,
            watcher: None,
        }
    }
}

/// Load a gitignore file. Returns an empty matcher if the file doesn't exist.
fn load_gitignore(path: &Path) -> Gitignore {
    let (gi, err) = Gitignore::new(path);
    if let Some(e) = err {
        warn!("failed to parse ignore file {}: {e}", path.display());
    }
    gi
}

/// Check if a path should be ignored.
fn is_ignored(gitignore: &Gitignore, path: &Path) -> bool {
    gitignore.matched(path, path.is_dir()).is_ignore()
}

impl Service for FilesystemService {
    fn name(&self) -> &str {
        "filesystem"
    }

    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()> {
        let service_name = self.name().to_string();
        let gitignore = Arc::new(load_gitignore(&self.ignore_file));

        if self.ignore_file.exists() {
            info!("using ignore file: {}", self.ignore_file.display());
        }

        let mut watcher = RecommendedWatcher::new(
            move |res: std::result::Result<notify::Event, notify::Error>| match res {
                Ok(event) => {
                    for kind in convert_event(&event) {
                        let path = kind_path(&kind);
                        if is_ignored(&gitignore, path) {
                            debug!("ignored: {}", path.display());
                            continue;
                        }
                        debug!("filesystem event: {kind}");
                        let env_event = EnvironmentEvent {
                            service: service_name.clone(),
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
        NotifyEventKind::Create(_) => Some(EventKind::FileCreated { path: path.clone() }),
        NotifyEventKind::Modify(_) => Some(EventKind::FileModified { path: path.clone() }),
        NotifyEventKind::Remove(_) => Some(EventKind::FileDeleted { path: path.clone() }),
        _ => None,
    })
}

/// Extract the path from a filesystem event kind.
fn kind_path(kind: &EventKind) -> &Path {
    match kind {
        EventKind::FileCreated { path }
        | EventKind::FileModified { path }
        | EventKind::FileDeleted { path } => path,
        // Git events don't go through the filesystem filter.
        _ => Path::new(""),
    }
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
            vec![EventKind::FileCreated {
                path: PathBuf::from("/tmp/new.txt")
            }]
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
            vec![EventKind::FileModified {
                path: PathBuf::from("/tmp/changed.txt")
            }]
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
            vec![EventKind::FileDeleted {
                path: PathBuf::from("/tmp/gone.txt")
            }]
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
    fn filesystem_service_name() {
        let svc = FilesystemService::new(PathBuf::from("/tmp"), PathBuf::from(".gitignore"));
        assert_eq!(svc.name(), "filesystem");
    }

    #[test]
    fn start_and_stop_on_real_dir() {
        let dir = tempfile::tempdir().unwrap();
        let mut svc = FilesystemService::new(dir.path().to_path_buf(), PathBuf::from(".gitignore"));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

        svc.start(tx).unwrap();
        assert!(svc.watcher.is_some());

        svc.stop().unwrap();
        assert!(svc.watcher.is_none());
    }

    #[test]
    fn stop_when_not_started_is_ok() {
        let mut svc = FilesystemService::new(PathBuf::from("/tmp"), PathBuf::from(".gitignore"));
        assert!(svc.stop().is_ok());
    }
}
