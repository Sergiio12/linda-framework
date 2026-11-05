use crate::HealthCheck;
use async_trait::async_trait;
use linda_starter_data::OracleDatabase;

/// Actuator health indicator for an [`OracleDatabase`] connection pool.
#[derive(Clone)]
pub struct OracleHealthCheck {
    database: OracleDatabase,
    name: &'static str,
}

impl OracleHealthCheck {
    /// Creates an Oracle Database health indicator named `oracle`.
    pub fn new(database: OracleDatabase) -> Self {
        Self {
            database,
            name: "oracle",
        }
    }

    /// Sets a custom component name when monitoring multiple databases.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
}

#[async_trait]
impl HealthCheck for OracleHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        self.database
            .ping()
            .await
            .map_err(|_| "Oracle database is unavailable".to_owned())
    }
}
