use crate::error::{EfmError, Result};
use clap::Parser;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::info;

/// Name of the config directory.
pub const CONFIG_DIR: &str = ".efms";

/// Name of the config file within the config directory.
pub const CONFIG_FILE: &str = "config.json";

/// Top-level CLI for the EFMS binary.
#[derive(Parser, Debug)]
#[command(
    name = "efms",
    about = "Environment Feedback Models — observe your environment and steer agents",
    version,
    after_help = "Examples:\n  efms init              Create .efms/config.json in current directory\n  efms start             Start the server\n  efms stop              Stop the server\n  efms status            Check server and environment status\n  efms download-model    Download the MiniLM embedding model\n  efms label 'code' good Label a code example for training\n  efms classify          Classify a tool action from stdin\n  efms eval              Evaluate a tool action against instructions"
)]
pub enum Cli {
    /// Initialize a new .efms/ config directory.
    Init,
    /// Start the EFMS server.
    Start(ServeArgs),
    /// Stop the EFMS server.
    Stop,
    /// Show server and environment status.
    Status,
    /// Ingest a trace from stdin (used by hooks).
    Ingest(IngestArgs),
    /// Import a full transcript file.
    Import(ImportArgs),
    /// View trace sessions and entries.
    Traces(TracesArgs),
    /// Download the embedding model.
    DownloadModel,
    /// Classify a tool action from stdin. Used as a PreToolUse hook.
    Classify(ClassifyArgs),
    /// Label a code example for classifier training.
    Label(LabelArgs),
    /// Evaluate a tool action against project instructions from stdin.
    Eval(EvalArgs),
}

/// Arguments for the `classify` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct ClassifyArgs {
    /// Confidence threshold to block (exit code 2). Default 0.7.
    #[arg(long, default_value = "0.7")]
    pub threshold: f64,
}

/// Arguments for the `label` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct LabelArgs {
    /// The code snippet to label.
    pub code: String,
    /// The label (e.g., "good", "bad").
    pub label: String,
    /// Classifier name.
    #[arg(long, default_value = "default")]
    pub name: String,
}

/// Arguments for the `eval` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct EvalArgs {
    /// Number of top directive matches to show.
    #[arg(long, default_value = "5")]
    pub top_k: usize,
}

/// Arguments for the `traces` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct TracesArgs {
    #[command(subcommand)]
    pub command: TracesCommand,
}

/// Traces subcommands.
#[derive(Parser, Debug, Clone)]
pub enum TracesCommand {
    /// List recent sessions.
    Sessions {
        /// Number of sessions to show.
        #[arg(short, long, default_value = "10")]
        limit: u32,
    },
    /// Show traces for a session.
    Show {
        /// Session ID (or "latest" for the most recent).
        session: String,
        /// Number of traces to show.
        #[arg(short, long, default_value = "50")]
        limit: u32,
    },
    /// Show trace counts by action type for a session.
    Summary {
        /// Session ID (or "latest" for the most recent).
        session: String,
    },
}

/// Arguments for the `ingest` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct IngestArgs {
    /// Adapter name ("claude-code", "codex", or "auto" to detect from input).
    #[arg(long, default_value = "auto")]
    pub adapter: String,
}

/// Arguments for the `import` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct ImportArgs {
    /// Adapter name.
    #[arg(long, default_value = "claude-code")]
    pub adapter: String,
    /// Path to transcript JSONL file.
    pub path: Option<PathBuf>,
    /// Auto-detect the most recent transcript for this project.
    #[arg(long)]
    pub latest: bool,
}

/// Arguments for the `serve` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct ServeArgs {
    /// Port to listen on (overrides config).
    #[arg(long)]
    pub port: Option<u16>,
}

/// Top-level config stored in `.efms/config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Port the server listens on.
    #[serde(default = "default_port")]
    pub port: u16,
    /// Enable MCP server on the HTTP port.
    #[serde(default = "default_true")]
    pub mcp: bool,
    /// Instruction files to parse and embed (paths relative to project root).
    #[serde(default)]
    pub instructions: Vec<String>,
    /// Path to the embedding model directory (relative to project root).
    #[serde(default)]
    pub model_dir: Option<String>,
    /// Environment configuration.
    #[serde(default)]
    pub environment: EnvironmentConfig,
}

fn default_true() -> bool {
    true
}

fn default_port() -> u16 {
    6637
}

/// Configuration for the environment and its services.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EnvironmentConfig {
    /// Service configurations. Presence of a key means the service is enabled.
    #[serde(default)]
    pub services: ServicesConfig,
}

/// Which services are enabled and how they are configured.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServicesConfig {
    /// Filesystem watching service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filesystem: Option<FilesystemServiceConfig>,
    /// Git watching service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitServiceConfig>,
}

/// Configuration for the git service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitServiceConfig {
    /// Event types to subscribe to. `None` or `["*"]` means all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
}

/// Configuration for the filesystem service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilesystemServiceConfig {
    /// Directory to watch (relative to project root).
    #[serde(default = "default_watch")]
    pub watch: PathBuf,
    /// Event types to subscribe to. `None` or `["*"]` means all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
    /// Path to ignore file (gitignore format). Defaults to `.gitignore`.
    #[serde(default = "default_ignore_file")]
    pub ignore_file: PathBuf,
}

fn default_ignore_file() -> PathBuf {
    PathBuf::from(".gitignore")
}

fn default_watch() -> PathBuf {
    PathBuf::from(".")
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: default_port(),
            mcp: default_true(),
            instructions: Vec::new(),
            model_dir: None,
            environment: EnvironmentConfig {
                services: ServicesConfig {
                    filesystem: Some(FilesystemServiceConfig {
                        watch: default_watch(),
                        events: None,
                        ignore_file: default_ignore_file(),
                    }),
                    git: None,
                },
            },
        }
    }
}

impl Config {
    /// Return the path to the `.efms/` directory relative to `root`.
    pub fn dir(root: &Path) -> PathBuf {
        root.join(CONFIG_DIR)
    }

    /// Return the path to `config.json` relative to `root`.
    pub fn file(root: &Path) -> PathBuf {
        Self::dir(root).join(CONFIG_FILE)
    }

    /// Return the path to the PID file.
    pub fn pid_file(root: &Path) -> PathBuf {
        Self::dir(root).join("pid")
    }

    /// Load config from `.efms/config.json` in the given root directory.
    /// Returns `None` if the file does not exist.
    pub fn load(root: &Path) -> Result<Option<Self>> {
        let path = Self::file(root);
        if !path.exists() {
            return Ok(None);
        }
        let contents = std::fs::read_to_string(&path)?;
        let config: Self = serde_json::from_str(&contents)?;
        info!("loaded config from {}", path.display());
        Ok(Some(config))
    }

    /// Save this config to `.efms/config.json` in the given root directory.
    pub fn save(&self, root: &Path) -> Result<()> {
        let dir = Self::dir(root);
        std::fs::create_dir_all(&dir)?;
        let path = Self::file(root);
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(&path, json)?;
        Ok(())
    }

    /// Merge CLI overrides into this config. CLI args take precedence.
    pub fn merge_cli(&mut self, args: &ServeArgs) {
        if let Some(port) = args.port {
            self.port = port;
        }
    }

    /// Resolve a config from disk + CLI args.
    pub fn resolve(root: &Path, args: &ServeArgs) -> Result<Self> {
        let mut config = Self::load(root)?.unwrap_or_default();
        config.merge_cli(args);
        Ok(config)
    }
}

/// Initialize a new `.efms/` directory with a default `config.json`.
pub fn init(root: &Path) -> Result<()> {
    let config_path = Config::file(root);
    if config_path.exists() {
        return Err(EfmError::Server(format!(
            "{} already exists",
            config_path.display()
        )));
    }
    let mut config = Config::default();

    // Enable git service if .git/ exists.
    if root.join(".git").exists() {
        config.environment.services.git = Some(GitServiceConfig { events: None });
    }

    config.save(root)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_has_filesystem_enabled() {
        let config = Config::default();
        assert_eq!(config.port, 6637);
        assert!(config.environment.services.filesystem.is_some());
        let fs = config.environment.services.filesystem.as_ref().unwrap();
        assert_eq!(fs.watch, PathBuf::from("."));
        assert!(fs.events.is_none());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::default();
        config.save(dir.path()).unwrap();

        let loaded = Config::load(dir.path()).unwrap().unwrap();
        assert_eq!(loaded.port, 6637);
        assert!(loaded.environment.services.filesystem.is_some());
    }

    #[test]
    fn load_returns_none_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Config::load(dir.path()).unwrap().is_none());
    }

    #[test]
    fn merge_cli_overrides_port() {
        let mut config = Config::default();
        let args = ServeArgs { port: Some(9999) };
        config.merge_cli(&args);
        assert_eq!(config.port, 9999);
    }

    #[test]
    fn merge_cli_preserves_defaults_when_none() {
        let mut config = Config::default();
        let args = ServeArgs { port: None };
        config.merge_cli(&args);
        assert_eq!(config.port, 6637);
    }

    #[test]
    fn init_creates_config() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path()).unwrap();
        assert!(Config::file(dir.path()).exists());
    }

    #[test]
    fn init_fails_if_already_exists() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path()).unwrap();
        assert!(init(dir.path()).is_err());
    }

    #[test]
    fn config_with_event_filter() {
        let json = r#"{
            "port": 3100,
            "environment": {
                "services": {
                    "filesystem": {
                        "watch": "src",
                        "events": ["FileCreated", "FileDeleted"]
                    }
                }
            }
        }"#;
        let config: Config = serde_json::from_str(json).unwrap();
        let fs = config.environment.services.filesystem.unwrap();
        assert_eq!(fs.watch, PathBuf::from("src"));
        let events = fs.events.unwrap();
        assert_eq!(events.len(), 2);
        assert!(events.contains(&"FileCreated".to_string()));
    }

    #[test]
    fn config_with_wildcard_events() {
        let json = r#"{
            "port": 3100,
            "environment": {
                "services": {
                    "filesystem": {
                        "watch": ".",
                        "events": ["*"]
                    }
                }
            }
        }"#;
        let config: Config = serde_json::from_str(json).unwrap();
        let fs = config.environment.services.filesystem.unwrap();
        let events = fs.events.unwrap();
        assert_eq!(events, vec!["*"]);
    }

    #[test]
    fn config_without_filesystem_service() {
        let json = r#"{"port": 3100, "environment": {"services": {}}}"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert!(config.environment.services.filesystem.is_none());
    }
}
