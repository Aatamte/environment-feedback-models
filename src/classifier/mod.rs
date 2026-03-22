pub mod download;
pub mod embedder;
pub mod head;
pub mod store;

use crate::error::Result;
use embedder::Embedder;
use head::{LinearHead, Prediction};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A labeled code example for training.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Example {
    /// The code snippet.
    pub code: String,
    /// The label (e.g., "good", "bad").
    pub label: String,
}

/// A code classifier combining a frozen transformer embedder with a trainable linear head.
///
/// The embedder (MiniLM) produces fixed-size embeddings from code snippets.
/// The linear head is trained online via SGD to classify those embeddings.
pub struct Classifier {
    embedder: Embedder,
    head: LinearHead,
}

impl Classifier {
    /// Load the embedder from a model directory and create a fresh classifier head.
    ///
    /// The directory should contain `model.safetensors`, `tokenizer.json`, and `config.json`.
    pub fn new(model_dir: &Path) -> Result<Self> {
        let embedder = Embedder::load(model_dir)?;
        let head = LinearHead::new(embedder.hidden_size(), 0.01);
        Ok(Self { embedder, head })
    }

    /// Load the embedder and restore a previously saved head.
    pub fn with_head(model_dir: &Path, head: LinearHead) -> Result<Self> {
        let embedder = Embedder::load(model_dir)?;
        Ok(Self { embedder, head })
    }

    /// Classify a code snippet.
    pub fn classify(&self, code: &str) -> Result<Prediction> {
        let embedding = self.embedder.embed(code)?;
        let embedding_f64: Vec<f64> = embedding.iter().map(|&x| x as f64).collect();
        Ok(self.head.predict(&embedding_f64))
    }

    /// Perform one SGD training step on a single example.
    ///
    /// Returns the cross-entropy loss.
    pub fn train_step(&mut self, example: &Example) -> Result<f64> {
        let embedding = self.embedder.embed(&example.code)?;
        let embedding_f64: Vec<f64> = embedding.iter().map(|&x| x as f64).collect();
        Ok(self.head.train_step(&embedding_f64, &example.label))
    }

    /// Train on a batch of examples (sequential SGD steps).
    ///
    /// Returns the average loss over the batch.
    pub fn train_batch(&mut self, examples: &[Example]) -> Result<f64> {
        if examples.is_empty() {
            return Ok(0.0);
        }
        let mut total_loss = 0.0;
        for example in examples {
            total_loss += self.train_step(example)?;
        }
        Ok(total_loss / examples.len() as f64)
    }

    /// Return the known labels.
    pub fn labels(&self) -> &[String] {
        self.head.labels()
    }

    /// Register a new class label.
    pub fn add_label(&mut self, label: &str) {
        self.head.add_class(label);
    }

    /// Get a reference to the head (for serialization).
    pub fn head(&self) -> &LinearHead {
        &self.head
    }
}
