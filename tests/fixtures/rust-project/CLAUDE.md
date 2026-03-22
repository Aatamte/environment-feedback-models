# Project Instructions

This is a Rust CLI tool for data processing.

## Error Handling

- Always use `?` for error propagation, never `.unwrap()`
- Define custom error types using `thiserror`
- Return `Result<T, Error>` from all public functions

## Code Style

- Use `snake_case` for functions and variables
- Prefer iterators over manual loops
- No `unsafe` code without a safety comment

## Testing

- Every public function must have at least one unit test
- Use `assert_eq!` with descriptive messages
- Integration tests go in `tests/`
