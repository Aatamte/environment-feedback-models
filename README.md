# efms

Environment Feedback Models Server — observe your development environment, trace agent behavior, and build a feedback loop that makes AI agents better over time.

## What it does

Traditional agent workflows push all instructions upfront. efms inverts this: the environment becomes the source of feedback. It watches your project, traces agent actions, maps them back to instructions, and classifies code patterns via ML — creating a positive loop where agents learn what "good" looks like for your specific codebase.

## Quick Start

```sh
# Install
cargo install --path .

# Initialize in your project
efms init

# Download the embedding model (~90MB)
efms download-model

# Start the server
efms start

# Check status
efms status

# Label code examples to train the classifier
efms label "db.query().unwrap()" bad
efms label "db.query()?" good

# Classify a tool action (reads JSON from stdin)
echo '{"tool_name":"Edit","tool_input":{"new_string":"foo().unwrap()"}}' | efms classify

# Evaluate against instructions
echo '{"tool_name":"Edit","tool_input":{"new_string":"unsafe { ptr::read(p) }"}}' | efms eval

# Import agent traces
efms import --latest

# Stop the server
efms stop
```

## Architecture

```
Agent (Claude Code, Codex, etc.)
    |
    v
Adapters (translate agent-specific formats)
    |
    v
Trace DB (.efms/efms.db)
    |
    v
Classifier (MiniLM embedder + trainable linear head)
    |
    v
Instructions (.md files)  <-->  Eval (directive matching)
    |
    v
Feedback  ----> Agent (via PreToolUse hooks)
```

**Environment** — singleton that orchestrates services (filesystem watcher, git tracker)

**Services** — pluggable observers that emit typed events

**Trace DB** — SQLite database storing agent sessions, actions, reasoning, user feedback

**Adapters** — translate product-specific formats into generic traces (Claude Code, Codex)

**Classifier** — MiniLM embedding model + trainable linear head with online SGD learning. Persists trained heads to `.efms/classifiers/` (up to 5 named classifiers).

**Instructions** — parses instruction files (CLAUDE.md, style guides) into directives, embeds them, and maps agent actions back to the relevant instructions

## Configuration

`.efms/config.json`:

```json
{
  "port": 6637,
  "mcp": true,
  "instructions": ["CLAUDE.md", "docs/conventions.md"],
  "model_dir": ".efms/models/minilm-l6-v2",
  "environment": {
    "services": {
      "filesystem": {
        "watch": ".",
        "events": ["FileCreated", "FileModified", "FileDeleted"]
      },
      "git": {}
    }
  }
}
```

## CLI

| Command | Description |
|---|---|
| `efms init` | Create `.efms/` config directory |
| `efms start` | Start the server |
| `efms stop` | Stop the server |
| `efms status` | Show server and environment status |
| `efms download-model` | Download the MiniLM embedding model |
| `efms classify` | Classify a tool action from stdin (PreToolUse hook) |
| `efms label <code> <label>` | Label a code example for classifier training |
| `efms eval` | Evaluate a tool action against instructions from stdin |
| `efms ingest` | Ingest a trace from stdin (PostToolUse hook) |
| `efms import <path>` | Import a transcript file |
| `efms import --latest` | Import most recent transcript |
| `efms traces sessions` | List trace sessions |
| `efms traces show <id>` | Show traces for a session |
| `efms traces summary <id>` | Show trace counts by action type |

## MCP Tools

Available over HTTP at `/mcp` when the server is running:

| Tool | Description |
|------|-------------|
| `efms_status` | Check environment state, instructions, model, classifiers |
| `efms_classify` | Classify a tool action against instructions + classifier |
| `efms_label` | Label a code example for online training |
| `efms_eval` | Evaluate a tool action against instruction directives |

## API

| Endpoint | Method | Description |
|---|---|---|
| `/health` | GET | Liveness check |
| `/events` | WebSocket | Live event stream |
| `/events/history` | GET | Recent events |
| `/mcp` | POST | MCP server (if enabled) |

Default port: `6637`

## Development

```sh
cargo build                    # Build
cargo test                     # Run all tests
cargo clippy -- -D warnings    # Lint
cargo fmt                      # Format
cargo install --path .         # Install binary
```

## License

[MIT](LICENSE)
