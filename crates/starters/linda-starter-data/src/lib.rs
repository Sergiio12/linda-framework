//! Data contracts, repository implementations, and optional SQLx database adapters.

mod repository;

pub use repository::{
    Entity, InMemoryRepository, Page, PageRequest, PageRequestError, Repository, RepositoryError,
    RepositoryHandle,
};

#[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
mod sqlx_error;

#[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
pub use sqlx_error::SqlxError;

#[cfg(any(feature = "postgres", feature = "mysql"))]
mod sqlx_json_repository;

#[cfg(any(feature = "postgres", feature = "mysql"))]
pub use sqlx_json_repository::SqlxJsonRepositoryError;

#[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
pub use sqlx;

#[cfg(feature = "sqlite")]
mod sqlx_support;

#[cfg(feature = "sqlite")]
pub use sqlx_support::SqliteDatabase;

#[cfg(feature = "sqlite")]
pub use sqlx::sqlite::SqliteRow;

#[cfg(feature = "sqlite")]
pub use sqlx::Row as SqliteRowExt;

#[cfg(feature = "sqlite")]
mod sqlite_repository;

#[cfg(feature = "sqlite")]
pub use sqlite_repository::{SqliteJsonRepository, SqliteRepositoryError};

#[cfg(feature = "sqlite")]
mod sqlite_relational;

#[cfg(feature = "sqlite")]
pub use sqlite_relational::{SqliteRecord, SqliteRepository, SqliteValue};

#[cfg(feature = "postgres")]
mod postgres_support;

#[cfg(feature = "postgres")]
pub use postgres_support::PostgresDatabase;

#[cfg(feature = "postgres")]
mod postgres_json_repository;

#[cfg(feature = "postgres")]
pub use postgres_json_repository::PostgresJsonRepository;

#[cfg(feature = "postgres")]
pub use sqlx::postgres::PgRow as PostgresRow;

#[cfg(feature = "mysql")]
mod mysql_support;

#[cfg(feature = "mysql")]
pub use mysql_support::MySqlDatabase;

#[cfg(feature = "mysql")]
mod mysql_json_repository;

#[cfg(feature = "mysql")]
pub use mysql_json_repository::MySqlJsonRepository;

#[cfg(feature = "mysql")]
pub use sqlx::mysql::MySqlRow;
