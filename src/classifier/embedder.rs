use crate::error::{EfmError, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config as BertConfig};
use std::path::Path;
use tokenizers::Tokenizer;

/// Wraps a frozen MiniLM model for producing text embeddings.
pub struct Embedder {
    model: BertModel,
    tokenizer: Tokenizer,
    device: Device,
    hidden_size: usize,
}

impl Embedder {
    /// Load a BERT/MiniLM model from a directory containing:
    /// - `model.safetensors`
    /// - `tokenizer.json`
    /// - `config.json`
    pub fn load(model_dir: &Path) -> Result<Self> {
        let device = Device::Cpu;

        let config_path = model_dir.join("config.json");
        let config_str = std::fs::read_to_string(&config_path).map_err(|e| {
            EfmError::Classifier(format!("failed to read {}: {e}", config_path.display()))
        })?;
        let config: BertConfig = serde_json::from_str(&config_str).map_err(|e| {
            EfmError::Classifier(format!("failed to parse config.json: {e}"))
        })?;
        let hidden_size = config.hidden_size;

        let weights_path = model_dir.join("model.safetensors");
        let weights_data = std::fs::read(&weights_path).map_err(|e| {
            EfmError::Classifier(format!(
                "failed to read {}: {e}",
                weights_path.display()
            ))
        })?;
        let vb = VarBuilder::from_buffered_safetensors(weights_data, DType::F32, &device)
            .map_err(|e| EfmError::Classifier(format!("failed to load weights: {e}")))?;

        let model = BertModel::load(vb, &config)
            .map_err(|e| EfmError::Classifier(format!("failed to build model: {e}")))?;

        let tokenizer_path = model_dir.join("tokenizer.json");
        let tokenizer = Tokenizer::from_file(&tokenizer_path).map_err(|e| {
            EfmError::Classifier(format!(
                "failed to load {}: {e}",
                tokenizer_path.display()
            ))
        })?;

        Ok(Self {
            model,
            tokenizer,
            device,
            hidden_size,
        })
    }

    /// Embed a single text string into a fixed-size vector.
    ///
    /// Uses mean pooling over the token embeddings (excluding padding).
    pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
        let encoding = self
            .tokenizer
            .encode(text, true)
            .map_err(|e| EfmError::Classifier(format!("tokenization failed: {e}")))?;

        let input_ids = encoding.get_ids().to_vec();
        let token_type_ids = encoding.get_type_ids().to_vec();
        let attention_mask: Vec<f32> = encoding
            .get_attention_mask()
            .iter()
            .map(|&m| m as f32)
            .collect();
        let seq_len = input_ids.len();

        let input_ids = Tensor::new(input_ids.as_slice(), &self.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| EfmError::Classifier(format!("tensor error: {e}")))?;
        let token_type_ids = Tensor::new(token_type_ids.as_slice(), &self.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| EfmError::Classifier(format!("tensor error: {e}")))?;
        let attention_mask_tensor = Tensor::new(attention_mask.as_slice(), &self.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| EfmError::Classifier(format!("tensor error: {e}")))?;

        // Forward pass through frozen model.
        let output = self
            .model
            .forward(&input_ids, &token_type_ids, Some(&attention_mask_tensor))
            .map_err(|e| EfmError::Classifier(format!("forward pass failed: {e}")))?;

        // Mean pooling: sum token embeddings weighted by attention mask, divide by mask sum.
        let mask = Tensor::new(attention_mask.as_slice(), &self.device)
            .and_then(|t| t.unsqueeze(0))
            .and_then(|t| t.unsqueeze(2))
            .and_then(|t| t.broadcast_as((1, seq_len, self.hidden_size)))
            .map_err(|e| EfmError::Classifier(format!("mask error: {e}")))?;

        let masked = output
            .broadcast_mul(&mask)
            .and_then(|t| t.sum(1))
            .map_err(|e| EfmError::Classifier(format!("pooling error: {e}")))?;

        let mask_sum = mask
            .sum(1)
            .and_then(|t| t.clamp(1e-9, f64::MAX))
            .map_err(|e| EfmError::Classifier(format!("mask sum error: {e}")))?;

        let pooled = masked
            .broadcast_div(&mask_sum)
            .map_err(|e| EfmError::Classifier(format!("div error: {e}")))?;

        // L2 normalize.
        let norm = pooled
            .sqr()
            .and_then(|t| t.sum(1))
            .and_then(|t| t.sqrt())
            .and_then(|t| t.clamp(1e-12, f64::MAX))
            .map_err(|e| EfmError::Classifier(format!("norm error: {e}")))?;

        let normalized = pooled
            .broadcast_div(&norm)
            .map_err(|e| EfmError::Classifier(format!("normalize error: {e}")))?;

        let embedding: Vec<f32> = normalized
            .squeeze(0)
            .and_then(|t| t.to_vec1())
            .map_err(|e| EfmError::Classifier(format!("extraction error: {e}")))?;

        Ok(embedding)
    }

    /// Embed a batch of text strings.
    pub fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        // For simplicity, process sequentially. Batched tensor ops can be added later.
        texts.iter().map(|t| self.embed(t)).collect()
    }

    /// Return the dimensionality of the embedding vectors.
    pub fn hidden_size(&self) -> usize {
        self.hidden_size
    }
}
