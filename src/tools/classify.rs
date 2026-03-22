use crate::instructions::eval::{eval_action, Compliance};
use crate::instructions::extract::extract_text;
use crate::models::TraceAction;
use crate::tools::state::MlState;

/// Run classification on a tool action.
pub fn run(
    state: &MlState,
    tool_name: &str,
    tool_input: &serde_json::Value,
    _classifier_name: Option<&str>,
) -> String {
    let action = TraceAction::ToolCall {
        tool: tool_name.to_string(),
        input: tool_input.clone(),
    };

    let extracted = match extract_text(&action) {
        Some(e) => e,
        None => return "no classifiable content in this tool action".to_string(),
    };

    let mut output = String::new();

    // Audit against instructions.
    match eval_action(&extracted, &state.instructions, &state.embedder, 3) {
        Ok(result) => {
            if result.matches.is_empty() {
                output.push_str("no matching instructions found\n");
            } else {
                output.push_str("instruction matches:\n");
                for m in &result.matches {
                    let heading = m
                        .directive
                        .heading
                        .as_deref()
                        .unwrap_or("(no heading)");
                    let compliance = match m.compliance {
                        Compliance::Compliant => "relevant",
                        Compliance::Violation => "VIOLATION",
                        Compliance::Irrelevant => "weak match",
                    };
                    output.push_str(&format!(
                        "  {} (similarity: {:.2}, {})\n    source: {}:{}-{}\n",
                        heading,
                        m.similarity,
                        compliance,
                        m.directive.source.display(),
                        m.directive.line_start,
                        m.directive.line_end,
                    ));
                }
            }
        }
        Err(e) => {
            output.push_str(&format!("audit error: {e}\n"));
        }
    }

    // Classify if the classifier has been trained.
    let classifier = state.classifier.lock().unwrap();
    if !classifier.labels().is_empty() {
        match classifier.classify(&extracted.text) {
            Ok(pred) => {
                output.push_str(&format!(
                    "\nclassification: {} (confidence: {:.2})\n",
                    pred.label, pred.confidence
                ));
                for (label, score) in &pred.scores {
                    output.push_str(&format!("  {}: {:.2}\n", label, score));
                }
            }
            Err(e) => {
                output.push_str(&format!("classify error: {e}\n"));
            }
        }
    } else {
        output.push_str("\nclassifier not trained yet — use efms_label to add training examples\n");
    }

    output
}
