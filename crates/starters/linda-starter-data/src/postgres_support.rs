use crate::SqlxError;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Postgres, Transaction};

/// Managed SQLx PostgreSQL connection pool for local or remote database servers.
#[derive(Clone)]
pub struct PostgresDatabase {
    pool: PgPool,
}

impl PostgresDatabase {
    /// Connects to a PostgreSQL URL and opens a bounded connection pool.
    ///
    /// Set TLS and other connection options in the URL or supply a configured
    /// SQLx pool through [`PostgresDatabase::from_pool`]. A pool size of zero is
    /// clamped to one connection.
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, SqlxError> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections.max(1))
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    /// Wraps an existing SQLx PostgreSQL pool.
    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns a reference to the underlying SQLx pool.
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Checks connectivity by executing a lightweight query.
    pub async fn ping(&self) -> Result<(), SqlxError> {
        sqlx::query("SELECT 1").fetch_one(&self.pool).await?;
        Ok(())
    }

    /// Begins an explicit PostgreSQL transaction.
    pub async fn begin(&self) -> Result<Transaction<'_, Postgres>, SqlxError> {
        Ok(self.pool.begin().await?)
    }

    /// Executes one SQL statement and returns the number of affected rows.
    pub async fn execute(&self, statement: &str) -> Result<u64, SqlxError> {
        let result = sqlx::query(statement).execute(&self.pool).await?;
        Ok(result.rows_affected())
    }

    /// Applies pending SQLx migrations from an application-owned directory.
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

#[cfg(test)]
mod tests {
    use super::PostgresDatabase;

    #[tokio::test]
    async fn connects_to_configured_postgresql_service() {
        let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
            return;
        };
        let database = PostgresDatabase::connect(&database_url, 2)
            .await
            .expect("connect to PostgreSQL test service");
        database.ping().await.expect("ping PostgreSQL");
        let transaction = database
            .begin()
            .await
            .expect("begin PostgreSQL transaction");
        transaction
            .rollback()
            .await
            .expect("roll back PostgreSQL transaction");

        let migrations = tempfile::tempdir().expect("temporary PostgreSQL migrations");
        std::fs::write(
            migrations
                .path()
                .join("1_create_linda_connectivity_probe.sql"),
            "CREATE TABLE IF NOT EXISTS linda_connectivity_probe (id BIGINT PRIMARY KEY);",
        )
        .expect("write PostgreSQL migration");
        database
            .run_migrations(migrations.path())
            .await
            .expect("apply PostgreSQL migration");
        database
            .run_migrations(migrations.path())
            .await
            .expect("reapply PostgreSQL migrations idempotently");
        sqlx::query("SELECT * FROM linda_connectivity_probe LIMIT 0")
            .fetch_all(database.pool())
            .await
            .expect("query migrated PostgreSQL table");
    }
}
