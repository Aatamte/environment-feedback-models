pub mod parser;

use crate::config;
use crate::error::{EfmError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio::process::Command;
use tracing::info;

/// A module definition loaded from `.efms/modules/<name>.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Module {
    /// Unique name for this module.
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// Shell command to execute.
    pub command: String,
    /// Timeout in seconds (default 120).
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// Optional built-in parser name for structured output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse: Option<String>,
}

fn default_timeout() -> u64 {
    120
}

/// Result of running a module.
#[derive(Debug, Clone)]
pub struct ModuleResult {
    /// Module name.
    pub name: String,
    /// Whether the module passed.
    pub passed: bool,
    /// One-line summary (e.g., "36 passed, 0 failed").
    pub summary: String,
    /// Full stdout+stderr output.
    pub output: String,
    /// How long it took in milliseconds.
    pub duration_ms: u64,
}

/// Path to the modules directory.
pub fn modules_dir(root: &Path) -> PathBuf {
    root.join(config::CONFIG_DIR).join("modules")
}

/// Load all modules from `.efms/modules/`.
pub fn load_modules(root: &Path) -> Result<Vec<Module>> {
    let dir = modules_dir(root);
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut modules = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let contents = std::fs::read_to_string(&path)?;
            let module: Module = serde_json::from_str(&contents).map_err(|e| {
                EfmError::Server(format!("failed to parse {}: {e}", path.display()))
            })?;
            modules.push(module);
        }
    }

    modules.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(modules)
}

/// Load a single module by name.
pub fn load_module(root: &Path, name: &str) -> Result<Module> {
    let path = modules_dir(root).join(format!("{name}.json"));
    if !path.exists() {
        return Err(EfmError::Server(format!("module not found: {name}")));
    }
    let contents = std::fs::read_to_string(&path)?;
    let module: Module = serde_json::from_str(&contents)?;
    Ok(module)
}

/// Run a single module and return the result.
pub async fn run_module(module: &Module, root: &Path) -> ModuleResult {
    info!("running module: {}", module.name);
    let start = Instant::now();

    let result = Command::new("sh")
        .arg("-c")
        .arg(&module.command)
        .current_dir(root)
        .output()
        .await;

    let duration_ms = start.elapsed().as_millis() as u64;

    match result {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let full_output = format!("{stdout}{stderr}");
            let passed = output.status.success();

            let summary = match &module.parse {
                Some(p) if p == "cargo-test" => parser::parse_cargo_test(&full_output, passed),
                _ => {
                    if passed {
                        "passed".to_string()
                    } else {
                        format!("failed (exit {})", output.status.code().unwrap_or(-1))
                    }
                }
            };

            ModuleResult {
                name: module.name.clone(),
                passed,
                summary,
                output: full_output,
                duration_ms,
            }
        }
        Err(e) => ModuleResult {
            name: module.name.clone(),
            passed: false,
            summary: format!("error: {e}"),
            output: String::new(),
            duration_ms,
        },
    }
}

/// Run all modules and return results.
pub async fn run_all(root: &Path) -> Result<Vec<ModuleResult>> {
    let modules = load_modules(root)?;
    if modules.is_empty() {
        return Err(EfmError::Server(
            "no modules found in .efms/modules/".to_string(),
        ));
    }

    let mut results = Vec::new();
    for module in &modules {
        results.push(run_module(module, root).await);
    }
    Ok(results)
}

/// Run a specific module by name and return the result.
pub async fn run_one(root: &Path, name: &str) -> Result<ModuleResult> {
    let module = load_module(root, name)?;
    Ok(run_module(&module, root).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_serde_roundtrip() {
        let module = Module {
            name: "test".to_string(),
            description: "A test module".to_string(),
            command: "echo hello".to_string(),
            timeout_secs: 60,
            parse: Some("cargo-test".to_string()),
        };
        let json = serde_json::to_string(&module).unwrap();
        let deserialized: Module = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.name, "test");
        assert_eq!(deserialized.timeout_secs, 60);
        assert_eq!(deserialized.parse, Some("cargo-test".to_string()));
    }

    #[test]
    fn module_default_timeout() {
        let json = r#"{"name":"x","description":"x","command":"echo"}"#;
        let module: Module = serde_json::from_str(json).unwrap();
        assert_eq!(module.timeout_secs, 120);
        assert!(module.parse.is_none());
    }

    #[test]
    fn load_modules_empty_dir() {
        let dir = tempfile::tempdir().unwrap();
        let modules_path = dir.path().join(".efms").join("modules");
        std::fs::create_dir_all(&modules_path).unwrap();
        let modules = load_modules(dir.path()).unwrap();
        assert!(modules.is_empty());
    }

    #[test]
    fn load_modules_finds_json() {
        let dir = tempfile::tempdir().unwrap();
        let modules_path = dir.path().join(".efms").join("modules");
        std::fs::create_dir_all(&modules_path).unwrap();
        std::fs::write(
            modules_path.join("echo.json"),
            r#"{"name":"echo","description":"echo test","command":"echo hi"}"#,
        )
        .unwrap();
        let modules = load_modules(dir.path()).unwrap();
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].name, "echo");
    }

    #[test]
    fn load_module_not_found() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_module(dir.path(), "nope").is_err());
    }

    #[tokio::test]
    async fn run_module_echo() {
        let dir = tempfile::tempdir().unwrap();
        let module = Module {
            name: "echo".to_string(),
            description: "echo test".to_string(),
            command: "echo hello".to_string(),
            timeout_secs: 10,
            parse: None,
        };
        let result = run_module(&module, dir.path()).await;
        assert!(result.passed);
        assert_eq!(result.summary, "passed");
        assert!(result.output.contains("hello"));
    }

    #[tokio::test]
    async fn run_module_failure() {
        let dir = tempfile::tempdir().unwrap();
        let module = Module {
            name: "fail".to_string(),
            description: "fail test".to_string(),
            command: "exit 1".to_string(),
            timeout_secs: 10,
            parse: None,
        };
        let result = run_module(&module, dir.path()).await;
        assert!(!result.passed);
        assert!(result.summary.contains("failed"));
    }
}
