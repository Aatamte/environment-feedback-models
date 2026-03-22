use crate::models::TraceAction;

const MAX_EMBED_CHARS: usize = 2000;

/// Text extracted from an agent action, ready for embedding.
#[derive(Debug, Clone)]
pub struct ExtractedText {
    /// The embeddable text content.
    pub text: String,
    /// Which tool produced this text (e.g., "Edit", "Write", "Bash").
    pub tool: String,
    /// The field within the tool input that was used (e.g., "new_string", "content", "command").
    pub field: String,
}

/// Extract embeddable text from a trace action.
///
/// Returns `None` for actions that don't contain meaningful code/text
/// (e.g., Read, Glob, Grep, non-ToolCall actions).
pub fn extract_text(action: &TraceAction) -> Option<ExtractedText> {
    match action {
        TraceAction::ToolCall { tool, input } => extract_from_tool_call(tool, input),
        _ => None,
    }
}

fn extract_from_tool_call(tool: &str, input: &serde_json::Value) -> Option<ExtractedText> {
    let (field, text) = match tool {
        "Edit" | "MultiEdit" => {
            // Edit uses new_string; MultiEdit might have edits array.
            if let Some(new_string) = input.get("new_string").and_then(|v| v.as_str()) {
                ("new_string", new_string.to_string())
            } else if let Some(edits) = input.get("edits").and_then(|v| v.as_array()) {
                // Concatenate all new_string values from edits array.
                let combined: String = edits
                    .iter()
                    .filter_map(|e| e.get("new_string").and_then(|v| v.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                if combined.is_empty() {
                    return None;
                }
                ("new_string", combined)
            } else {
                return None;
            }
        }
        "Write" | "NotebookEdit" => {
            let content = input.get("content").and_then(|v| v.as_str())?;
            ("content", content.to_string())
        }
        "Bash" => {
            let command = input.get("command").and_then(|v| v.as_str())?;
            ("command", command.to_string())
        }
        // Read, Glob, Grep, Agent, etc. don't produce code.
        _ => return None,
    };

    let text = truncate(&text);
    if text.trim().is_empty() {
        return None;
    }

    Some(ExtractedText {
        text,
        tool: tool.to_string(),
        field: field.to_string(),
    })
}

fn truncate(s: &str) -> String {
    if s.len() <= MAX_EMBED_CHARS {
        s.to_string()
    } else {
        s[..MAX_EMBED_CHARS].to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_edit_action() {
        let action = TraceAction::ToolCall {
            tool: "Edit".into(),
            input: serde_json::json!({
                "file_path": "src/main.rs",
                "old_string": "old code",
                "new_string": "fn read_config(path: &str) -> String {\n    std::fs::read_to_string(path).unwrap()\n}"
            }),
        };
        let extracted = extract_text(&action).unwrap();
        assert_eq!(extracted.tool, "Edit");
        assert_eq!(extracted.field, "new_string");
        assert!(extracted.text.contains("unwrap"));
    }

    #[test]
    fn extract_write_action() {
        let action = TraceAction::ToolCall {
            tool: "Write".into(),
            input: serde_json::json!({
                "file_path": "src/lib.rs",
                "content": "pub fn hello() { println!(\"hello\"); }"
            }),
        };
        let extracted = extract_text(&action).unwrap();
        assert_eq!(extracted.tool, "Write");
        assert_eq!(extracted.field, "content");
        assert!(extracted.text.contains("hello"));
    }

    #[test]
    fn extract_bash_action() {
        let action = TraceAction::ToolCall {
            tool: "Bash".into(),
            input: serde_json::json!({"command": "cargo test --release"}),
        };
        let extracted = extract_text(&action).unwrap();
        assert_eq!(extracted.tool, "Bash");
        assert_eq!(extracted.field, "command");
        assert!(extracted.text.contains("cargo test"));
    }

    #[test]
    fn extract_read_returns_none() {
        let action = TraceAction::ToolCall {
            tool: "Read".into(),
            input: serde_json::json!({"file_path": "src/main.rs"}),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_glob_returns_none() {
        let action = TraceAction::ToolCall {
            tool: "Glob".into(),
            input: serde_json::json!({"pattern": "**/*.rs"}),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_grep_returns_none() {
        let action = TraceAction::ToolCall {
            tool: "Grep".into(),
            input: serde_json::json!({"pattern": "unwrap"}),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_user_message_returns_none() {
        let action = TraceAction::UserMessage {
            content: "fix the bug".into(),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_assistant_message_returns_none() {
        let action = TraceAction::AssistantMessage {
            content: "I'll fix that".into(),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_tool_result_returns_none() {
        let action = TraceAction::ToolResult {
            tool: "Bash".into(),
            output: serde_json::json!("test passed"),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_truncates_long_content() {
        let long_content = "x".repeat(5000);
        let action = TraceAction::ToolCall {
            tool: "Write".into(),
            input: serde_json::json!({"file_path": "big.rs", "content": long_content}),
        };
        let extracted = extract_text(&action).unwrap();
        assert_eq!(extracted.text.len(), MAX_EMBED_CHARS);
    }

    #[test]
    fn extract_empty_new_string_returns_none() {
        let action = TraceAction::ToolCall {
            tool: "Edit".into(),
            input: serde_json::json!({
                "file_path": "src/main.rs",
                "old_string": "old",
                "new_string": "   "
            }),
        };
        assert!(extract_text(&action).is_none());
    }

    #[test]
    fn extract_edit_missing_new_string_returns_none() {
        let action = TraceAction::ToolCall {
            tool: "Edit".into(),
            input: serde_json::json!({"file_path": "src/main.rs", "old_string": "old"}),
        };
        assert!(extract_text(&action).is_none());
    }
}
