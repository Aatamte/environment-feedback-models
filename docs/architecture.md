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
│  │ FileCreated  │  │ BranchChanged│  │
│  │ FileModified │  │ NewCommit    │  │
│  │ FileDeleted  │  │ StagingChange│  │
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
      └────────┬───────┘
               │
               ▼
         Agent Hooks
    (Claude Code, etc.)
```

## Components

### Environment

One instance per project. The environment reads `.efms/config.json` to determine which services to start, owns their lifecycle, and routes their events through a shared filter before they reach the event bus.

The environment applies per-service event filters so that only the event types specified in config are forwarded. Filters support wildcards (`["*"]`) and specific type lists (`["FileCreated", "FileDeleted"]`).

### Services

Pluggable observers that implement the `Service` trait:

```rust
pub trait Service: Send + Sync {
    fn name(&self) -> &str;
    fn start(&mut self, tx: mpsc::UnboundedSender<EnvironmentEvent>) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
}
```

Each service watches one aspect of the environment and emits typed `EnvironmentEvent` values through the provided channel. Currently implemented:

| Service | Crate | Events |
|---------|-------|--------|
| **Filesystem** | `notify` + `ignore` | `FileCreated`, `FileModified`, `FileDeleted` |

The filesystem service respects `.gitignore` patterns — ignored paths never produce events.

### Event Bus

The central pub/sub hub. It has two responsibilities:

1. **Broadcast** — fans out each event to all connected WebSocket subscribers via a `tokio::sync::broadcast` channel.
2. **History** — maintains a ring buffer of the most recent 100 events, queryable via the `/events/history` endpoint.

### Agent Hooks

The server delivers feedback into agent runtimes through their hook systems. For example, Claude Code exposes `PreToolUse` and `PostToolUse` hooks that efms can write to, injecting environment-aware context directly into the agent's workflow.
