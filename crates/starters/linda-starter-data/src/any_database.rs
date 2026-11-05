//! Runtime-polymorphic database facade (`AnyDatabase`) dispatching connection
//! pooling, health pings, migrations, and `RepositoryHandle<T, Id>` creation
//! dynamically from `database.url` across all 6 supported SQL engines.

use crate::dialect::{DialectError, SqlDialect};
use crate::pool_config::DatabasePoolConfig;
#[cfg(any(
    feature = "sqlite",
    feature = "postgres",
    feature = "mysql",
    feature = "mariadb",
    feature = "mssql",
    feature = "oracle"
))]
use crate::{Entity, RepositoryHandle};
#[cfg(any(
    feature = "sqlite",
    feature = "postgres",
    feature = "mysql",
    feature = "mariadb",
    feature = "mssql",
    feature = "oracle"
))]
use std::hash::Hash;
use std::path::Path;
use thiserror::Error;

/// Errors raised by [`AnyDatabase`].
#[derive(Debug, Error)]
pub enum AnyDatabaseError {
    #[error(transparent)]
    Dialect(#[from] DialectError),
    #[error(
        "SQL dialect `{dialect}` is not compiled in; enable feature `{feature}` in Cargo.toml"
    )]
    FeatureNotEnabled {
        dialect: SqlDialect,
        feature: &'static str,
    },
    #[error("database operation failed on `{dialect}`: {message}")]
    Backend {
        dialect: SqlDialect,
        message: String,
    },
}

/// Engine-agnostic database handle constructed from [`DatabasePoolConfig`].
#[derive(Clone)]
pub enum AnyDatabase {
    #[cfg(feature = "sqlite")]
    Sqlite(crate::SqliteDatabase),
    #[cfg(feature = "postgres")]
    Postgres(crate::PostgresDatabase),
    #[cfg(feature = "mysql")]
    MySql(crate::MySqlDatabase),
    #[cfg(feature = "mariadb")]
    MariaDb(crate::MariaDbDatabase),
    #[cfg(feature = "mssql")]
    Mssql(crate::MssqlDatabase),
    #[cfg(feature = "oracle")]
    Oracle(crate::OracleDatabase),
    /// Pure in-memory fallback useful in minimal unit tests without engine features.
    InMemory(SqlDialect),
}

impl AnyDatabase {
    /// Auto-detects the [`SqlDialect`] from `config.url` and initializes the native pool.
    pub async fn connect_with_config(
        config: &DatabasePoolConfig,
    ) -> Result<Self, AnyDatabaseError> {
        let dialect = config.dialect()?;
        match dialect {
            SqlDialect::Sqlite => {
                #[cfg(feature = "sqlite")]
                {
                    let db = crate::SqliteDatabase::connect_with_config(config)
                        .await
                        .map_err(|e| AnyDatabaseError::Backend {
                            dialect,
                            message: e.to_string(),
                        })?;
                    Ok(Self::Sqlite(db))
                }
                #[cfg(not(feature = "sqlite"))]
                Err(AnyDatabaseError::FeatureNotEnabled {
                    dialect,
                    feature: "linda/data-sqlx",
                })
            }
            SqlDialect::Postgres => {
                #[cfg(feature = "postgres")]
                {
                    let db = crate::PostgresDatabase::connect_with_config(config)
                        .await
                        .map_err(|e| AnyDatabaseError::Backend {
                            dialect,
                            message: e.to_string(),
                        })?;
                    Ok(Self::Postgres(db))
                }
                #[cfg(not(feature = "postgres"))]
                Err(AnyDatabaseError::FeatureNotEnabled {
                    dialect,
                    feature: "linda/data-postgres",
                })
            }
            SqlDialect::MySql => {
                #[cfg(feature = "mysql")]
                {
                    let db = crate::MySqlDatabase::connect_with_config(config)
                        .await
                        .map_err(|e| AnyDatabaseError::Backend {
                            dialect,
                            message: e.to_string(),
                        })?;
                    Ok(Self::MySql(db))
                }
                #[cfg(not(feature = "mysql"))]
                Err(AnyDatabaseError::FeatureNotEnabled {
                    dialect,
                    feature: "linda/data-mysql",
                })
            }
            SqlDialect::MariaDb => {
                #[cfg(feature = "mariadb")]
                {
                    let db = crate::MariaDbDatabase::connect_with_config(config)
                        .await
                        .map_err(|e| AnyDatabaseError::Backend {
                            dialect,
                            message: e.to_string(),
                        })?;
                    Ok(Self::MariaDb(db))
                }
                #[cfg(not(feature = "mariadb"))]
                Err(AnyDatabaseError::FeatureNotEnabled {
                    dialect,
                    feature: "linda/data-mariadb",
                })
            }
            SqlDialect::Mssql => {
                #[cfg(feature = "mssql")]
                {
                    let db = crate::MssqlDatabase::connect_with_config(config)
                        .await
                        .map_err(|e| AnyDatabaseError::Backend {
                            dialect,
                            message: e.to_string(),
                        })?;
                    Ok(Self::Mssql(db))
                }
                #[cfg(not(feature = "mssql"))]
                Err(AnyDatabaseError::FeatureNotEnabled {
                    dialect,
                    feature: "linda/data-mssql",
                })
            }
            SqlDialect::Oracle => {
                #[cfg(feature = "oracle")]
                {
                    let db = crate::OracleDatabase::connect_with_config(config)
                        .await
                        .map_err(|e| AnyDatabaseError::Backend {
                            dialect,
                            message: e.to_string(),
                        })?;
                    Ok(Self::Oracle(db))
                }
                #[cfg(not(feature = "oracle"))]
                Err(AnyDatabaseError::FeatureNotEnabled {
                    dialect,
                    feature: "linda/data-oracle",
                })
            }
        }
    }

    /// Active [`SqlDialect`] of this database handle.
    pub const fn dialect(&self) -> SqlDialect {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(_) => SqlDialect::Sqlite,
            #[cfg(feature = "postgres")]
            Self::Postgres(_) => SqlDialect::Postgres,
            #[cfg(feature = "mysql")]
            Self::MySql(_) => SqlDialect::MySql,
            #[cfg(feature = "mariadb")]
            Self::MariaDb(_) => SqlDialect::MariaDb,
            #[cfg(feature = "mssql")]
            Self::Mssql(_) => SqlDialect::Mssql,
            #[cfg(feature = "oracle")]
            Self::Oracle(_) => SqlDialect::Oracle,
            Self::InMemory(dialect) => *dialect,
        }
    }

    /// Executes the engine's native liveness query (`SELECT 1` / `SELECT 1 FROM DUAL`).
    pub async fn ping(&self) -> Result<(), AnyDatabaseError> {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(db) => db.ping().await.map_err(|e| AnyDatabaseError::Backend {
                dialect: self.dialect(),
                message: e.to_string(),
            }),
            #[cfg(feature = "postgres")]
            Self::Postgres(db) => db.ping().await.map_err(|e| AnyDatabaseError::Backend {
                dialect: self.dialect(),
                message: e.to_string(),
            }),
            #[cfg(feature = "mysql")]
            Self::MySql(db) => db.ping().await.map_err(|e| AnyDatabaseError::Backend {
                dialect: self.dialect(),
                message: e.to_string(),
            }),
            #[cfg(feature = "mariadb")]
            Self::MariaDb(db) => db.ping().await.map_err(|e| AnyDatabaseError::Backend {
                dialect: self.dialect(),
                message: e.to_string(),
            }),
            #[cfg(feature = "mssql")]
            Self::Mssql(db) => db.ping().await.map_err(|e| AnyDatabaseError::Backend {
                dialect: self.dialect(),
                message: e.to_string(),
            }),
            #[cfg(feature = "oracle")]
            Self::Oracle(db) => db.ping().await.map_err(|e| AnyDatabaseError::Backend {
                dialect: self.dialect(),
                message: e.to_string(),
            }),
            Self::InMemory(_) => Ok(()),
        }
    }

    /// Applies pending `.sql` migrations from `directory`.
    pub async fn run_migrations(
        &self,
        directory: impl AsRef<Path>,
    ) -> Result<(), AnyDatabaseError> {
        let dialect = self.dialect();
        let dir = directory.as_ref();
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(db) => {
                db.run_migrations(dir)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(db) => {
                db.run_migrations(dir)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })
            }
            #[cfg(feature = "mysql")]
            Self::MySql(db) => {
                db.run_migrations(dir)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })
            }
            #[cfg(feature = "mariadb")]
            Self::MariaDb(db) => {
                db.run_migrations(dir)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })
            }
            #[cfg(feature = "mssql")]
            Self::Mssql(db) => {
                db.run_migrations(dir)
                    .await
                    .map(|_| ())
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })
            }
            #[cfg(feature = "oracle")]
            Self::Oracle(db) => {
                db.run_migrations(dir)
                    .await
                    .map(|_| ())
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })
            }
            Self::InMemory(_) => {
                let _ = crate::MigrationPlan::from_directory(dir).map_err(|e| {
                    AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    }
                })?;
                Ok(())
            }
        }
    }

    /// Creates a type-erased [`RepositoryHandle<T, Id>`] backed by the active database engine.
    #[cfg(any(
        feature = "sqlite",
        feature = "postgres",
        feature = "mysql",
        feature = "mariadb",
        feature = "mssql",
        feature = "oracle"
    ))]
    pub async fn json_repository<T, Id>(
        &self,
        table_name: &str,
    ) -> Result<RepositoryHandle<T, Id>, AnyDatabaseError>
    where
        T: Entity<Id>
            + Clone
            + serde::Serialize
            + serde::de::DeserializeOwned
            + Send
            + Sync
            + 'static,
        Id: Clone + Eq + Hash + ToString + Send + Sync + 'static,
    {
        let dialect = self.dialect();
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(db) => {
                let repo = crate::SqliteJsonRepository::<T, Id>::new(db.clone(), table_name)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })?;
                Ok(RepositoryHandle::new(repo))
            }
            #[cfg(feature = "postgres")]
            Self::Postgres(db) => {
                let repo = crate::PostgresJsonRepository::<T, Id>::new(db.clone(), table_name)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })?;
                Ok(RepositoryHandle::new(repo))
            }
            #[cfg(feature = "mysql")]
            Self::MySql(db) => {
                let repo = crate::MySqlJsonRepository::<T, Id>::new(db.clone(), table_name)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })?;
                Ok(RepositoryHandle::new(repo))
            }
            #[cfg(feature = "mariadb")]
            Self::MariaDb(db) => {
                let repo = crate::MariaDbJsonRepository::<T, Id>::new(db.clone(), table_name)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })?;
                Ok(RepositoryHandle::new(repo))
            }
            #[cfg(feature = "mssql")]
            Self::Mssql(db) => {
                let repo = crate::MssqlJsonRepository::<T, Id>::new(db.clone(), table_name)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })?;
                Ok(RepositoryHandle::new(repo))
            }
            #[cfg(feature = "oracle")]
            Self::Oracle(db) => {
                let repo = crate::OracleJsonRepository::<T, Id>::new(db.clone(), table_name)
                    .await
                    .map_err(|e| AnyDatabaseError::Backend {
                        dialect,
                        message: e.to_string(),
                    })?;
                Ok(RepositoryHandle::new(repo))
            }
            Self::InMemory(_) => Ok(RepositoryHandle::new(
                crate::InMemoryRepository::<T, Id>::new(),
            )),
        }
    }
}
