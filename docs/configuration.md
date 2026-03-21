# Configuration

All configuration lives in `.efms/config.json`, created by `efms init`. A service is enabled by its presence in the config — no `"enabled": true` flag required.

## Default Config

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

## Reference

### Top-level

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `port` | `u16` | `6637` | Port the HTTP/WebSocket server listens on. |
| `environment` | object | — | Environment and service configuration. |

### `environment.services.filesystem`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `watch` | `string` | `"."` | Directory to watch, relative to the project root. |
| `events` | `string[]` or `null` | `null` (all) | Event types to forward. See [Event Filtering](#event-filtering). |
| `ignore_file` | `string` | `".gitignore"` | Path to a gitignore-format file. Matched paths are silently dropped. |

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
efms serve --port 4000
```

| Flag | Overrides |
|------|-----------|
| `--port <PORT>` | `port` |
