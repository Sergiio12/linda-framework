/// Error returned by SQLx-backed data adapters.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct SqlxError(#[from] pub sqlx::Error);
