//! Data access contracts and in-memory repository support.

mod repository;

pub use repository::{Entity, InMemoryRepository, Repository, RepositoryError};

#[cfg(feature = "sqlx")]
mod sqlx_support;

#[cfg(feature = "sqlx")]
pub use sqlx_support::{SqliteDatabase, SqlxError};

#[cfg(feature = "sqlx")]
mod sqlite_repository;

#[cfg(feature = "sqlx")]
pub use sqlite_repository::{SqliteJsonRepository, SqliteRepositoryError};
