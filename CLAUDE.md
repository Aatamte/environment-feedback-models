# EFMS Project Instructions

## Error Handling

- Always use `?` for error propagation, never `.unwrap()`
- Use the `EfmError` type for all errors in this project
- Return `Result<T>` from all public functions

## Code Style

- Follow Rust conventions: snake_case for functions, CamelCase for types
- Keep functions small and focused
- No unsafe code without justification

## Testing

- Every module has inline `#[cfg(test)] mod tests`
- Integration tests go in `tests/`
- Test both success and error paths
