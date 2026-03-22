# API Reference

The efms server exposes HTTP endpoints and an MCP server. All responses are JSON unless otherwise noted.

## `GET /health`

Liveness check.

**Response:** `200 OK`

```
ok
```

## `GET /events` — WebSocket

Upgrade to a WebSocket connection for a live stream of environment events. Each message is a JSON-encoded `EnvironmentEvent`:

```json
{
  "service": "filesystem",
  "kind": {
    "type": "FileCreated",
    "path": "/src/main.rs"
  },
  "timestamp": "2026-03-21T12:00:00Z",
  "metadata": null
}
```

### Event Fields

| Field | Type | Description |
|-------|------|-------------|
| `service` | `string` | Name of the service that produced the event (e.g., `"filesystem"`, `"git"`). |
| `kind` | `object` | Tagged union describing what happened. The `type` field is the discriminant. |
| `timestamp` | `string` | ISO 8601 UTC timestamp. |
| `metadata` | `any` | Optional extra data. `null` when not applicable. |

### Event Types

| Type | Service | Fields | Description |
|------|---------|--------|-------------|
| `FileCreated` | `filesystem` | `path` | A file was created. |
| `FileModified` | `filesystem` | `path` | A file was modified. |
| `FileDeleted` | `filesystem` | `path` | A file was deleted. |
| `GitFileChanged` | `git` | `path`, `status` | A file's git status changed. |
| `GitNewCommit` | `git` | `hash`, `message` | A new commit was made. |

### Connection Behavior

- If the client falls behind, lagged events are dropped and the server logs the gap.
- The server sends `Close` frames on shutdown.

## `GET /events/history`

Returns a JSON array of recent events from the ring buffer (up to 100), oldest first.

**Response:** `200 OK`

```json
[
  {
    "service": "filesystem",
    "kind": { "type": "FileModified", "path": "/src/lib.rs" },
    "timestamp": "2026-03-21T12:00:00Z",
    "metadata": null
  }
]
```

## `/mcp` — MCP Server

When `"mcp": true` in config, the MCP server is available at `/mcp` via HTTP.

### Tools

| Tool | Parameters | Description |
|------|-----------|-------------|
| `efms_status` | — | Check environment state, instructions, model, classifiers |
| `efms_classify` | `tool_name`, `tool_input`, `classifier?` | Classify a tool action against instructions + trained classifier |
| `efms_label` | `code`, `label`, `name?` | Label a code example for online classifier training |
| `efms_eval` | `tool_name`, `tool_input` | Evaluate a tool action against instruction directives |
