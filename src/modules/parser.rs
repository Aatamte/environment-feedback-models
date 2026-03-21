use regex::Regex;

/// Parse cargo test output into a structured summary.
pub fn parse_cargo_test(output: &str, passed: bool) -> String {
    // Match lines like: "test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
    let re = Regex::new(r"test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored")
        .unwrap();

    let mut total_passed = 0u64;
    let mut total_failed = 0u64;
    let mut total_ignored = 0u64;

    for caps in re.captures_iter(output) {
        total_passed += caps[1].parse::<u64>().unwrap_or(0);
        total_failed += caps[2].parse::<u64>().unwrap_or(0);
        total_ignored += caps[3].parse::<u64>().unwrap_or(0);
    }

    if total_passed == 0 && total_failed == 0 {
        return if passed {
            "passed (no test output parsed)".to_string()
        } else {
            "failed (no test output parsed)".to_string()
        };
    }

    let mut parts = vec![
        format!("{total_passed} passed"),
        format!("{total_failed} failed"),
    ];
    if total_ignored > 0 {
        parts.push(format!("{total_ignored} ignored"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_single_suite() {
        let output = "test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
        let summary = parse_cargo_test(output, true);
        assert_eq!(summary, "36 passed, 0 failed");
    }

    #[test]
    fn parse_multiple_suites() {
        let output = "\
test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
";
        let summary = parse_cargo_test(output, true);
        assert_eq!(summary, "41 passed, 0 failed");
    }

    #[test]
    fn parse_with_failures() {
        let output =
            "test result: FAILED. 35 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n";
        let summary = parse_cargo_test(output, false);
        assert_eq!(summary, "35 passed, 1 failed");
    }

    #[test]
    fn parse_with_ignored() {
        let output =
            "test result: ok. 10 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out\n";
        let summary = parse_cargo_test(output, true);
        assert_eq!(summary, "10 passed, 0 failed, 3 ignored");
    }

    #[test]
    fn parse_no_output() {
        let summary = parse_cargo_test("some random output", true);
        assert_eq!(summary, "passed (no test output parsed)");
    }

    #[test]
    fn parse_no_output_failed() {
        let summary = parse_cargo_test("compile error", false);
        assert_eq!(summary, "failed (no test output parsed)");
    }
}
