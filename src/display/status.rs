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

    // Services.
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
    }
    if services.git.is_some() {
        out.push_str("    git: enabled\n");
    }
    if services.filesystem.is_none() && services.git.is_none() {
        out.push_str("    (none)\n");
    }

    // Server.
    if status.server_running {
        out.push_str("  server: running\n");
        if let Some(events) = &status.recent_events {
            let _ = writeln!(out, "  recent events: {}", events.len());
        }
    } else {
        out.push_str("  server: not running\n");
    }

    // Instructions.
    if !status.instruction_files.is_empty() {
        out.push_str("  instructions:\n");
        for info in &status.instruction_files {
            let _ = writeln!(
                out,
                "    {} ({} directives, {})",
                info.path,
                info.directive_count,
                format_bytes(info.size_bytes)
            );
        }
    }

    // Model.
    if status.model_downloaded {
        if let Some(ref dir) = status.model_dir {
            let _ = writeln!(
                out,
                "  model: downloaded ({dir}, {})",
                format_bytes(status.model_size_bytes)
            );
        }
    } else {
        out.push_str("  model: not downloaded (run `efms download-model`)\n");
    }

    // Classifiers.
    if !status.classifiers.is_empty() {
        out.push_str("  classifiers:\n");
        for clf in &status.classifiers {
            let _ = writeln!(
                out,
                "    {}: {} labels {:?} ({})",
                clf.name,
                clf.num_classes,
                clf.labels,
                format_bytes(clf.size_bytes)
            );
        }
    }

    // Storage.
    let _ = writeln!(
        out,
        "  storage:\n    db: {}\n    total .efms/: {}",
        format_bytes(status.db_size_bytes),
        format_bytes(status.efms_dir_size_bytes)
    );

    // MCP tools.
    if config.mcp {
        out.push_str("  mcp tools: efms_status, efms_classify, efms_label, efms_eval\n");
    }

    out
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}
