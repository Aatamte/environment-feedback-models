use crate::classifier::download::default_model_dir;
use crate::classifier::embedder::Embedder;
use crate::classifier::head::LinearHead;
use crate::classifier::store::ClassifierStore;
use crate::classifier::Classifier;
use crate::config::Config;
use crate::instructions::InstructionSet;
use std::path::Path;
use std::sync::Mutex;

/// Shared ML state, lazy-loaded on first tool call.
pub struct MlState {
    pub embedder: Embedder,
    pub instructions: InstructionSet,
    pub classifier: Mutex<Classifier>,
    pub store: ClassifierStore,
    pub active_name: Mutex<String>,
}

impl MlState {
    /// Initialize from a project root directory.
    pub fn init(root: &Path) -> Result<Self, String> {
        let config = Config::load(root)
            .map_err(|e| format!("failed to load config: {e}"))?
            .unwrap_or_default();

        let model_dir = if let Some(ref dir) = config.model_dir {
            root.join(dir)
        } else {
            default_model_dir(root)
        };

        if !model_dir.join("model.safetensors").exists() {
            return Err(format!(
                "model not found at {}. Run `efms download-model` first.",
                model_dir.display()
            ));
        }

        let embedder = Embedder::load(&model_dir)
            .map_err(|e| format!("failed to load embedder: {e}"))?;

        let instructions = InstructionSet::load(root, &config.instructions, &embedder)
            .map_err(|e| format!("failed to load instructions: {e}"))?;

        let store = ClassifierStore::new(root);

        // Try to load saved "default" head, otherwise create fresh.
        let head = match store.load("default") {
            Ok(Some(h)) => h,
            _ => LinearHead::new(embedder.hidden_size(), 0.01),
        };

        let classifier = Classifier::with_head(&model_dir, head)
            .map_err(|e| format!("failed to create classifier: {e}"))?;

        Ok(Self {
            embedder,
            instructions,
            classifier: Mutex::new(classifier),
            store,
            active_name: Mutex::new("default".to_string()),
        })
    }
}
