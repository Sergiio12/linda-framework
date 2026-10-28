use crate::{DatabasePoolConfig, SqlDialect, SqlxError};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};
use sqlx::{MySql, Transaction};

/// Managed SQLx MySQL-compatible connection pool.
#[derive(Clone)]
pub struct MySqlDatabase {
    pool: MySqlPool,
}

impl MySqlDatabase {
    /// Connects to a MySQL URL and opens a bounded connection pool.
    ///
    /// Set TLS and other connection options in the URL or supply a configured
    /// SQLx pool through [`MySqlDatabase::from_pool`]. A pool size of zero is
    /// clamped to one connection.
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, SqlxError> {
        let config = DatabasePoolConfig::new(database_url).with_max_connections(max_connections);
        Self::connect_with_config(&config).await
    }

    /// Connects using a full [`DatabasePoolConfig`] (`min_connections`,
    /// `acquire_timeout`, `idle_timeout`, `max_lifetime`, `test_before_acquire`).
    pub async fn connect_with_config(config: &DatabasePoolConfig) -> Result<Self, SqlxError> {
        let max_conns = config.max_connections.max(1);
        let pool = MySqlPoolOptions::new()
            .max_connections(max_conns)
            .min_connections(config.min_connections.min(max_conns))
            .acquire_timeout(config.acquire_timeout)
            .idle_timeout(config.idle_timeout)
            .max_lifetime(config.max_lifetime)
            .test_before_acquire(config.test_before_acquire)
            .connect(&config.url)
            .await?;
        Ok(Self { pool })
    }

    /// Returns [`SqlDialect::MySql`].
    pub const fn dialect(&self) -> SqlDialect {
        SqlDialect::MySql
    }

    /// Wraps an existing SQLx MySQL pool.
    pub fn from_pool(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Returns a reference to the underlying SQLx pool.
    pub fn pool(&self) -> &MySqlPool {
        &self.pool
    }

    /// Checks connectivity by executing a lightweight query.
    pub async fn ping(&self) -> Result<(), SqlxError> {
        sqlx::query("SELECT 1").fetch_one(&self.pool).await?;
        Ok(())
    }

    /// Begins an explicit MySQL transaction.
    pub async fn begin(&self) -> Result<Transaction<'_, MySql>, SqlxError> {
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
    use super::MySqlDatabase;

    #[tokio::test]
    async fn connects_to_configured_mysql_service() {
        let Ok(database_url) = std::env::var("LINDA_TEST_MYSQL_URL") else {
            return;
        };
        let database = MySqlDatabase::connect(&database_url, 2)
            .await
            .expect("connect to MySQL test service");
        database.ping().await.expect("ping MySQL");
        let transaction = database.begin().await.expect("begin MySQL transaction");
        transaction
            .rollback()
            .await
            .expect("roll back MySQL transaction");

        let migrations = tempfile::tempdir().expect("temporary MySQL migrations");
        std::fs::write(
            migrations
                .path()
                .join("1_create_linda_connectivity_probe.sql"),
            "CREATE TABLE IF NOT EXISTS linda_connectivity_probe (id BIGINT PRIMARY KEY);",
        )
        .expect("write MySQL migration");
        database
            .run_migrations(migrations.path())
            .await
            .expect("apply MySQL migration");
        database
            .run_migrations(migrations.path())
            .await
            .expect("reapply MySQL migrations idempotently");
        sqlx::query("SELECT * FROM linda_connectivity_probe LIMIT 0")
            .fetch_all(database.pool())
            .await
            .expect("query migrated MySQL table");
    }
}
