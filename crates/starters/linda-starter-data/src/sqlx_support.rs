use crate::{DatabasePoolConfig, SqlDialect, SqlxError};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::str::FromStr;
use std::time::Duration;

/// A managed SQLx SQLite connection pool.
#[derive(Clone)]
pub struct SqliteDatabase {
    pool: SqlitePool,
}

impl SqliteDatabase {
    /// Opens a SQLite database URL and initializes a connection pool.
    ///
    /// In-memory databases use one persistent connection regardless of
    /// `max_connections`, because each private SQLite memory connection owns a
    /// separate database. File-backed databases use the requested pool size,
    /// clamped to at least one connection.
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, SqlxError> {
        let config = DatabasePoolConfig::new(database_url).with_max_connections(max_connections);
        Self::connect_with_config(&config).await
    }

    /// Opens a SQLite pool using a full [`DatabasePoolConfig`] (applying WAL,
    /// `busy_timeout`, `foreign_keys`, and lifecycle timeouts on file-backed DBs).
    pub async fn connect_with_config(config: &DatabasePoolConfig) -> Result<Self, SqlxError> {
        let in_memory = is_in_memory_database_url(&config.url);
        let pool_options = SqlitePoolOptions::new()
            .acquire_timeout(config.acquire_timeout)
            .test_before_acquire(config.test_before_acquire);

        if in_memory {
            let pool = pool_options
                .max_connections(1)
                .min_connections(1)
                .idle_timeout(None::<Duration>)
                .max_lifetime(None::<Duration>)
                .connect(&config.url)
                .await?;
            return Ok(Self { pool });
        }

        let mut connect_options = SqliteConnectOptions::from_str(&config.url)?
            .foreign_keys(true)
            .busy_timeout(config.sqlite_busy_timeout)
            .statement_cache_capacity(config.statement_cache_capacity);
        if config.sqlite_wal {
            connect_options = connect_options
                .journal_mode(SqliteJournalMode::Wal)
                .synchronous(SqliteSynchronous::Normal);
        }

        let pool = pool_options
            .max_connections(config.max_connections.max(1))
            .min_connections(config.min_connections.min(config.max_connections.max(1)))
            .idle_timeout(config.idle_timeout)
            .max_lifetime(config.max_lifetime)
            .connect_with(connect_options)
            .await?;
        Ok(Self { pool })
    }

    /// Returns [`SqlDialect::Sqlite`].
    pub const fn dialect(&self) -> SqlDialect {
        SqlDialect::Sqlite
    }

    /// Returns a reference to the underlying SQLx pool.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Verifies that the database pool can execute a lightweight query.
    pub async fn ping(&self) -> Result<(), SqlxError> {
        let _: (i64,) = sqlx::query_as("SELECT 1").fetch_one(&self.pool).await?;
        Ok(())
    }

    /// Begins an explicit SQLite transaction.
    pub async fn begin(&self) -> Result<Transaction<'_, Sqlite>, SqlxError> {
        Ok(self.pool.begin().await?)
    }

    /// Runs one SQL statement, commonly used for schema initialization.
    pub async fn execute(&self, statement: &str) -> Result<u64, SqlxError> {
        let result = sqlx::query(statement).execute(&self.pool).await?;
        Ok(result.rows_affected())
    }

    /// Applies pending SQLx migrations from a directory of `.sql` files.
    ///
    /// Migrations already recorded by SQLx are skipped, so this may be called
    /// repeatedly during application startup.
    pub async fn run_migrations(
        &self,
        directory: impl AsRef<std::path::Path>,
    ) -> Result<(), sqlx::migrate::MigrateError> {
        let migrator = sqlx::migrate::Migrator::new(directory.as_ref()).await?;
        migrator.run(&self.pool).await
    }

    /// Closes all pool connections and waits for completion.
    pub async fn close(self) {
        self.pool.close().await;
    }
}

fn is_in_memory_database_url(database_url: &str) -> bool {
    let (filename, query) = database_url.split_once('?').unwrap_or((database_url, ""));
    let has_memory_mode = query.split('&').any(|parameter| parameter == "mode=memory");
    filename.contains(":memory:") || has_memory_mode
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_private_and_uri_in_memory_database_urls() {
        for database_url in [
            "sqlite::memory:",
            "sqlite::memory:?cache=shared",
            "sqlite:file::memory:?cache=shared",
            "sqlite:file:linda?mode=memory&cache=shared",
        ] {
            assert!(
                is_in_memory_database_url(database_url),
                "expected an in-memory URL: {database_url}"
            );
        }
        assert!(!is_in_memory_database_url("sqlite://linda.db?mode=rwc"));
    }

    #[tokio::test]
    async fn ping_succeeds_for_a_connected_database() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");

        database.ping().await.expect("ping database");
    }

    #[tokio::test]
    async fn private_memory_database_is_limited_to_one_connection() {
        let database = SqliteDatabase::connect("sqlite::memory:", 5)
            .await
            .expect("open in-memory SQLite");
        let mut first_connection = database
            .pool()
            .acquire()
            .await
            .expect("acquire in-memory connection");
        sqlx::query("CREATE TABLE retained_entries (id INTEGER PRIMARY KEY)")
            .execute(&mut *first_connection)
            .await
            .expect("create table on the first connection");

        let second_connection = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            database.pool().acquire(),
        )
        .await;
        assert!(
            second_connection.is_err(),
            "a private in-memory database must not open an isolated second connection"
        );
        drop(first_connection);

        let (table_count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM sqlite_master WHERE name = 'retained_entries'")
                .fetch_one(database.pool())
                .await
                .expect("query the original in-memory database");
        assert_eq!(table_count, 1);
    }

    #[tokio::test]
    async fn applies_pending_migrations_idempotently() {
        let migrations = tempfile::tempdir().expect("temporary migrations directory");
        std::fs::write(
            migrations.path().join("1_create_entries.sql"),
            "CREATE TABLE entries (id INTEGER PRIMARY KEY, label TEXT NOT NULL);",
        )
        .expect("create table migration");
        std::fs::write(
            migrations.path().join("2_seed_entries.sql"),
            "INSERT INTO entries (id, label) VALUES (1, 'first'), (2, 'second');",
        )
        .expect("seed migration");
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");

        database
            .run_migrations(migrations.path())
            .await
            .expect("run migrations");
        database
            .run_migrations(migrations.path())
            .await
            .expect("re-run migrations");

        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM entries")
            .fetch_one(database.pool())
            .await
            .expect("count migrated entries");
        assert_eq!(count, 2);
    }

    #[tokio::test]
    async fn explicit_transaction_can_be_rolled_back() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");
        database
            .execute("CREATE TABLE entries (id INTEGER PRIMARY KEY)")
            .await
            .expect("create table");

        let mut transaction = database.begin().await.expect("begin transaction");
        sqlx::query("INSERT INTO entries (id) VALUES (1)")
            .execute(&mut *transaction)
            .await
            .expect("insert in transaction");
        transaction.rollback().await.expect("rollback");

        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM entries")
            .fetch_one(database.pool())
            .await
            .expect("count rows");
        assert_eq!(count, 0);
    }
}
