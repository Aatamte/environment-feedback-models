/// Errors that can occur within the EFM system.
#[derive(Debug, thiserror::Error)]
pub enum EfmError {
    /// An I/O error occurred.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// A filesystem watch error occurred.
    #[error("watch error: {0}")]
    Watch(#[from] notify::Error),

    /// A JSON serialization/deserialization error occurred.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// A database error occurred.
    #[error("db error: {0}")]
    Db(#[from] rusqlite::Error),

    /// A git error occurred.
    #[error("git error: {0}")]
    Git(#[from] git2::Error),

    /// A classifier error occurred.
    #[error("classifier error: {0}")]
    Classifier(String),

    /// A server-related error occurred.
    #[error("server error: {0}")]
    Server(String),
}

/// Convenience alias for results within the EFM system.
pub type Result<T> = std::result::Result<T, EfmError>;
