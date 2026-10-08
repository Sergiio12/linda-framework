use crate::HealthCheck;
use async_trait::async_trait;
use linda_starter_data::PostgresDatabase;

/// SQLx health indicator for a PostgreSQL database pool.
#[derive(Clone)]
pub struct PostgresHealthCheck {
    database: PostgresDatabase,
    name: &'static str,
}

impl PostgresHealthCheck {
    /// Creates a PostgreSQL health indicator named `postgres`.
    pub fn new(database: PostgresDatabase) -> Self {
        Self {
            database,
            name: "postgres",
        }
    }

    /// Sets a distinct component name, useful when probing multiple databases.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
}

#[async_trait]
impl HealthCheck for PostgresHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        self.database
            .ping()
            .await
            .map_err(|_| "PostgreSQL database is unavailable".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::PostgresHealthCheck;
    use crate::HealthCheck;
    use linda_starter_data::PostgresDatabase;

    #[tokio::test]
    async fn checks_a_configured_postgresql_service() {
        let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
            return;
        };
        let database = PostgresDatabase::connect(&database_url, 2)
            .await
            .expect("connect to PostgreSQL test service");
        let check = PostgresHealthCheck::new(database);
        assert_eq!(check.name(), "postgres");
        check.check().await.expect("PostgreSQL health check");
    }
}
