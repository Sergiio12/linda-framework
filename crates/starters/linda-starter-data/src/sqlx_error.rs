use crate::RepositoryError;

/// Error returned by SQLx-backed data adapters.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct SqlxError(#[from] pub sqlx::Error);

impl SqlxError {
    /// Returns the wrapped SQLx error.
    ///
    /// `#[transactional]` uses this accessor to translate `begin` failures
    /// without naming `SqlxError`, so the generated code stays valid in crates
    /// that depend on this starter but not on the `linda` facade.
    pub fn into_inner(self) -> sqlx::Error {
        self.0
    }
}

/// Converts a pooled SQLx error into a repository error.
///
/// Adapters raise this error when a transaction they own cannot start, commit,
/// or roll back, so `RepositoryError` works as the error type of transactional
/// services without extra glue.
impl From<SqlxError> for RepositoryError {
    fn from(error: SqlxError) -> Self {
        RepositoryError::Storage(format!("database transaction failed: {error}"))
    }
}

/// Converts a raw SQLx error into a repository error.
///
/// SQLx transactions return `sqlx::Error` directly from `commit` and
/// `rollback`, so `RepositoryError` implements this conversion to satisfy the
/// `#[transactional]` bound on all three engines.
impl From<sqlx::Error> for RepositoryError {
    fn from(error: sqlx::Error) -> Self {
        RepositoryError::from(SqlxError::from(error))
    }
}
