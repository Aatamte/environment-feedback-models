<p align="center">
  <strong>efms</strong><br>
  <em>Environment Feedback Models Server</em>
</p>

<p align="center">
  <a href="docs/architecture.md">Architecture</a> &middot;
  <a href="docs/configuration.md">Configuration</a> &middot;
  <a href="docs/api.md">API Reference</a>
</p>

---

**efms** is a lightweight server that observes your development environment and steers AI agents through real-time feedback signals.

Traditional agent workflows front-load context into prompts. efms inverts this: the environment itself becomes the source of steering. Services watch for changes — filesystem activity, git state, running processes — and push typed events to agents through hooks and WebSocket streams.

## Quick Start

```sh
# Initialize a config in your project root
cd /path/to/your/project
efms init

# Start the server
efms serve
```

This creates `.efms/config.json` with sensible defaults and begins watching your project. Events stream to any connected client over WebSocket at `ws://localhost:6637/events`.

## Development

```sh
cargo build                    # Build
cargo test                     # Run all tests
cargo clippy -- -D warnings    # Lint
cargo fmt                      # Format
```

## License

[MIT](LICENSE) &copy; Aaron Tamte
