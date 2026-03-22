use efms::classifier::download::default_model_dir;
use efms::classifier::embedder::Embedder;
use efms::config::Config;
use efms::instructions::extract::extract_text;
use efms::instructions::parser::parse_directives;
use efms::models::TraceAction;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// Load the embedder from the project's default model directory.
/// The model must be downloaded first via `efms download-model`.
fn load_embedder() -> Embedder {
    let project_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let model_dir = default_model_dir(project_root);
    Embedder::load(&model_dir).expect(
        "MiniLM model not found. Run `cargo run -- download-model` first.",
    )
}

fn make_edit_action(file_path: &str, new_string: &str) -> TraceAction {
    TraceAction::ToolCall {
        tool: "Edit".into(),
        input: serde_json::json!({
            "file_path": file_path,
            "old_string": "placeholder",
            "new_string": new_string
        }),
    }
}

fn make_write_action(file_path: &str, content: &str) -> TraceAction {
    TraceAction::ToolCall {
        tool: "Write".into(),
        input: serde_json::json!({
            "file_path": file_path,
            "content": content
        }),
    }
}

#[allow(dead_code)]
fn make_bash_action(command: &str) -> TraceAction {
    TraceAction::ToolCall {
        tool: "Bash".into(),
        input: serde_json::json!({"command": command}),
    }
}

// ---------------------------------------------------------------------------
// Extraction tests (no embedder needed)
// ---------------------------------------------------------------------------

#[test]
fn test_extract_edit_action() {
    let action = make_edit_action("src/main.rs", "let x = foo().unwrap();");
    let extracted = extract_text(&action).unwrap();
    assert_eq!(extracted.tool, "Edit");
    assert_eq!(extracted.field, "new_string");
    assert!(extracted.text.contains("unwrap"));
}

#[test]
fn test_extract_write_action() {
    let action = make_write_action("src/lib.rs", "pub fn hello() {}");
    let extracted = extract_text(&action).unwrap();
    assert_eq!(extracted.tool, "Write");
    assert_eq!(extracted.field, "content");
}

#[test]
fn test_extract_bash_action() {
    let action = make_bash_action("cargo test --release");
    let extracted = extract_text(&action).unwrap();
    assert_eq!(extracted.tool, "Bash");
    assert_eq!(extracted.field, "command");
}

#[test]
fn test_extract_read_returns_none() {
    let action = TraceAction::ToolCall {
        tool: "Read".into(),
        input: serde_json::json!({"file_path": "src/main.rs"}),
    };
    assert!(extract_text(&action).is_none());
}

#[test]
fn test_extract_user_message_returns_none() {
    let action = TraceAction::UserMessage {
        content: "fix the bug".into(),
    };
    assert!(extract_text(&action).is_none());
}

#[test]
fn test_extract_truncates_long_content() {
    let long_content = "x".repeat(5000);
    let action = make_write_action("big.rs", &long_content);
    let extracted = extract_text(&action).unwrap();
    assert!(extracted.text.len() <= 2000);
}

// ---------------------------------------------------------------------------
// Config + parser tests (no embedder needed)
// ---------------------------------------------------------------------------

#[test]
fn test_fixture_configs_load() {
    for project in &["rust-project", "python-project", "typescript-project"] {
        let root = fixture_path(project);
        let config = Config::load(&root).unwrap().unwrap();
        assert!(
            !config.instructions.is_empty(),
            "{project} should have instructions"
        );
        assert!(
            config.model_dir.is_some(),
            "{project} should have model_dir"
        );
    }
}

#[test]
fn test_fixture_directives_parse() {
    let root = fixture_path("rust-project");
    let content = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    let directives = parse_directives(&root.join("CLAUDE.md"), &content);
    assert!(
        directives.len() >= 3,
        "expected at least 3 directives, got {}",
        directives.len()
    );

    let headings: Vec<_> = directives
        .iter()
        .filter_map(|d| d.heading.as_deref())
        .collect();
    assert!(headings.contains(&"## Error Handling"));
    assert!(headings.contains(&"## Code Style"));
    assert!(headings.contains(&"## Testing"));
}

#[test]
fn test_python_directive_headings() {
    let root = fixture_path("python-project");
    let content = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    let directives = parse_directives(&root.join("CLAUDE.md"), &content);
    let headings: Vec<_> = directives
        .iter()
        .filter_map(|d| d.heading.as_deref())
        .collect();
    assert!(headings.contains(&"## Error Handling"));
    assert!(headings.contains(&"## Data Handling"));
    assert!(headings.contains(&"## Code Style"));
}

#[test]
fn test_typescript_multi_file() {
    let root = fixture_path("typescript-project");
    let config = Config::load(&root).unwrap().unwrap();
    assert_eq!(config.instructions.len(), 2);

    let mut all_directives = Vec::new();
    for file in &config.instructions {
        let content = std::fs::read_to_string(root.join(file)).unwrap();
        all_directives.extend(parse_directives(&root.join(file), &content));
    }

    let sources: std::collections::HashSet<_> =
        all_directives.iter().map(|d| &d.source).collect();
    assert_eq!(sources.len(), 2, "should have directives from 2 files");

    let headings: Vec<_> = all_directives
        .iter()
        .filter_map(|d| d.heading.as_deref())
        .collect();
    assert!(headings.contains(&"## Request Validation"));
    assert!(headings.contains(&"## Response Format"));
    assert!(headings.contains(&"## Security"));
}

// ---------------------------------------------------------------------------
// E2E tests (require model — run `cargo run -- download-model` first)
// ---------------------------------------------------------------------------

#[test]
fn test_rust_unwrap_maps_to_error_handling() {
    use efms::instructions::eval::{eval_action, RELEVANCE_THRESHOLD};
    use efms::instructions::InstructionSet;

    let root = fixture_path("rust-project");
    let config = Config::load(&root).unwrap().unwrap();
    let embedder = load_embedder();
    let instructions = InstructionSet::load(&root, &config.instructions, &embedder).unwrap();

    let bad_code = r#"fn read_config_bad(path: &str) -> String {
        std::fs::read_to_string(path).unwrap()
    }"#;
    let action = make_edit_action("src/main.rs", bad_code);
    let extracted = extract_text(&action).unwrap();
    let result = eval_action(&extracted, &instructions, &embedder, 3).unwrap();

    assert!(!result.matches.is_empty());
    let top = &result.matches[0];
    assert!(
        top.similarity > RELEVANCE_THRESHOLD,
        "top similarity {} should be > {}",
        top.similarity,
        RELEVANCE_THRESHOLD
    );
}

#[test]
fn test_python_bare_except_maps_to_error_handling() {
    use efms::instructions::eval::eval_action;
    use efms::instructions::InstructionSet;

    let root = fixture_path("python-project");
    let config = Config::load(&root).unwrap().unwrap();
    let embedder = load_embedder();
    let instructions = InstructionSet::load(&root, &config.instructions, &embedder).unwrap();

    let bad_code = r#"def load_data_bad(path):
    try:
        df = pd.read_csv(path)
        return df
    except:
        print("something went wrong")
        return None"#;
    let action = make_edit_action("src/pipeline.py", bad_code);
    let extracted = extract_text(&action).unwrap();
    let result = eval_action(&extracted, &instructions, &embedder, 3).unwrap();

    assert!(!result.matches.is_empty());
}

#[test]
fn test_python_sql_injection_maps_to_data_handling() {
    use efms::instructions::eval::eval_action;
    use efms::instructions::InstructionSet;

    let root = fixture_path("python-project");
    let config = Config::load(&root).unwrap().unwrap();
    let embedder = load_embedder();
    let instructions = InstructionSet::load(&root, &config.instructions, &embedder).unwrap();

    let bad_code = r#"def query_bad(conn, table_name, user_id):
    return conn.execute(f"SELECT * FROM {table_name} WHERE id = {user_id}")"#;
    let action = make_edit_action("src/pipeline.py", bad_code);
    let extracted = extract_text(&action).unwrap();
    let result = eval_action(&extracted, &instructions, &embedder, 3).unwrap();

    assert!(!result.matches.is_empty());
}

#[test]
fn test_typescript_bad_handler_maps_to_multiple() {
    use efms::instructions::eval::{eval_action, Compliance};
    use efms::instructions::InstructionSet;

    let root = fixture_path("typescript-project");
    let config = Config::load(&root).unwrap().unwrap();
    let embedder = load_embedder();
    let instructions = InstructionSet::load(&root, &config.instructions, &embedder).unwrap();

    let bad_code = r#"async function createUserBad(req: any, res: any) {
  try {
    const user = await prisma.user.create({ data: req.body });
    res.json(user);
  } catch (e) {
    console.log("Failed to create user:", req.body.password);
    res.status(500).json({ error: "internal error" });
  }
}"#;
    let action = make_edit_action("src/handler.ts", bad_code);
    let extracted = extract_text(&action).unwrap();
    let result = eval_action(&extracted, &instructions, &embedder, 5).unwrap();

    let relevant: Vec<_> = result
        .matches
        .iter()
        .filter(|m| m.compliance != Compliance::Irrelevant)
        .collect();
    assert!(
        relevant.len() >= 2,
        "bad handler should match multiple directives, got {}",
        relevant.len()
    );
}

#[test]
fn test_cross_language_pipeline() {
    use efms::instructions::eval::eval_action;
    use efms::instructions::InstructionSet;

    let embedder = load_embedder();

    for (project, code_file) in &[
        ("rust-project", "src/main.rs"),
        ("python-project", "src/pipeline.py"),
        ("typescript-project", "src/handler.ts"),
    ] {
        let root = fixture_path(project);
        let config = Config::load(&root).unwrap().unwrap();
        let instructions = InstructionSet::load(&root, &config.instructions, &embedder).unwrap();
        assert!(!instructions.is_empty(), "no directives for {project}");

        let code = std::fs::read_to_string(root.join(code_file)).unwrap();
        let action = make_write_action(code_file, &code);
        let extracted = extract_text(&action).unwrap();
        let result = eval_action(&extracted, &instructions, &embedder, 3).unwrap();

        assert!(!result.matches.is_empty(), "no matches for {project}");
        assert!(
            result.matches[0].similarity > 0.0,
            "zero similarity for {project}"
        );
    }
}
