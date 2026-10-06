//! Data contracts, repository implementations, and optional SQLx/SQLite adapters.

mod repository;

pub use repository::{
    Entity, InMemoryRepository, Page, PageRequest, PageRequestError, Repository, RepositoryError,
    RepositoryHandle,
};

#[cfg(feature = "sqlx")]
mod sqlx_support;

#[cfg(feature = "sqlx")]
pub use sqlx_support::{SqliteDatabase, SqlxError};

#[cfg(feature = "sqlx")]
pub use sqlx::sqlite::SqliteRow;

#[cfg(feature = "sqlx")]
pub use sqlx::Row as SqliteRowExt;

#[cfg(feature = "sqlx")]
mod sqlite_repository;

#[cfg(feature = "sqlx")]
pub use sqlite_repository::{SqliteJsonRepository, SqliteRepositoryError};

#[cfg(feature = "sqlx")]
mod sqlite_relational;

#[cfg(feature = "sqlx")]
pub use sqlite_relational::{SqliteRecord, SqliteRepository, SqliteValue};
