use crate::HealthCheck;
use async_trait::async_trait;
use linda_starter_data::SqliteDatabase;

/// SQLx health indicator for a SQLite database pool.
#[derive(Clone)]
pub struct SqliteHealthCheck {
    database: SqliteDatabase,
    name: &'static str,
}

impl SqliteHealthCheck {
    /// Creates a SQLite health indicator named `sqlite`.
    pub fn new(database: SqliteDatabase) -> Self {
        Self {
            database,
            name: "sqlite",
        }
    }

    /// Sets a distinct component name, useful when probing multiple databases.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
}

#[async_trait]
impl HealthCheck for SqliteHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        self.database
            .ping()
            .await
            .map_err(|_| "SQLite database is unavailable".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::SqliteHealthCheck;
    use crate::{HealthRegistry, HealthStatus};
    use linda_starter_data::SqliteDatabase;

    #[tokio::test]
    async fn reports_an_open_sqlite_database_as_up() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");
        let registry = HealthRegistry::new();
        registry
            .register(SqliteHealthCheck::new(database))
            .expect("register SQLite health check");

        let report = registry.report().await;

        assert_eq!(report.status, HealthStatus::Up);
        assert_eq!(report.components["sqlite"].status, HealthStatus::Up);
    }

    #[tokio::test]
    async fn reports_a_closed_sqlite_database_with_a_safe_detail() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");
        let registry = HealthRegistry::new();
        registry
            .register(SqliteHealthCheck::new(database.clone()))
            .expect("register SQLite health check");
        database.close().await;

        let report = registry.report().await;

        assert_eq!(report.status, HealthStatus::Down);
        assert_eq!(
            report.components["sqlite"].details.as_deref(),
            Some("SQLite database is unavailable")
        );
    }
}
