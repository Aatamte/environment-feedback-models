# Git Service

DONE. Implemented in `src/services/git.rs`.

- Watches `.git/` via notify, uses `git2` for semantic state
- Emits `GitFileChanged` and `GitNewCommit` events
- Auto-enabled by `efms init` when `.git/` exists
- 8 unit tests
