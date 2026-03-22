use serde::{Deserialize, Serialize};

/// Result of classifying a code snippet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prediction {
    /// The predicted label.
    pub label: String,
    /// Confidence score in [0.0, 1.0].
    pub confidence: f64,
    /// All class probabilities, sorted by confidence descending.
    pub scores: Vec<(String, f64)>,
}

/// A trainable linear classifier head.
///
/// Maps embedding vectors to class probabilities via `softmax(W @ x + b)`.
/// Supports online learning via SGD and dynamic class addition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinearHead {
    /// Weight matrix: `weights[class_idx][embed_dim]`.
    weights: Vec<Vec<f64>>,
    /// Bias vector: one per class.
    biases: Vec<f64>,
    /// Ordered label names.
    labels: Vec<String>,
    /// Embedding dimensionality.
    embed_dim: usize,
    /// Learning rate for SGD.
    lr: f64,
}

impl LinearHead {
    /// Create a new empty classifier head.
    pub fn new(embed_dim: usize, lr: f64) -> Self {
        Self {
            weights: Vec::new(),
            biases: Vec::new(),
            labels: Vec::new(),
            embed_dim,
            lr,
        }
    }

    /// Register a new class label. Initializes weights to zero.
    pub fn add_class(&mut self, label: &str) {
        if self.labels.contains(&label.to_string()) {
            return;
        }
        self.labels.push(label.to_string());
        self.weights.push(vec![0.0; self.embed_dim]);
        self.biases.push(0.0);
    }

    /// Return the number of classes.
    pub fn num_classes(&self) -> usize {
        self.labels.len()
    }

    /// Return the registered labels.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Compute logits for a given embedding.
    fn logits(&self, embedding: &[f64]) -> Vec<f64> {
        self.weights
            .iter()
            .zip(self.biases.iter())
            .map(|(w, &b)| {
                let dot: f64 = w.iter().zip(embedding.iter()).map(|(wi, xi)| wi * xi).sum();
                dot + b
            })
            .collect()
    }

    /// Compute softmax probabilities from logits.
    fn softmax(logits: &[f64]) -> Vec<f64> {
        if logits.is_empty() {
            return Vec::new();
        }
        let max = logits.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let exps: Vec<f64> = logits.iter().map(|&l| (l - max).exp()).collect();
        let sum: f64 = exps.iter().sum();
        exps.iter().map(|&e| e / sum).collect()
    }

    /// Predict the class for an embedding vector.
    pub fn predict(&self, embedding: &[f64]) -> Prediction {
        if self.labels.is_empty() {
            return Prediction {
                label: String::new(),
                confidence: 0.0,
                scores: Vec::new(),
            };
        }

        let logits = self.logits(embedding);
        let probs = Self::softmax(&logits);

        let mut scores: Vec<(String, f64)> = self
            .labels
            .iter()
            .zip(probs.iter())
            .map(|(l, &p)| (l.clone(), p))
            .collect();
        scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let label = scores[0].0.clone();
        let confidence = scores[0].1;

        Prediction {
            label,
            confidence,
            scores,
        }
    }

    /// Perform one SGD step on a single example.
    ///
    /// Uses cross-entropy loss. Automatically adds the label class if unseen.
    /// Returns the loss value.
    pub fn train_step(&mut self, embedding: &[f64], label: &str) -> f64 {
        // Ensure the label exists.
        self.add_class(label);

        let target_idx = self
            .labels
            .iter()
            .position(|l| l == label)
            .expect("label was just added");

        let logits = self.logits(embedding);
        let probs = Self::softmax(&logits);

        // Cross-entropy loss: -log(prob[target]).
        let loss = -probs[target_idx].max(1e-15).ln();

        // Gradient of cross-entropy w.r.t. logits:
        //   grad[i] = prob[i] - (1 if i == target else 0)
        let mut grad_logits = probs.clone();
        grad_logits[target_idx] -= 1.0;

        // SGD update: W -= lr * grad_logits * embedding^T, b -= lr * grad_logits
        for (i, grad) in grad_logits.iter().enumerate() {
            for (j, &xj) in embedding.iter().enumerate() {
                self.weights[i][j] -= self.lr * grad * xj;
            }
            self.biases[i] -= self.lr * grad;
        }

        loss
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random_embedding(dim: usize, seed: u64) -> Vec<f64> {
        // Simple deterministic pseudo-random for tests.
        let mut x = seed;
        (0..dim)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                ((x >> 33) as f64) / (u32::MAX as f64) - 0.5
            })
            .collect()
    }

    #[test]
    fn new_head_is_empty() {
        let head = LinearHead::new(384, 0.01);
        assert_eq!(head.num_classes(), 0);
        assert!(head.labels().is_empty());
    }

    #[test]
    fn add_class_works() {
        let mut head = LinearHead::new(384, 0.01);
        head.add_class("good");
        head.add_class("bad");
        assert_eq!(head.num_classes(), 2);
        assert_eq!(head.labels(), &["good", "bad"]);
    }

    #[test]
    fn add_class_is_idempotent() {
        let mut head = LinearHead::new(384, 0.01);
        head.add_class("good");
        head.add_class("good");
        assert_eq!(head.num_classes(), 1);
    }

    #[test]
    fn predict_empty_head() {
        let head = LinearHead::new(384, 0.01);
        let emb = random_embedding(384, 42);
        let pred = head.predict(&emb);
        assert!(pred.label.is_empty());
        assert_eq!(pred.confidence, 0.0);
    }

    #[test]
    fn predict_returns_valid_probabilities() {
        let mut head = LinearHead::new(4, 0.01);
        head.add_class("a");
        head.add_class("b");
        let emb = vec![1.0, 0.5, -0.3, 0.8];
        let pred = head.predict(&emb);

        // Probabilities should sum to ~1.
        let total: f64 = pred.scores.iter().map(|(_, p)| p).sum();
        assert!((total - 1.0).abs() < 1e-10);

        // Confidence should be in [0, 1].
        assert!(pred.confidence >= 0.0 && pred.confidence <= 1.0);
    }

    #[test]
    fn train_step_reduces_loss() {
        let mut head = LinearHead::new(4, 0.1);
        // Need at least 2 classes for loss to be meaningful (single-class softmax is always 1.0).
        head.add_class("good");
        head.add_class("bad");
        let emb = vec![1.0, 0.5, -0.3, 0.8];

        let loss1 = head.train_step(&emb, "good");
        let loss2 = head.train_step(&emb, "good");
        let loss3 = head.train_step(&emb, "good");

        // Loss should decrease with repeated training on same example.
        assert!(loss2 < loss1, "loss2={loss2} should be < loss1={loss1}");
        assert!(loss3 < loss2, "loss3={loss3} should be < loss2={loss2}");
    }

    #[test]
    fn train_step_auto_adds_label() {
        let mut head = LinearHead::new(4, 0.1);
        let emb = vec![1.0, 0.0, 0.0, 0.0];
        head.train_step(&emb, "new_class");
        assert_eq!(head.num_classes(), 1);
        assert_eq!(head.labels(), &["new_class"]);
    }

    #[test]
    fn learns_to_separate_classes() {
        let mut head = LinearHead::new(4, 0.1);

        let good_emb = vec![1.0, 1.0, 0.0, 0.0];
        let bad_emb = vec![0.0, 0.0, 1.0, 1.0];

        // Train for several steps.
        for _ in 0..50 {
            head.train_step(&good_emb, "good");
            head.train_step(&bad_emb, "bad");
        }

        let pred_good = head.predict(&good_emb);
        assert_eq!(pred_good.label, "good");
        assert!(pred_good.confidence > 0.8);

        let pred_bad = head.predict(&bad_emb);
        assert_eq!(pred_bad.label, "bad");
        assert!(pred_bad.confidence > 0.8);
    }

    #[test]
    fn serialization_roundtrip() {
        let mut head = LinearHead::new(4, 0.01);
        head.add_class("x");
        head.add_class("y");
        let emb = vec![1.0, 0.5, -0.3, 0.8];
        head.train_step(&emb, "x");

        let json = serde_json::to_string(&head).unwrap();
        let restored: LinearHead = serde_json::from_str(&json).unwrap();

        let pred1 = head.predict(&emb);
        let pred2 = restored.predict(&emb);
        assert_eq!(pred1.label, pred2.label);
        assert!((pred1.confidence - pred2.confidence).abs() < 1e-10);
    }

    #[test]
    fn softmax_is_numerically_stable() {
        // Large logits should not cause overflow.
        let logits = vec![1000.0, 1001.0, 999.0];
        let probs = LinearHead::softmax(&logits);
        let total: f64 = probs.iter().sum();
        assert!((total - 1.0).abs() < 1e-10);
        assert!(probs.iter().all(|&p| p.is_finite()));
    }
}
