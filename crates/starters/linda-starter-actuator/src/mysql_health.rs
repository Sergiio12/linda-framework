use crate::HealthCheck;
use async_trait::async_trait;
use linda_starter_data::MySqlDatabase;

/// SQLx health indicator for a MySQL-compatible database pool.
#[derive(Clone)]
pub struct MySqlHealthCheck {
    database: MySqlDatabase,
    name: &'static str,
}

impl MySqlHealthCheck {
    /// Creates a MySQL health indicator named `mysql`.
    pub fn new(database: MySqlDatabase) -> Self {
        Self {
            database,
            name: "mysql",
        }
    }

    /// Sets a distinct component name, useful when probing multiple databases.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
}

#[async_trait]
impl HealthCheck for MySqlHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        self.database
            .ping()
            .await
            .map_err(|_| "MySQL database is unavailable".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::MySqlHealthCheck;
    use crate::HealthCheck;
    use linda_starter_data::MySqlDatabase;

    #[tokio::test]
    async fn checks_a_configured_mysql_service() {
        let Ok(database_url) = std::env::var("LINDA_TEST_MYSQL_URL") else {
            return;
        };
        let database = MySqlDatabase::connect(&database_url, 2)
            .await
            .expect("connect to MySQL test service");
        let check = MySqlHealthCheck::new(database);
        assert_eq!(check.name(), "mysql");
        check.check().await.expect("MySQL health check");
    }
}
