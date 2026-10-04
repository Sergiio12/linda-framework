use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Sqlite, SqlitePool, Transaction};
use thiserror::Error;

/// A managed SQLx SQLite connection pool.
#[derive(Clone)]
pub struct SqliteDatabase {
    pool: SqlitePool,
}

impl SqliteDatabase {
    /// Opens a SQLite database URL and initializes a connection pool.
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, SqlxError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(max_connections.max(1))
            .connect(database_url)
            .await?;
        Ok(Self { pool })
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

/// SQLx adapter error.
#[derive(Debug, Error)]
#[error(transparent)]
pub struct SqlxError(#[from] pub sqlx::Error);

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ping_succeeds_for_a_connected_database() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");

        database.ping().await.expect("ping database");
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
