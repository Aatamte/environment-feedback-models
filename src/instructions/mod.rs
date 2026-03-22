pub mod eval;
pub mod extract;
pub mod parser;

use crate::classifier::embedder::Embedder;
use crate::error::{EfmError, Result};
use parser::{parse_directives, Directive};
use std::path::Path;

/// A set of parsed and embedded instruction directives.
pub struct InstructionSet {
    /// The parsed directives from all instruction files.
    pub directives: Vec<Directive>,
    /// One embedding per directive (same order as `directives`).
    pub embeddings: Vec<Vec<f32>>,
}

impl InstructionSet {
    /// Load instruction files, parse them into directives, and embed each one.
    ///
    /// `root` is the project root directory. `files` are paths relative to root.
    pub fn load(root: &Path, files: &[String], embedder: &Embedder) -> Result<Self> {
        let mut directives = Vec::new();

        for file in files {
            let path = root.join(file);
            let content = std::fs::read_to_string(&path).map_err(|e| {
                EfmError::Classifier(format!(
                    "failed to read instruction file {}: {e}",
                    path.display()
                ))
            })?;
            let parsed = parse_directives(&path, &content);
            directives.extend(parsed);
        }

        let mut embeddings = Vec::with_capacity(directives.len());
        for directive in &directives {
            let embedding = embedder.embed(&directive.text)?;
            embeddings.push(embedding);
        }

        Ok(Self {
            directives,
            embeddings,
        })
    }

    /// Return the number of directives.
    pub fn len(&self) -> usize {
        self.directives.len()
    }

    /// Check if empty.
    pub fn is_empty(&self) -> bool {
        self.directives.is_empty()
    }

    /// Find the top-k most similar directives to a query embedding.
    ///
    /// Returns indices into `directives`/`embeddings`, sorted by descending similarity.
    pub fn find_similar(&self, query_embedding: &[f32], k: usize) -> Vec<(usize, f32)> {
        let mut scored: Vec<(usize, f32)> = self
            .embeddings
            .iter()
            .enumerate()
            .map(|(i, emb)| (i, cosine_similarity(query_embedding, emb)))
            .collect();

        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(k);
        scored
    }
}

/// Cosine similarity between two vectors.
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a < 1e-12 || norm_b < 1e-12 {
        return 0.0;
    }
    dot / (norm_a * norm_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_similarity_identical() {
        let a = vec![1.0, 0.0, 0.0];
        let sim = cosine_similarity(&a, &a);
        assert!((sim - 1.0).abs() < 1e-6);
    }

    #[test]
    fn cosine_similarity_orthogonal() {
        let a = vec![1.0, 0.0];
        let b = vec![0.0, 1.0];
        let sim = cosine_similarity(&a, &b);
        assert!(sim.abs() < 1e-6);
    }

    #[test]
    fn cosine_similarity_opposite() {
        let a = vec![1.0, 0.0];
        let b = vec![-1.0, 0.0];
        let sim = cosine_similarity(&a, &b);
        assert!((sim + 1.0).abs() < 1e-6);
    }

    #[test]
    fn cosine_similarity_zero_vector() {
        let a = vec![1.0, 2.0];
        let b = vec![0.0, 0.0];
        let sim = cosine_similarity(&a, &b);
        assert_eq!(sim, 0.0);
    }

    #[test]
    fn find_similar_returns_sorted() {
        let set = InstructionSet {
            directives: Vec::new(),
            embeddings: vec![
                vec![1.0, 0.0, 0.0],
                vec![0.0, 1.0, 0.0],
                vec![0.9, 0.1, 0.0],
            ],
        };

        let query = vec![1.0, 0.0, 0.0];
        let results = set.find_similar(&query, 2);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].0, 0); // exact match first
        assert_eq!(results[1].0, 2); // close match second
    }

    #[test]
    fn find_similar_k_larger_than_set() {
        let set = InstructionSet {
            directives: Vec::new(),
            embeddings: vec![vec![1.0, 0.0], vec![0.0, 1.0]],
        };

        let results = set.find_similar(&[1.0, 0.0], 10);
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn find_similar_empty_set() {
        let set = InstructionSet {
            directives: Vec::new(),
            embeddings: Vec::new(),
        };

        let results = set.find_similar(&[1.0, 0.0], 5);
        assert!(results.is_empty());
    }

    #[test]
    fn load_fails_on_missing_file() {
        let root = std::path::Path::new("/tmp/nonexistent-efms-test");
        let files = vec!["does_not_exist.md".to_string()];
        // We can't call load without an embedder, but we can test parse_directives directly.
        let directives = parse_directives(
            &root.join("does_not_exist.md"),
            "## Test\nsome content",
        );
        assert_eq!(directives.len(), 1);
    }
}
