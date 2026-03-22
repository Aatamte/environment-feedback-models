# Configuration

All configuration lives in `.efms/config.json`, created by `efms init`. A service is enabled by its presence in the config — no `"enabled": true` flag required.

## Default Config

```json
{
  "port": 6637,
  "mcp": true,
  "instructions": [],
  "model_dir": null,
  "environment": {
    "services": {
      "filesystem": {
        "watch": ".",
        "ignore_file": ".gitignore"
      }
    }
  }
}
```

## Full Example

```json
{
  "port": 6637,
  "mcp": true,
  "instructions": ["CLAUDE.md", "docs/conventions.md"],
  "model_dir": ".efms/models/minilm-l6-v2",
  "environment": {
    "services": {
      "filesystem": {
        "watch": "src",
        "events": ["FileCreated", "FileModified"],
        "ignore_file": ".gitignore"
      },
      "git": {
        "events": ["GitNewCommit"]
      }
    }
  }
}
```

## Reference

### Top-level

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `port` | `u16` | `6637` | Port the HTTP/WebSocket server listens on. |
| `mcp` | `bool` | `true` | Enable the MCP server on the HTTP port (`/mcp`). |
| `instructions` | `string[]` | `[]` | Paths to instruction files (relative to project root). Parsed into directives and embedded for action mapping. |
| `model_dir` | `string` or `null` | `null` | Path to the embedding model directory (relative to project root). Set automatically after `efms download-model`. |
| `environment` | object | — | Environment and service configuration. |

### `environment.services.filesystem`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `watch` | `string` | `"."` | Directory to watch, relative to the project root. |
| `events` | `string[]` or `null` | `null` (all) | Event types to forward. See [Event Filtering](#event-filtering). |
| `ignore_file` | `string` | `".gitignore"` | Path to a gitignore-format file. Matched paths are silently dropped. |

### `environment.services.git`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `events` | `string[]` or `null` | `null` (all) | Event types to forward. See [Event Filtering](#event-filtering). |

Auto-enabled by `efms init` when `.git/` exists.

## Event Filtering

Each service can specify which event types to forward to the bus.

| Config | Behavior |
|--------|----------|
| `"events": ["FileCreated", "FileModified"]` | Subscribe to specific event types only |
| `"events": ["*"]` | Subscribe to all events from this service |
| *(key omitted or `null`)* | Subscribe to all events from this service |

## CLI Overrides

CLI flags take precedence over values in `config.json`:

```sh
efms start --port 4000
```

| Flag | Overrides |
|------|-----------|
| `--port <PORT>` | `port` |
