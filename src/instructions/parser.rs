use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A discrete directive extracted from an instruction file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Directive {
    /// Which file this came from.
    pub source: PathBuf,
    /// Section heading (e.g., "## Error Handling"), if any.
    pub heading: Option<String>,
    /// Raw text content of the section (excluding the heading line itself).
    pub text: String,
    /// Starting line number in the source file (1-based).
    pub line_start: usize,
    /// Ending line number in the source file (1-based, inclusive).
    pub line_end: usize,
}

/// Parse a markdown file into directives, splitting on headings.
///
/// Each heading (`#`, `##`, `###`, etc.) starts a new directive.
/// Content before the first heading becomes a directive with `heading: None`.
/// Empty sections (heading with no body text) are skipped.
pub fn parse_directives(path: &Path, content: &str) -> Vec<Directive> {
    let lines: Vec<&str> = content.lines().collect();
    let mut directives = Vec::new();

    let mut current_heading: Option<String> = None;
    let mut current_text = String::new();
    let mut current_start: usize = 1;

    for (i, line) in lines.iter().enumerate() {
        let line_num = i + 1;

        if is_heading(line) {
            // Flush the previous section.
            flush_directive(
                &mut directives,
                path,
                &current_heading,
                &current_text,
                current_start,
                line_num.saturating_sub(1).max(current_start),
            );

            current_heading = Some(line.to_string());
            current_text = String::new();
            current_start = line_num;
        } else {
            if !current_text.is_empty() || !line.trim().is_empty() {
                if !current_text.is_empty() {
                    current_text.push('\n');
                }
                current_text.push_str(line);
            }
        }
    }

    // Flush the last section.
    let last_line = lines.len().max(1);
    flush_directive(
        &mut directives,
        path,
        &current_heading,
        &current_text,
        current_start,
        last_line,
    );

    directives
}

/// Check if a line is a markdown heading.
fn is_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ')
}

/// Add a directive if the text is non-empty.
fn flush_directive(
    directives: &mut Vec<Directive>,
    path: &Path,
    heading: &Option<String>,
    text: &str,
    line_start: usize,
    line_end: usize,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    directives.push(Directive {
        source: path.to_path_buf(),
        heading: heading.clone(),
        text: trimmed.to_string(),
        line_start,
        line_end,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn splits_on_headings() {
        let content = "## Heading One\nsome text\n## Heading Two\nother text";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 2);
        assert_eq!(directives[0].heading.as_deref(), Some("## Heading One"));
        assert_eq!(directives[0].text, "some text");
        assert_eq!(directives[1].heading.as_deref(), Some("## Heading Two"));
        assert_eq!(directives[1].text, "other text");
    }

    #[test]
    fn content_before_first_heading() {
        let content = "preamble text\n\n## First Section\nbody";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 2);
        assert!(directives[0].heading.is_none());
        assert_eq!(directives[0].text, "preamble text");
        assert_eq!(directives[1].heading.as_deref(), Some("## First Section"));
    }

    #[test]
    fn empty_sections_skipped() {
        let content = "## Empty\n\n## Has Content\nsome text";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 1);
        assert_eq!(directives[0].heading.as_deref(), Some("## Has Content"));
    }

    #[test]
    fn different_heading_levels() {
        let content = "# H1\ntext1\n## H2\ntext2\n### H3\ntext3";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 3);
        assert_eq!(directives[0].heading.as_deref(), Some("# H1"));
        assert_eq!(directives[1].heading.as_deref(), Some("## H2"));
        assert_eq!(directives[2].heading.as_deref(), Some("### H3"));
    }

    #[test]
    fn no_headings_single_directive() {
        let content = "just some plain text\nspanning multiple lines";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 1);
        assert!(directives[0].heading.is_none());
        assert!(directives[0].text.contains("just some plain text"));
    }

    #[test]
    fn empty_file() {
        let directives = parse_directives(Path::new("test.md"), "");
        assert!(directives.is_empty());
    }

    #[test]
    fn whitespace_only_file() {
        let directives = parse_directives(Path::new("test.md"), "  \n\n  \n");
        assert!(directives.is_empty());
    }

    #[test]
    fn line_numbers_tracked() {
        let content = "preamble\n## Section\nline one\nline two";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives[0].line_start, 1);
        assert_eq!(directives[0].line_end, 1);
        assert_eq!(directives[1].line_start, 2);
        assert_eq!(directives[1].line_end, 4);
    }

    #[test]
    fn source_path_preserved() {
        let content = "## Test\ntext";
        let directives = parse_directives(Path::new("CLAUDE.md"), content);
        assert_eq!(directives[0].source, Path::new("CLAUDE.md"));
    }

    #[test]
    fn hash_in_code_not_treated_as_heading() {
        // A `#` not followed by a space is not a heading.
        let content = "## Real Heading\n#not_a_heading\nsome text";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 1);
        assert!(directives[0].text.contains("#not_a_heading"));
    }

    #[test]
    fn multiline_section_body() {
        let content = "## Rules\n- use ? not unwrap\n- no unsafe\n- handle errors";
        let directives = parse_directives(Path::new("test.md"), content);
        assert_eq!(directives.len(), 1);
        assert!(directives[0].text.contains("- use ? not unwrap"));
        assert!(directives[0].text.contains("- no unsafe"));
        assert!(directives[0].text.contains("- handle errors"));
    }
}
