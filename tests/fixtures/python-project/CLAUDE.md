# Project Instructions

A Python data pipeline using pandas and SQLAlchemy.

## Error Handling

- Use explicit exception handling with specific exception types
- Never use bare `except:` — always catch a named exception
- Log errors with `logging.error()` before re-raising

## Code Style

- Type hints on all function signatures
- Use `pathlib.Path` instead of string paths
- Prefer list comprehensions over `map()`/`filter()`
- Maximum line length: 100 characters

## Data Handling

- Always validate DataFrame schemas before processing
- Use parameterized queries for SQL — never string interpolation
- Close database connections in a `finally` block or use context managers

## Testing

- Use pytest, not unittest
- Mock external services in tests
- Test edge cases: empty DataFrames, null values, duplicate rows
