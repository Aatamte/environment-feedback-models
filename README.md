# efms

Environment Feedback Models Server — observe your development environment, trace agent behavior, and build a feedback loop that makes AI agents better over time.

## What it does

Traditional agent workflows push all instructions upfront. efms inverts this: the environment becomes the source of feedback. It watches your project, runs test modules, traces agent actions, and feeds structured results back — creating a positive loop where agents learn what "good" looks like for your specific codebase.

## Quick Start

```sh
# Install
cargo install --path .

# Initialize in your project
efms init

# Start the server
efms start

# Run test modules
efms test

# Check status
efms status

# Import agent traces
efms import --latest

# Stop the server
efms stop
```

## Architecture

```
Agent (Claude Code, Cursor, etc.)
    |
    v
Adapters (translate agent-specific formats)
    |
    v
Trace DB (.efms/efms.db)  <--  Modules (.efms/modules/)
    |                              |
    v                              v
Analysis  ------>  Feedback  ----> Agent
```

**Environment** — singleton that orchestrates services (filesystem watcher, etc.)

**Services** — pluggable observers. Each watches one aspect of the environment and emits typed events.

**Modules** — test/validation checks defined as JSON in `.efms/modules/`. Agents write these to encode what "good" looks like.

**Trace DB** — SQLite database storing agent sessions, actions, reasoning, user feedback. The raw material for learning patterns.

**Adapters** — translate product-specific formats into generic traces. Claude Code adapter included.

## Configuration

`.efms/config.json`:

```json
{
  "port": 6637,
  "environment": {
    "services": {
      "filesystem": {
        "watch": ".",
        "events": ["FileCreated", "FileModified", "FileDeleted"]
      }
    }
  }
}
```

Services are enabled by presence. Event filtering with specific types or `["*"]` for all.
Filesystem service respects `.gitignore` by default.

## CLI

| Command | Description |
|---|---|
| `efms init` | Create `.efms/` config directory |
| `efms start` | Start the server |
| `efms stop` | Stop the server |
| `efms status` | Show server and environment status |
| `efms test` | Run all test modules |
| `efms test <name>` | Run a specific module |
| `efms ingest` | Ingest a trace from stdin (for hooks) |
| `efms import <path>` | Import a transcript file |
| `efms import --latest` | Import most recent transcript |
| `efms mcp` | Start MCP server on stdio |

## API

| Endpoint | Method | Description |
|---|---|---|
| `/health` | GET | Liveness check |
| `/events` | WebSocket | Live event stream |
| `/events/history` | GET | Recent events |

Default port: `6637`

## Development

```sh
cargo build                    # Build
cargo test                     # Run all tests (86+)
cargo clippy -- -D warnings    # Lint
cargo fmt                      # Format
cargo install --path .         # Install binary
```

## License

[MIT](LICENSE)
