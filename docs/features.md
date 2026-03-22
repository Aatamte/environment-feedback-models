# Features

## The Feedback Loop

EFMS closes the gap between **what you tell an agent to do** and **what it actually does**. The system traces agent actions, maps them back to instructions, and learns from corrections to improve over time.

```
Instructions (.md files listed in config)
  → Parsed into directives (split on headings)
  → Embedded via MiniLM
  → Agent acts (tool calls, code writes, edits)
  → EFMS extracts code from actions
  → Actions mapped to relevant directives via embedding similarity
  → Classifier catches bad patterns in real-time via PreToolUse hooks
  → Classifier learns good/bad patterns online from labeled examples
```

## Instruction → Action Mapping

### Instruction Ingestion

List instruction files in `.efms/config.json`:

```json
{
  "instructions": ["CLAUDE.md", "docs/conventions.md"]
}
```

Each file is parsed into directives by splitting on markdown headings. Each directive tracks its source file, heading, text content, and line range.

### Action Text Extraction

When an agent acts, EFMS extracts the embeddable content:

| Tool | Extracted Field | What it captures |
|------|----------------|------------------|
| `Edit` | `new_string` | The code the agent wrote |
| `Write` | `content` | Full file content |
| `Bash` | `command` | Shell command |
| `Read`, `Glob`, `Grep` | — | Skipped (no code produced) |

### Evaluation

Each extracted action is embedded and compared against all instruction directives via cosine similarity. The eval result shows which directives are most relevant, with the actual instruction text.

```sh
echo '{"tool_name":"Edit","tool_input":{"new_string":"unsafe { ptr::read(p) }"}}' | efms eval

# evaluating Edit action (field: new_string)
#
# 1. ## Code Style (similarity: 0.36, relevant)
#    source: CLAUDE.md:9-14
#      - No unsafe code without justification
```

## Classifier

ML-based code pattern classification:

- **Embedder**: Frozen MiniLM-L6-v2 (384-dim), loaded via `candle`. Downloaded with `efms download-model`.
- **Linear head**: Trainable via SGD with cross-entropy loss. Supports online learning — each labeled example triggers a gradient step.
- **Dynamic classes**: New labels can be added at any time; the weight matrix expands automatically.
- **Persistence**: Trained heads saved to `.efms/classifiers/` as JSON. Up to 5 named classifiers. Loaded automatically on next use.

### Training

```sh
efms label "db.query().unwrap()" bad
efms label "db.query()?" good
```

Or via MCP tool:

```
efms_label(code: "db.query().unwrap()", label: "bad")
```

### Classification

Via CLI (reads tool action JSON from stdin):

```sh
echo '{"tool_name":"Edit","tool_input":{"new_string":"conn.execute().unwrap()"}}' | efms classify
```

Via MCP tool:

```
efms_classify(tool_name: "Edit", tool_input: {"new_string": "conn.execute().unwrap()"})
```

### PreToolUse Hook Integration

The classifier runs as a PreToolUse hook to catch mistakes before the agent executes:

```json
{
  "hooks": {
    "PreToolUse": [{
      "matcher": "Edit|Write|Bash",
      "hooks": [{
        "type": "command",
        "command": "efms classify",
        "timeout": 30
      }]
    }]
  }
}
```

- Exit 0 → tool executes normally
- Exit 2 → tool blocked, feedback shown to agent

## Environment Services

### Filesystem Watcher

Watches directories for changes, emitting `FileCreated`, `FileModified`, and `FileDeleted` events. Respects `.gitignore` patterns.

### Git Tracker

Watches `.git/` for state changes using `notify` + `git2`. Emits `GitFileChanged` (working tree status changes) and `GitNewCommit` events. Auto-enabled by `efms init` when `.git/` exists.

## Trace System

### Action Types

Every agent action is recorded as a typed trace:

| Type | Description |
|------|-------------|
| `ToolCall` | Agent invoked a tool (with tool name and input) |
| `ToolResult` | Tool returned a result |
| `UserMessage` | User sent a message |
| `AssistantMessage` | Agent responded |
| `Thinking` | Agent's internal reasoning |
| `Error` | An error occurred |
| `UserFeedback` | User corrected the agent |
| `FileChange` | A file was created or modified |

### Outcomes

Each trace can have an outcome: `Success`, `Failure`, `Reverted`, or `Interrupted`.

### Adapters

| Adapter | Ingestion | Transcript Import |
|---------|-----------|-------------------|
| Claude Code | Hook JSON via `efms ingest` | JSONL via `efms import` |
| Codex | Hook JSON via `efms ingest` | JSONL via `efms import` |

## MCP Integration

Tools exposed to agents via the Model Context Protocol, available over HTTP at `/mcp`:

| Tool | Description |
|------|-------------|
| `efms_status` | Check environment state, instructions, model, classifiers |
| `efms_classify` | Classify a tool action against instructions + classifier |
| `efms_label` | Label a code example for online training |
| `efms_eval` | Evaluate a tool action against instruction directives |
