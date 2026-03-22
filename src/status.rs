use crate::classifier::download::default_model_dir;
use crate::classifier::store::ClassifierStore;
use crate::config::Config;
use crate::error::Result;
use crate::instructions::parser::parse_directives;
use crate::models::EnvironmentEvent;
use std::path::Path;

/// Result of checking the efms status.
pub struct Status {
    pub config_found: bool,
    pub config: Option<Config>,
    pub server_running: bool,
    pub recent_events: Option<Vec<EnvironmentEvent>>,
    pub instruction_files: Vec<InstructionFileInfo>,
    pub model_downloaded: bool,
    pub model_dir: Option<String>,
    pub model_size_bytes: u64,
    pub classifiers: Vec<ClassifierInfo>,
    pub db_size_bytes: u64,
    pub efms_dir_size_bytes: u64,
}

/// Info about a parsed instruction file.
pub struct InstructionFileInfo {
    pub path: String,
    pub directive_count: usize,
    pub size_bytes: u64,
}

/// Info about a saved classifier.
pub struct ClassifierInfo {
    pub name: String,
    pub num_classes: usize,
    pub size_bytes: u64,
    pub labels: Vec<String>,
}

/// Check the status of the efms environment.
pub async fn check(root: &Path) -> Result<Status> {
    let config = Config::load(root)?;
    let config_found = config.is_some();

    let (server_running, recent_events) = if let Some(ref cfg) = config {
        check_server(cfg.port).await
    } else {
        (false, None)
    };

    // Instruction files.
    let instruction_files = if let Some(ref cfg) = config {
        cfg.instructions
            .iter()
            .map(|file| {
                let path = root.join(file);
                let (count, size_bytes) = if path.exists() {
                    let content = std::fs::read_to_string(&path).unwrap_or_default();
                    let count = parse_directives(&path, &content).len();
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    (count, size)
                } else {
                    (0, 0)
                };
                InstructionFileInfo {
                    path: file.clone(),
                    directive_count: count,
                    size_bytes,
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    // Model status.
    let model_dir_path = if let Some(ref cfg) = config {
        if let Some(ref dir) = cfg.model_dir {
            Some(root.join(dir))
        } else {
            Some(default_model_dir(root))
        }
    } else {
        Some(default_model_dir(root))
    };

    let model_downloaded = model_dir_path
        .as_ref()
        .map(|p| p.join("model.safetensors").exists())
        .unwrap_or(false);

    let model_size_bytes = model_dir_path
        .as_ref()
        .map(|p| dir_size(p))
        .unwrap_or(0);

    let model_dir = model_dir_path.map(|p| {
        p.strip_prefix(root)
            .unwrap_or(&p)
            .display()
            .to_string()
    });

    // Classifier store.
    let store = ClassifierStore::new(root);
    let classifiers = store
        .list()
        .unwrap_or_default()
        .iter()
        .filter_map(|name| {
            let head = store.load(name).ok()??;
            let size_bytes = store.file_size(name).unwrap_or(0);
            Some(ClassifierInfo {
                name: name.clone(),
                num_classes: head.num_classes(),
                labels: head.labels().to_vec(),
                size_bytes,
            })
        })
        .collect();

    // DB size.
    let db_path = root.join(".efms").join("efms.db");
    let db_size_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);

    // Total .efms/ size.
    let efms_dir_size_bytes = dir_size(&root.join(".efms"));

    Ok(Status {
        config_found,
        config,
        server_running,
        recent_events,
        instruction_files,
        model_downloaded,
        model_dir,
        model_size_bytes,
        classifiers,
        db_size_bytes,
        efms_dir_size_bytes,
    })
}

/// Try to reach the running server and fetch recent events.
async fn check_server(port: u16) -> (bool, Option<Vec<EnvironmentEvent>>) {
    let health_url = format!("http://127.0.0.1:{port}/health");
    let history_url = format!("http://127.0.0.1:{port}/events/history");

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(_) => return (false, None),
    };

    let healthy = client
        .get(&health_url)
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);

    if !healthy {
        return (false, None);
    }

    let events = match client.get(&history_url).send().await {
        Ok(resp) => resp.json::<Vec<EnvironmentEvent>>().await.ok(),
        Err(_) => None,
    };

    (true, events)
}

/// Recursively compute the total size of a directory in bytes.
fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.is_file() {
                total += meta.len();
            } else if meta.is_dir() {
                total += dir_size(&entry.path());
            }
        }
    }
    total
}
