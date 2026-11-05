use crate::HealthCheck;
use async_trait::async_trait;
use linda_starter_data::MariaDbDatabase;

/// Actuator health indicator for a [`MariaDbDatabase`] connection pool.
#[derive(Clone)]
pub struct MariaDbHealthCheck {
    database: MariaDbDatabase,
    name: &'static str,
}

impl MariaDbHealthCheck {
    /// Creates a MariaDB health indicator named `mariadb`.
    pub fn new(database: MariaDbDatabase) -> Self {
        Self {
            database,
            name: "mariadb",
        }
    }

    /// Sets a custom component name when monitoring multiple databases.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
}

#[async_trait]
impl HealthCheck for MariaDbHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        self.database
            .ping()
            .await
            .map_err(|_| "MariaDB database is unavailable".to_owned())
    }
}
