use crate::error::{EfmError, Result};
use std::path::Path;

const MODEL_NAME: &str = "all-MiniLM-L6-v2";
const MODEL_DIR: &str = "models/minilm-l6-v2";
const BASE_URL: &str =
    "https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/main";

const FILES: &[&str] = &["model.safetensors", "tokenizer.json", "config.json"];

/// Default model directory path within `.efms/`.
pub fn default_model_dir(root: &Path) -> std::path::PathBuf {
    root.join(".efms").join(MODEL_DIR)
}

/// Download the MiniLM embedding model into `.efms/models/minilm-l6-v2/`.
pub async fn download_model(root: &Path) -> Result<()> {
    let dir = default_model_dir(root);

    // Check if already downloaded.
    if FILES.iter().all(|f| dir.join(f).exists()) {
        println!("{MODEL_NAME} already downloaded at {}", dir.display());
        return Ok(());
    }

    std::fs::create_dir_all(&dir)?;
    println!("downloading {MODEL_NAME} to {}", dir.display());

    let client = reqwest::Client::new();

    for file in FILES {
        let url = format!("{BASE_URL}/{file}");
        let dest = dir.join(file);

        print!("  {file}...");

        let response = client.get(&url).send().await.map_err(|e| {
            EfmError::Classifier(format!("failed to download {file}: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(EfmError::Classifier(format!(
                "failed to download {file}: HTTP {}",
                response.status()
            )));
        }

        let bytes = response.bytes().await.map_err(|e| {
            EfmError::Classifier(format!("failed to read {file}: {e}"))
        })?;

        std::fs::write(&dest, &bytes)?;
        println!(" done ({} bytes)", bytes.len());
    }

    println!("{MODEL_NAME} downloaded successfully");
    Ok(())
}
