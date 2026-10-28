use crate::HealthCheck;
use async_trait::async_trait;
use linda_starter_data::MssqlDatabase;

/// Actuator health indicator for a [`MssqlDatabase`] connection pool.
#[derive(Clone)]
pub struct MssqlHealthCheck {
    database: MssqlDatabase,
    name: &'static str,
}

impl MssqlHealthCheck {
    /// Creates a Microsoft SQL Server health indicator named `mssql`.
    pub fn new(database: MssqlDatabase) -> Self {
        Self {
            database,
            name: "mssql",
        }
    }

    /// Sets a custom component name when monitoring multiple databases.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
}

#[async_trait]
impl HealthCheck for MssqlHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        self.database
            .ping()
            .await
            .map_err(|_| "Microsoft SQL Server database is unavailable".to_owned())
    }
}
