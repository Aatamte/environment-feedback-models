use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A recorded agent session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub adapter: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<serde_json::Value>,
}

/// A single trace entry within a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trace {
    pub id: i64,
    pub session_id: String,
    pub timestamp: DateTime<Utc>,
    pub action: TraceAction,
    pub outcome: Option<TraceOutcome>,
}

/// What the agent did.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum TraceAction {
    /// Agent called a tool (Edit, Bash, Read, Write, Glob, Grep, etc.)
    ToolCall {
        tool: String,
        #[serde(default)]
        input: serde_json::Value,
    },

    /// Result returned from a tool call.
    ToolResult {
        tool: String,
        #[serde(default)]
        output: serde_json::Value,
    },

    /// User sent a message.
    UserMessage { content: String },

    /// Agent sent a text response.
    AssistantMessage { content: String },

    /// Agent's internal reasoning.
    Thinking { content: String },

    /// An error occurred.
    Error { message: String },

    /// Agent was interrupted or corrected by the user.
    UserFeedback {
        content: String,
        /// What the feedback was about (e.g., the preceding action).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
    },

    /// File was created or modified.
    FileChange {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change_type: Option<String>,
    },
}

impl TraceAction {
    /// Return the type tag as a string (for DB storage and querying).
    pub fn type_name(&self) -> &'static str {
        match self {
            TraceAction::ToolCall { .. } => "tool_call",
            TraceAction::ToolResult { .. } => "tool_result",
            TraceAction::UserMessage { .. } => "user_message",
            TraceAction::AssistantMessage { .. } => "assistant_message",
            TraceAction::Thinking { .. } => "thinking",
            TraceAction::Error { .. } => "error",
            TraceAction::UserFeedback { .. } => "user_feedback",
            TraceAction::FileChange { .. } => "file_change",
        }
    }

    /// Serialize the action's payload (everything except the type tag) to JSON.
    pub fn detail_json(&self) -> serde_json::Value {
        // Serialize the whole thing — serde will include the tag, but that's fine
        // since it makes the JSON self-describing in the DB.
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    /// Deserialize from a type name + detail JSON (from DB storage).
    pub fn from_db(action_type: &str, detail: &serde_json::Value) -> Option<Self> {
        // The detail JSON already has the "type" tag from detail_json(),
        // so we can deserialize directly.
        serde_json::from_value(detail.clone()).ok().or_else(|| {
            // Fallback: reconstruct from type name + raw detail.
            match action_type {
                "tool_call" => Some(TraceAction::ToolCall {
                    tool: detail
                        .get("tool")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    input: detail.get("input").cloned().unwrap_or_default(),
                }),
                "user_message" => Some(TraceAction::UserMessage {
                    content: detail
                        .get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                }),
                "assistant_message" => Some(TraceAction::AssistantMessage {
                    content: detail
                        .get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                }),
                "thinking" => Some(TraceAction::Thinking {
                    content: detail
                        .get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                }),
                "error" => Some(TraceAction::Error {
                    message: detail
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                }),
                _ => None,
            }
        })
    }
}

impl std::fmt::Display for TraceAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TraceAction::ToolCall { tool, .. } => write!(f, "tool_call:{tool}"),
            TraceAction::ToolResult { tool, .. } => write!(f, "tool_result:{tool}"),
            TraceAction::UserMessage { content } => {
                let preview = if content.len() > 50 {
                    format!("{}...", &content[..50])
                } else {
                    content.clone()
                };
                write!(f, "user: {preview}")
            }
            TraceAction::AssistantMessage { content } => {
                let preview = if content.len() > 50 {
                    format!("{}...", &content[..50])
                } else {
                    content.clone()
                };
                write!(f, "assistant: {preview}")
            }
            TraceAction::Thinking { .. } => write!(f, "thinking"),
            TraceAction::Error { message } => write!(f, "error: {message}"),
            TraceAction::UserFeedback { content, .. } => {
                let preview = if content.len() > 50 {
                    format!("{}...", &content[..50])
                } else {
                    content.clone()
                };
                write!(f, "feedback: {preview}")
            }
            TraceAction::FileChange { path, .. } => write!(f, "file_change: {path}"),
        }
    }
}

/// The outcome of an action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TraceOutcome {
    Success,
    Failure,
    Reverted,
    Interrupted,
}

impl TraceOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            TraceOutcome::Success => "success",
            TraceOutcome::Failure => "failure",
            TraceOutcome::Reverted => "reverted",
            TraceOutcome::Interrupted => "interrupted",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "success" => Some(TraceOutcome::Success),
            "failure" => Some(TraceOutcome::Failure),
            "reverted" => Some(TraceOutcome::Reverted),
            "interrupted" => Some(TraceOutcome::Interrupted),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_action_type_names() {
        assert_eq!(
            TraceAction::ToolCall {
                tool: "Edit".into(),
                input: serde_json::Value::Null,
            }
            .type_name(),
            "tool_call"
        );
        assert_eq!(
            TraceAction::UserMessage {
                content: "hi".into()
            }
            .type_name(),
            "user_message"
        );
        assert_eq!(
            TraceAction::Thinking {
                content: "hmm".into()
            }
            .type_name(),
            "thinking"
        );
    }

    #[test]
    fn trace_action_serde_roundtrip() {
        let action = TraceAction::ToolCall {
            tool: "Bash".into(),
            input: serde_json::json!({"command": "ls"}),
        };
        let json = serde_json::to_string(&action).unwrap();
        let deserialized: TraceAction = serde_json::from_str(&json).unwrap();
        assert_eq!(action, deserialized);
    }

    #[test]
    fn trace_action_detail_json_and_back() {
        let action = TraceAction::ToolCall {
            tool: "Read".into(),
            input: serde_json::json!({"file_path": "/src/main.rs"}),
        };
        let detail = action.detail_json();
        let recovered = TraceAction::from_db("tool_call", &detail).unwrap();
        assert_eq!(action, recovered);
    }

    #[test]
    fn trace_action_from_db_fallback() {
        // Raw JSON without the serde type tag — tests the fallback path.
        let detail = serde_json::json!({"tool": "Grep", "input": {"pattern": "TODO"}});
        let action = TraceAction::from_db("tool_call", &detail).unwrap();
        assert_eq!(
            action,
            TraceAction::ToolCall {
                tool: "Grep".into(),
                input: serde_json::json!({"pattern": "TODO"})
            }
        );
    }

    #[test]
    fn trace_action_display() {
        let action = TraceAction::ToolCall {
            tool: "Edit".into(),
            input: serde_json::Value::Null,
        };
        assert_eq!(action.to_string(), "tool_call:Edit");

        let action = TraceAction::UserMessage {
            content: "fix the bug".into(),
        };
        assert_eq!(action.to_string(), "user: fix the bug");
    }

    #[test]
    fn trace_outcome_roundtrip() {
        assert_eq!(TraceOutcome::parse("success"), Some(TraceOutcome::Success));
        assert_eq!(TraceOutcome::parse("failure"), Some(TraceOutcome::Failure));
        assert_eq!(
            TraceOutcome::parse("reverted"),
            Some(TraceOutcome::Reverted)
        );
        assert_eq!(
            TraceOutcome::parse("interrupted"),
            Some(TraceOutcome::Interrupted)
        );
        assert_eq!(TraceOutcome::parse("unknown"), None);
        assert_eq!(TraceOutcome::Success.as_str(), "success");
    }

    #[test]
    fn user_feedback_with_context() {
        let action = TraceAction::UserFeedback {
            content: "no, don't use unwrap".into(),
            context: Some("tool_call:Edit".into()),
        };
        let json = serde_json::to_string(&action).unwrap();
        let deserialized: TraceAction = serde_json::from_str(&json).unwrap();
        assert_eq!(action, deserialized);
    }
}
