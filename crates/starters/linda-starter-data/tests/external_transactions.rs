//! `#[transactional]` coverage for the external SQLx dashboards.
//!
//! These tests run against real servers when `LINDA_TEST_POSTGRES_URL` or
//! `LINDA_TEST_MYSQL_URL` are set (as the CI workflow does) and no-op
//! otherwise. They verify that the macro commits successful work and rolls
//! back failing work on PostgreSQL and MySQL, not only on SQLite.
#![cfg(any(feature = "postgres", feature = "mysql"))]

fn unique_table_name(prefix: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after Unix epoch")
        .as_nanos();
    format!("{prefix}_{nanos}")
}

#[cfg(feature = "postgres")]
mod postgres {
    use super::unique_table_name;
    use linda_starter_data::{
        Entity, PostgresDatabase, PostgresJsonRepository, Repository, RepositoryError,
    };
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Record {
        id: String,
        label: String,
    }

    impl Entity<String> for Record {
        fn id(&self) -> String {
            self.id.clone()
        }
    }

    struct Records {
        repository: PostgresJsonRepository<Record, String>,
    }

    impl Records {
        #[linda_macros::transactional]
        async fn replace_all(
            &self,
            database: &PostgresDatabase,
            records: Vec<Record>,
        ) -> Result<Vec<Record>, RepositoryError> {
            let ids = records
                .iter()
                .map(|record| record.id.clone())
                .collect::<Vec<_>>();
            self.repository
                .delete_all_by_id_in_transaction(&mut transaction, ids)
                .await?;
            self.repository
                .save_all_in_transaction(&mut transaction, records)
                .await
        }

        #[linda_macros::transactional]
        async fn save_then_fail(
            &self,
            database: &PostgresDatabase,
            record: Record,
        ) -> Result<Record, RepositoryError> {
            let saved = self
                .repository
                .save_in_transaction(&mut transaction, record)
                .await?;
            Err(RepositoryError::Storage(format!(
                "reject record {}",
                saved.id
            )))
        }
    }

    #[tokio::test]
    async fn transactional_methods_commit_and_roll_back() {
        let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
            return;
        };
        let database = PostgresDatabase::connect(&database_url, 3)
            .await
            .expect("connect to PostgreSQL test service");
        let table_name = unique_table_name("linda_tx_postgres");
        let repository = PostgresJsonRepository::<Record, String>::new(
            database.clone(),
            table_name.clone(),
        )
        .await
        .expect("create PostgreSQL JSON repository");
        let records = Records {
            repository: repository.clone(),
        };
        let alpha = Record {
            id: "alpha".to_owned(),
            label: "first".to_owned(),
        };
        let beta = Record {
            id: "beta".to_owned(),
            label: "second".to_owned(),
        };

        assert_eq!(
            records
                .replace_all(&database, vec![alpha.clone()])
                .await
                .expect("commit a transactional batch"),
            vec![alpha.clone()]
        );
        assert_eq!(repository.count().await.expect("count committed records"), 1);

        assert!(matches!(
            records
                .save_then_fail(
                    &database,
                    Record {
                        id: "rejected".to_owned(),
                        label: "rolled back".to_owned(),
                    },
                )
                .await,
            Err(RepositoryError::Storage(_))
        ));
        assert_eq!(
            repository.count().await.expect("count after rollback"),
            1,
            "the failing transactional method must not persist its write"
        );
        assert!(!repository
            .exists_by_id(&"rejected".to_owned())
            .await
            .expect("check rolled-back identifier"));

        assert_eq!(
            records
                .replace_all(&database, vec![alpha.clone(), beta.clone()])
                .await
                .expect("replace the transactional batch"),
            vec![alpha.clone(), beta]
        );
        assert_eq!(
            repository.count().await.expect("count replaced records"),
            2
        );

        assert_eq!(repository.delete_all().await.expect("clear records"), 2);
        drop(repository);
        database
            .execute(&format!("DROP TABLE IF EXISTS \"{table_name}\""))
            .await
            .expect("drop PostgreSQL transaction test table");
    }
}

#[cfg(feature = "mysql")]
mod mysql {
    use super::unique_table_name;
    use linda_starter_data::{
        Entity, MySqlDatabase, MySqlJsonRepository, Repository, RepositoryError,
    };
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Record {
        id: String,
        label: String,
    }

    impl Entity<String> for Record {
        fn id(&self) -> String {
            self.id.clone()
        }
    }

    struct Records {
        repository: MySqlJsonRepository<Record, String>,
    }

    impl Records {
        #[linda_macros::transactional]
        async fn replace_all(
            &self,
            database: &MySqlDatabase,
            records: Vec<Record>,
        ) -> Result<Vec<Record>, RepositoryError> {
            let ids = records
                .iter()
                .map(|record| record.id.clone())
                .collect::<Vec<_>>();
            self.repository
                .delete_all_by_id_in_transaction(&mut transaction, ids)
                .await?;
            self.repository
                .save_all_in_transaction(&mut transaction, records)
                .await
        }

        #[linda_macros::transactional]
        async fn save_then_fail(
            &self,
            database: &MySqlDatabase,
            record: Record,
        ) -> Result<Record, RepositoryError> {
            let saved = self
                .repository
                .save_in_transaction(&mut transaction, record)
                .await?;
            Err(RepositoryError::Storage(format!(
                "reject record {}",
                saved.id
            )))
        }
    }

    #[tokio::test]
    async fn transactional_methods_commit_and_roll_back() {
        let Ok(database_url) = std::env::var("LINDA_TEST_MYSQL_URL") else {
            return;
        };
        let database = MySqlDatabase::connect(&database_url, 3)
            .await
            .expect("connect to MySQL test service");
        let table_name = unique_table_name("linda_tx_mysql");
        let repository = MySqlJsonRepository::<Record, String>::new(
            database.clone(),
            table_name.clone(),
        )
        .await
        .expect("create MySQL JSON repository");
        let records = Records {
            repository: repository.clone(),
        };
        let alpha = Record {
            id: "alpha".to_owned(),
            label: "first".to_owned(),
        };
        let beta = Record {
            id: "beta".to_owned(),
            label: "second".to_owned(),
        };

        assert_eq!(
            records
                .replace_all(&database, vec![alpha.clone()])
                .await
                .expect("commit a transactional batch"),
            vec![alpha.clone()]
        );
        assert_eq!(repository.count().await.expect("count committed records"), 1);

        assert!(matches!(
            records
                .save_then_fail(
                    &database,
                    Record {
                        id: "rejected".to_owned(),
                        label: "rolled back".to_owned(),
                    },
                )
                .await,
            Err(RepositoryError::Storage(_))
        ));
        assert_eq!(
            repository.count().await.expect("count after rollback"),
            1,
            "the failing transactional method must not persist its write"
        );
        assert!(!repository
            .exists_by_id(&"rejected".to_owned())
            .await
            .expect("check rolled-back identifier"));

        assert_eq!(
            records
                .replace_all(&database, vec![alpha.clone(), beta.clone()])
                .await
                .expect("replace the transactional batch"),
            vec![alpha.clone(), beta]
        );
        assert_eq!(
            repository.count().await.expect("count replaced records"),
            2
        );

        assert_eq!(repository.delete_all().await.expect("clear records"), 2);
        drop(repository);
        database
            .execute(&format!("DROP TABLE IF EXISTS `{table_name}`"))
            .await
            .expect("drop MySQL transaction test table");
    }
}
