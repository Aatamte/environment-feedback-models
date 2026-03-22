use crate::instructions::eval::{eval_action, Compliance};
use crate::instructions::extract::extract_text;
use crate::models::TraceAction;
use crate::tools::state::MlState;

/// Audit a tool action against project instructions.
pub fn run(state: &MlState, tool_name: &str, tool_input: &serde_json::Value) -> String {
    let action = TraceAction::ToolCall {
        tool: tool_name.to_string(),
        input: tool_input.clone(),
    };

    let extracted = match extract_text(&action) {
        Some(e) => e,
        None => return "no evaluable content in this tool action".to_string(),
    };

    match eval_action(&extracted, &state.instructions, &state.embedder, 5) {
        Ok(result) => {
            if result.matches.is_empty() {
                return "no matching instructions found".to_string();
            }

            let mut output = format!(
                "evaluating {} action (field: {})\n\nmatched directives:\n",
                result.tool, result.field
            );

            for (i, m) in result.matches.iter().enumerate() {
                let heading = m
                    .directive
                    .heading
                    .as_deref()
                    .unwrap_or("(preamble)");
                let compliance = match m.compliance {
                    Compliance::Compliant => "relevant",
                    Compliance::Violation => "VIOLATION",
                    Compliance::Irrelevant => "weak match",
                };
                let indented: String = m.directive.text.lines()
                    .map(|l| format!("     {l}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                output.push_str(&format!(
                    "\n{}. {} (similarity: {:.2}, {})\n   source: {}:{}-{}\n{}\n",
                    i + 1,
                    heading,
                    m.similarity,
                    compliance,
                    m.directive.source.display(),
                    m.directive.line_start,
                    m.directive.line_end,
                    indented,
                ));
            }

            output
        }
        Err(e) => format!("audit error: {e}"),
    }
}

