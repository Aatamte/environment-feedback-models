use crate::error::Result;
use crate::models::{EnvironmentEvent, EventKind};
use crate::services::Service;
use chrono::Utc;
use git2::{Repository, StatusOptions};
use notify::{Config, EventKind as NotifyEventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tracing::{debug, error, info};

/// Watches git state for file changes and commits.
pub struct GitService {
    repo_path: PathBuf,
    watcher: Option<RecommendedWatcher>,
}

impl GitService {
    /// Create a new git service for the given repository path.
    pub fn new(repo_path: PathBuf) -> Self {
        Self {
            repo_path,
            watcher: None,
        }
    }
}

/// Snapshot of git file statuses for change detection.
type StatusSnapshot = HashMap<PathBuf, String>;

/// Read the current git status (modified/added/deleted files).
fn read_status(repo: &Repository) -> StatusSnapshot {
    let mut opts = StatusOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(false);

    let mut snapshot = HashMap::new();

    if let Ok(statuses) = repo.statuses(Some(&mut opts)) {
        for entry in statuses.iter() {
            if let Some(path) = entry.path() {
                let status = format_status(entry.status());
                if !status.is_empty() {
                    snapshot.insert(PathBuf::from(path), status);
                }
            }
        }
    }

    snapshot
}

/// Read the latest commit hash.
fn read_head_commit(repo: &Repository) -> Option<(String, String)> {
    let head = repo.head().ok()?;
    let commit = head.peel_to_commit().ok()?;
    let hash = commit.id().to_string();
    let message = commit.message().unwrap_or("").trim().to_string();
    Some((hash, message))
}

/// Convert git2 status flags to a human-readable string.
fn format_status(status: git2::Status) -> String {
    if status.is_wt_new() || status.is_index_new() {
        "added".to_string()
    } else if status.is_wt_modified() || status.is_index_modified() {
        "modified".to_string()
    } else if status.is_wt_deleted() || status.is_index_deleted() {
        "deleted".to_string()
    } else if status.is_wt_renamed() || status.is_index_renamed() {
        "renamed".to_string()
    } else {
        String::new()
    }
}

impl Service for GitService {
    fn name(&self) -> &str {
        "git"
    }

    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()> {
        let git_dir = self.repo_path.join(".git");
        if !git_dir.exists() {
            return Err(crate::error::EfmError::Server(format!(
                "no .git directory at {}",
                self.repo_path.display()
            )));
        }

        let repo = Repository::open(&self.repo_path)?;
        let last_status = Arc::new(Mutex::new(read_status(&repo)));
        let last_commit = Arc::new(Mutex::new(read_head_commit(&repo)));
        let repo_path = self.repo_path.clone();

        let mut watcher = RecommendedWatcher::new(
            move |res: std::result::Result<notify::Event, notify::Error>| {
                if let Ok(event) = res {
                    // Only care about changes inside .git/
                    let dominated = matches!(
                        event.kind,
                        NotifyEventKind::Create(_)
                            | NotifyEventKind::Modify(_)
                            | NotifyEventKind::Remove(_)
                    );
                    if !dominated {
                        return;
                    }

                    let repo = match Repository::open(&repo_path) {
                        Ok(r) => r,
                        Err(e) => {
                            error!("failed to open repo: {e}");
                            return;
                        }
                    };

                    // Check for new commits.
                    let current_commit = read_head_commit(&repo);
                    {
                        let mut prev = last_commit.lock().unwrap();
                        if current_commit != *prev {
                            if let Some((ref hash, ref message)) = current_commit {
                                debug!("git: new commit {}", &hash[..8]);
                                let event = EnvironmentEvent {
                                    service: "git".to_string(),
                                    kind: EventKind::GitNewCommit {
                                        hash: hash.clone(),
                                        message: message.clone(),
                                    },
                                    timestamp: Utc::now(),
                                    metadata: serde_json::Value::Null,
                                };
                                let _ = tx.send(event);
                            }
                            *prev = current_commit;
                        }
                    }

                    // Check for file status changes.
                    let current_status = read_status(&repo);
                    {
                        let mut prev = last_status.lock().unwrap();

                        // Find new or changed entries.
                        for (path, status) in &current_status {
                            let changed = match prev.get(path) {
                                Some(old_status) => old_status != status,
                                None => true,
                            };
                            if changed {
                                debug!("git: {} {}", status, path.display());
                                let event = EnvironmentEvent {
                                    service: "git".to_string(),
                                    kind: EventKind::GitFileChanged {
                                        path: path.clone(),
                                        status: status.clone(),
                                    },
                                    timestamp: Utc::now(),
                                    metadata: serde_json::Value::Null,
                                };
                                let _ = tx.send(event);
                            }
                        }

                        *prev = current_status;
                    }
                }
            },
            Config::default(),
        )?;

        // Watch .git/ directory for changes to HEAD, refs, index.
        watcher.watch(&git_dir, RecursiveMode::Recursive)?;
        info!("watching git state at {}", self.repo_path.display());
        self.watcher = Some(watcher);
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        if let Some(mut watcher) = self.watcher.take() {
            let git_dir = self.repo_path.join(".git");
            watcher.unwatch(&git_dir)?;
            info!("stopped watching git at {}", self.repo_path.display());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn init_temp_repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        Command::new("git")
            .args(["init"])
            .current_dir(&path)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.email", "test@test.com"])
            .current_dir(&path)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "Test"])
            .current_dir(&path)
            .output()
            .unwrap();
        (dir, path)
    }

    #[test]
    fn git_service_name() {
        let svc = GitService::new(PathBuf::from("/tmp"));
        assert_eq!(svc.name(), "git");
    }

    #[test]
    fn start_and_stop_on_real_repo() {
        let (_dir, path) = init_temp_repo();
        let mut svc = GitService::new(path);
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

        svc.start(tx).unwrap();
        assert!(svc.watcher.is_some());

        svc.stop().unwrap();
        assert!(svc.watcher.is_none());
    }

    #[test]
    fn start_fails_without_git_dir() {
        let dir = tempfile::tempdir().unwrap();
        let mut svc = GitService::new(dir.path().to_path_buf());
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert!(svc.start(tx).is_err());
    }

    #[test]
    fn stop_when_not_started_is_ok() {
        let mut svc = GitService::new(PathBuf::from("/tmp"));
        assert!(svc.stop().is_ok());
    }

    #[test]
    fn read_status_empty_repo() {
        let (_dir, path) = init_temp_repo();
        let repo = Repository::open(&path).unwrap();
        let status = read_status(&repo);
        assert!(status.is_empty());
    }

    #[test]
    fn read_status_with_untracked_file() {
        let (_dir, path) = init_temp_repo();
        std::fs::write(path.join("new.txt"), "hello").unwrap();
        let repo = Repository::open(&path).unwrap();
        let status = read_status(&repo);
        assert_eq!(status.len(), 1);
        assert_eq!(status[&PathBuf::from("new.txt")], "added");
    }

    #[test]
    fn read_head_commit_after_initial() {
        let (_dir, path) = init_temp_repo();
        std::fs::write(path.join("file.txt"), "content").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&path)
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "initial"])
            .current_dir(&path)
            .output()
            .unwrap();

        let repo = Repository::open(&path).unwrap();
        let (hash, message) = read_head_commit(&repo).unwrap();
        assert_eq!(hash.len(), 40);
        assert_eq!(message, "initial");
    }

    #[test]
    fn format_status_flags() {
        assert_eq!(format_status(git2::Status::WT_NEW), "added");
        assert_eq!(format_status(git2::Status::WT_MODIFIED), "modified");
        assert_eq!(format_status(git2::Status::WT_DELETED), "deleted");
        assert_eq!(format_status(git2::Status::WT_RENAMED), "renamed");
        assert_eq!(format_status(git2::Status::CURRENT), "");
    }
}
