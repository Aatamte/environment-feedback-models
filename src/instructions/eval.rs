use crate::classifier::embedder::Embedder;
use crate::error::Result;
use crate::instructions::extract::ExtractedText;
use crate::instructions::parser::Directive;
use crate::instructions::InstructionSet;
use serde::{Deserialize, Serialize};

/// Similarity threshold below which a match is considered irrelevant.
pub const RELEVANCE_THRESHOLD: f32 = 0.25;

/// Whether the action likely complies with the matched directive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Compliance {
    /// The action is relevant to this directive and appears compliant.
    Compliant,
    /// The action violates this directive (determined by classifier, future).
    Violation,
    /// The match is too weak to make a determination.
    Irrelevant,
}

/// A single directive match with similarity and compliance info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectiveMatch {
    /// Index into the InstructionSet's directives vec.
    pub directive_index: usize,
    /// The matched directive.
    pub directive: Directive,
    /// Cosine similarity between the action embedding and the directive embedding.
    pub similarity: f32,
    /// Compliance assessment.
    pub compliance: Compliance,
}

/// Result of auditing an agent action against instruction directives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalResult {
    /// The extracted text that was audited.
    pub tool: String,
    /// The field that was extracted.
    pub field: String,
    /// Matched directives, sorted by relevance (most relevant first).
    pub matches: Vec<DirectiveMatch>,
}

/// Audit a single extracted action against an instruction set.
///
/// Embeds the extracted text, finds the top-k most similar directives,
/// and assesses compliance for each match.
pub fn eval_action(
    extracted: &ExtractedText,
    instructions: &InstructionSet,
    embedder: &Embedder,
    k: usize,
) -> Result<EvalResult> {
    let query_embedding = embedder.embed(&extracted.text)?;
    let similar = instructions.find_similar(&query_embedding, k);

    let matches = similar
        .into_iter()
        .map(|(idx, similarity)| {
            let compliance = if similarity >= RELEVANCE_THRESHOLD {
                Compliance::Compliant
            } else {
                Compliance::Irrelevant
            };

            DirectiveMatch {
                directive_index: idx,
                directive: instructions.directives[idx].clone(),
                similarity,
                compliance,
            }
        })
        .collect();

    Ok(EvalResult {
        tool: extracted.tool.clone(),
        field: extracted.field.clone(),
        matches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instructions::parser::Directive;
    use std::path::PathBuf;

    fn make_instruction_set(embeddings: Vec<Vec<f32>>) -> InstructionSet {
        let directives = embeddings
            .iter()
            .enumerate()
            .map(|(i, _)| Directive {
                source: PathBuf::from("test.md"),
                heading: Some(format!("## Section {i}")),
                text: format!("directive {i}"),
                line_start: i + 1,
                line_end: i + 1,
            })
            .collect();

        InstructionSet {
            directives,
            embeddings,
        }
    }

    #[test]
    fn compliance_above_threshold() {
        // High similarity → Compliant.
        let instructions = make_instruction_set(vec![vec![1.0, 0.0, 0.0]]);
        let extracted = ExtractedText {
            text: "test".into(),
            tool: "Edit".into(),
            field: "new_string".into(),
        };

        // Manually compute: if query embedding matches exactly, similarity = 1.0.
        let query = vec![1.0, 0.0, 0.0];
        let similar = instructions.find_similar(&query, 1);
        assert!(similar[0].1 > RELEVANCE_THRESHOLD);
    }

    #[test]
    fn compliance_below_threshold() {
        // Orthogonal vectors → Irrelevant.
        let instructions = make_instruction_set(vec![vec![1.0, 0.0, 0.0]]);
        let query = vec![0.0, 1.0, 0.0];
        let similar = instructions.find_similar(&query, 1);
        assert!(similar[0].1 < RELEVANCE_THRESHOLD);
    }

    #[test]
    fn audit_result_sorted_by_similarity() {
        let instructions = make_instruction_set(vec![
            vec![0.0, 1.0, 0.0], // orthogonal to query
            vec![1.0, 0.0, 0.0], // matches query exactly
            vec![0.5, 0.5, 0.0], // partial match
        ]);

        // find_similar already returns sorted results.
        let query = vec![1.0, 0.0, 0.0];
        let results = instructions.find_similar(&query, 3);
        assert_eq!(results[0].0, 1); // exact match first
        assert!(results[0].1 > results[1].1);
    }

    #[test]
    fn compliance_enum_serde_roundtrip() {
        let c = Compliance::Compliant;
        let json = serde_json::to_string(&c).unwrap();
        let restored: Compliance = serde_json::from_str(&json).unwrap();
        assert_eq!(c, restored);
    }
}
