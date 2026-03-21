use crate::models::{Session, Trace};
use std::fmt::Write;

/// Format a list of sessions for display.
pub fn format_sessions(sessions: &[Session]) -> String {
    let mut out = String::new();
    out.push_str("efms sessions\n");

    if sessions.is_empty() {
        out.push_str("  (none)\n");
        return out;
    }

    for s in sessions {
        let status = if s.ended_at.is_some() {
            "ended"
        } else {
            "active"
        };
        let time = s.started_at.format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(out, "  {} {} [{}] {}", s.id, s.adapter, status, time);
    }

    out
}

/// Format traces for display.
pub fn format_traces(traces: &[Trace], session_id: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "efms traces (session {})",
        &session_id[..8.min(session_id.len())]
    );

    if traces.is_empty() {
        out.push_str("  (none)\n");
        return out;
    }

    for t in traces {
        let time = t.timestamp.format("%H:%M:%S");
        let outcome_str = match &t.outcome {
            Some(o) => format!(" [{}]", o.as_str()),
            None => String::new(),
        };
        let _ = writeln!(out, "  {time} {}{outcome_str}", t.action);
    }

    let _ = writeln!(out, "\n  {} traces", traces.len());
    out
}

/// Format trace counts by action type.
pub fn format_summary(counts: &[(String, u64)], session_id: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "efms trace summary (session {})",
        &session_id[..8.min(session_id.len())]
    );

    if counts.is_empty() {
        out.push_str("  (none)\n");
        return out;
    }

    let total: u64 = counts.iter().map(|(_, c)| c).sum();
    for (action, count) in counts {
        let _ = writeln!(out, "  {action}: {count}");
    }
    let _ = writeln!(out, "\n  total: {total}");

    out
}
