/// GET /health — basic liveness check.
pub async fn health() -> &'static str {
    "ok"
}
