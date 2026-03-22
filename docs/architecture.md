# Architecture

```
┌─────────────────────────────────────┐
│           Environment               │
│  (singleton per project)            │
│                                     │
│  ┌─────────────┐  ┌──────────────┐  │
│  │ Filesystem   │  │ Git          │  │
│  │ Service      │  │ Service      │  │
│  │              │  │              │  │
│  │ FileCreated  │  │ GitFileChgd  │  │
│  │ FileModified │  │ GitNewCommit │  │
│  │ FileDeleted  │  │              │  │
│  └──────┬───────┘  └──────┬───────┘  │
│         │                 │          │
│         └────────┬────────┘          │
│                  ▼                   │
│             Event Bus                │
└──────────────┬───────────────────────┘
               │
               ▼
      ┌────────────────┐
      │  HTTP / WS API │
      │                │
      │  /health       │
      │  /events (ws)  │
      │  /events/history│
      │  /mcp          │
      └────────┬───────┘
               │
               ▼
         Agent Hooks
    (Claude Code, Codex, etc.)
               │
               ▼
      ┌────────────────────────────┐
      │         Trace DB           │
      │     sessions, traces       │
      └────────┬───────────────────┘
               │
       ┌───────┴───────┐
       │               │
       ▼               ▼
  ┌──────────┐  ┌─────────────────┐
  │Classifier│  │  Instructions   │
  │          │  │                 │
  │ MiniLM   │  │ Parse .md files │
  │ embedder │  │ Embed directives│
  │ + linear │  │ Map to actions  │
  │ head     │  │ Eval compliance │
  └──────────┘  └─────────────────┘
```

## Components

### Environment

One instance per project. The environment reads `.efms/config.json` to determine which services to start, owns their lifecycle, and routes their events through a shared filter before they reach the event bus.

### Services

Pluggable observers that implement the `Service` trait:

```rust
pub trait Service: Send + Sync {
    fn name(&self) -> &str;
    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
}
```

| Service | Crate | Events |
|---------|-------|--------|
| **Filesystem** | `notify` + `ignore` | `FileCreated`, `FileModified`, `FileDeleted` |
| **Git** | `git2` + `notify` | `GitFileChanged`, `GitNewCommit` |

### Event Bus

The central pub/sub hub:

1. **Broadcast** — fans out each event to all connected WebSocket subscribers via `tokio::sync::broadcast`.
2. **History** — maintains a ring buffer of the most recent 100 events, queryable via `/events/history`.

### Trace DB

SQLite database (`.efms/efms.db`):

- **sessions** — agent sessions with adapter type and timestamps
- **traces** — typed agent actions (ToolCall, UserMessage, AssistantMessage, etc.) with outcomes

### Classifier

ML classifier with two layers:

1. **Embedder** — frozen MiniLM-L6-v2 transformer loaded via `candle`. Produces 384-dim embeddings. Downloaded via `efms download-model`.
2. **Linear head** — trainable with softmax + cross-entropy loss + SGD. Supports online learning and dynamic class addition. Persisted to `.efms/classifiers/` (up to 5 named classifiers).

### Instructions

Parses instruction files listed in config:

1. **Parser** — splits markdown on headings into directives with source tracking
2. **Embedder** — embeds each directive using MiniLM
3. **Extractor** — pulls embeddable text from agent actions (Edit → `new_string`, Write → `content`, Bash → `command`)
4. **Eval** — maps actions to the most relevant directives via cosine similarity

### Adapters

Translate product-specific formats into generic `TraceAction` values:

| Adapter | Format | Ingestion |
|---------|--------|-----------|
| **Claude Code** | Hook JSON + JSONL transcripts | `efms ingest` / `efms import` |
| **Codex** | Session JSONL | `efms ingest` / `efms import` |

### MCP Integration

Tools exposed to agents via the Model Context Protocol over HTTP (`/mcp`):

- `efms_status` — check environment state, instructions, model, classifiers
- `efms_classify` — classify a tool action against instructions + trained classifier
- `efms_label` — label code examples for online training
- `efms_eval` — evaluate actions against instruction directives

### Agent Hooks

EFMS integrates with agent hook systems for real-time feedback:

- **PostToolUse** — `efms ingest` records traces after each tool call
- **PreToolUse** — `efms classify` catches mistakes before tools execute (exit code 2 blocks the action)
