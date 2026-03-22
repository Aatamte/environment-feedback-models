# API Conventions

## Request Validation

- Every endpoint must validate its request body using a zod schema
- Return 400 with structured error messages for validation failures
- Include the field name and expected type in error responses

## Response Format

- All responses must follow: `{ data: T, error: null }` or `{ data: null, error: { message, code } }`
- Use pagination for list endpoints: `{ data: T[], meta: { total, page, limit } }`
- Include `request_id` in all error responses for debugging

## Authentication

- Use JWT tokens with short expiry (15 minutes)
- Refresh tokens stored in httpOnly cookies
- Rate limit auth endpoints: 5 attempts per minute per IP
