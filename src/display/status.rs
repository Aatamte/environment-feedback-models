use crate::status::Status;
use std::fmt::Write;

/// Format the status as a human-readable string.
pub fn format(status: &Status) -> String {
    let mut out = String::new();

    if !status.config_found {
        out.push_str("efms: not initialized (run `efms init`)\n");
        return out;
    }

    let config = status.config.as_ref().unwrap();

    out.push_str("efms status\n");
    out.push_str("  config: .efms/config.json\n");
    let _ = writeln!(out, "  port:   {}", config.port);

    let services = &config.environment.services;
    out.push_str("  services:\n");
    if let Some(fs) = &services.filesystem {
        let events_str = match &fs.events {
            None => "all".to_string(),
            Some(e) if e.iter().any(|x| x == "*") => "all".to_string(),
            Some(e) => e.join(", "),
        };
        let _ = writeln!(
            out,
            "    filesystem: watch={} events={}",
            fs.watch.display(),
            events_str
        );
    } else {
        out.push_str("    (none)\n");
    }

    if status.server_running {
        out.push_str("  server: running\n");
        if let Some(events) = &status.recent_events {
            let _ = writeln!(out, "  recent events: {}", events.len());
        }
    } else {
        out.push_str("  server: not running\n");
    }

    out
}
