use crate::modules::ModuleResult;
use std::fmt::Write;

/// Format module results for display.
pub fn format(results: &[ModuleResult]) -> String {
    let mut out = String::new();
    out.push_str("efms test\n");

    for result in results {
        let status = if result.passed { "passed" } else { "FAILED" };
        let secs = result.duration_ms as f64 / 1000.0;
        let _ = writeln!(
            out,
            "  {}: {} ({}) [{:.1}s]",
            result.name, status, result.summary, secs
        );

        if !result.passed && !result.output.is_empty() {
            // Show last relevant lines of output on failure.
            let failure_lines: Vec<&str> = result
                .output
                .lines()
                .filter(|l| {
                    l.contains("FAILED")
                        || l.contains("panicked")
                        || l.contains("assertion")
                        || l.contains("error")
                        || l.starts_with("  ")
                })
                .collect();

            if !failure_lines.is_empty() {
                for line in failure_lines.iter().take(20) {
                    let _ = writeln!(out, "    {line}");
                }
            }
        }
    }

    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = total - passed;

    if total > 1 {
        let _ = writeln!(out, "\n  {total} modules: {passed} passed, {failed} failed");
    }

    out
}

/// Format a single module result.
pub fn format_one(result: &ModuleResult) -> String {
    format(std::slice::from_ref(result))
}
