# Project Instructions

A TypeScript REST API using Express and Prisma.

## Error Handling

- Use custom error classes that extend `AppError`
- Always return proper HTTP status codes — no generic 500s
- Validate request bodies with zod schemas before processing

## Security

- Never log sensitive data (passwords, tokens, PII)
- Sanitize all user input before database queries
- Use parameterized queries through Prisma — no raw SQL
- Set CORS headers explicitly, never use `*` in production

## Code Style

- Use `const` by default, `let` only when reassignment is needed
- Prefer `async/await` over `.then()` chains
- No `any` types — define proper interfaces
