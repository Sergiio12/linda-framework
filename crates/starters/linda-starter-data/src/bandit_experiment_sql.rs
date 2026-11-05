//! 6-Engine Multi-Armed Bandit (`MAB`) Posterior & Experiment Arm SQL Catalog (`bandit_experiment_sql`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing conjugate Beta(`alpha`, `beta`) arm posteriors & routing targets.
pub const DEFAULT_BANDIT_ARMS_TABLE: &str = "linda_bandit_arms";

/// Persistent posterior record for one candidate Multi-Armed Bandit arm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BanditArmPosteriorRecord {
    pub arm_key: String,
    pub experiment_id: String,
    pub route_target: String,
    pub alpha_milli: i64,
    pub beta_milli: i64,
    pub total_pulls: i64,
    pub ewma_latency_us: i64,
    pub updated_at_secs: i64,
}

/// Multi-engine SQL catalog for persisting Thompson Sampling / UCB1 bandit posteriors across restarts.
pub struct BanditArmSqlCatalog;

impl BanditArmSqlCatalog {
    /// Generates idempotent 6-engine DDL for `linda_bandit_arms`.
    pub fn create_bandit_arms_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"arm_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"experiment_id\" TEXT NOT NULL, \
                 \"route_target\" TEXT NOT NULL, \
                 \"alpha_milli\" INTEGER NOT NULL, \
                 \"beta_milli\" INTEGER NOT NULL, \
                 \"total_pulls\" INTEGER NOT NULL, \
                 \"ewma_latency_us\" INTEGER NOT NULL, \
                 \"updated_at_secs\" INTEGER NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_exp\" \
                 ON {q_table} (\"experiment_id\", \"updated_at_secs\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"arm_key\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"experiment_id\" VARCHAR(96) NOT NULL, \
                 \"route_target\" VARCHAR(512) NOT NULL, \
                 \"alpha_milli\" BIGINT NOT NULL, \
                 \"beta_milli\" BIGINT NOT NULL, \
                 \"total_pulls\" BIGINT NOT NULL, \
                 \"ewma_latency_us\" BIGINT NOT NULL, \
                 \"updated_at_secs\" BIGINT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_exp\" \
                 ON {q_table} (\"experiment_id\", \"updated_at_secs\") \
                 INCLUDE (\"alpha_milli\", \"beta_milli\", \"route_target\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `arm_key` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `experiment_id` VARCHAR(96) NOT NULL, \
                 `route_target` VARCHAR(512) NOT NULL, \
                 `alpha_milli` BIGINT NOT NULL, \
                 `beta_milli` BIGINT NOT NULL, \
                 `total_pulls` BIGINT NOT NULL, \
                 `ewma_latency_us` BIGINT NOT NULL, \
                 `updated_at_secs` BIGINT NOT NULL, \
                 INDEX `idx_{table_name}_exp` (`experiment_id`, `updated_at_secs`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [arm_key] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [experiment_id] NVARCHAR(96) NOT NULL, \
                 [route_target] NVARCHAR(512) NOT NULL, \
                 [alpha_milli] BIGINT NOT NULL, \
                 [beta_milli] BIGINT NOT NULL, \
                 [total_pulls] BIGINT NOT NULL, \
                 [ewma_latency_us] BIGINT NOT NULL, \
                 [updated_at_secs] BIGINT NOT NULL, \
                 INDEX [idx_{table_name}_exp] NONCLUSTERED ([experiment_id], [updated_at_secs]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"arm_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"experiment_id\" VARCHAR2(96 CHAR) NOT NULL, \
                 \"route_target\" VARCHAR2(512 CHAR) NOT NULL, \
                 \"alpha_milli\" NUMBER(19) NOT NULL, \
                 \"beta_milli\" NUMBER(19) NOT NULL, \
                 \"total_pulls\" NUMBER(19) NOT NULL, \
                 \"ewma_latency_us\" NUMBER(19) NOT NULL, \
                 \"updated_at_secs\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` persisting an arm's updated Beta posterior.
    pub fn upsert_bandit_arm_posterior_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &BanditArmPosteriorRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "arm_key")
            .value("arm_key", record.arm_key.clone())
            .value("experiment_id", record.experiment_id.clone())
            .value("route_target", record.route_target.clone())
            .value("alpha_milli", record.alpha_milli)
            .value("beta_milli", record.beta_milli)
            .value("total_pulls", record.total_pulls)
            .value("ewma_latency_us", record.ewma_latency_us)
            .value("updated_at_secs", record.updated_at_secs)
            .build()
    }

    /// Selects all arms belonging to `experiment_id` ordered deterministically for router hydration.
    pub fn select_active_bandit_arms_query(
        dialect: SqlDialect,
        table_name: &str,
        experiment_id: &str,
        limit: u32,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let trimmed_exp = experiment_id.trim();
        if trimmed_exp.is_empty() || limit == 0 || limit > 1_000 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: trimmed_exp.to_owned(),
                reason: "non-empty experiment_id and limit in 1..=1000",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_arm = dialect.quote_identifier("arm_key")?;
        let q_exp = dialect.quote_identifier("experiment_id")?;
        let q_target = dialect.quote_identifier("route_target")?;
        let q_alpha = dialect.quote_identifier("alpha_milli")?;
        let q_beta = dialect.quote_identifier("beta_milli")?;
        let q_pulls = dialect.quote_identifier("total_pulls")?;
        let q_lat = dialect.quote_identifier("ewma_latency_us")?;
        let p1 = dialect.placeholder(1);

        let limit_tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };

        let sql = format!(
            "SELECT {q_arm}, {q_target}, {q_alpha}, {q_beta}, {q_pulls}, {q_lat} \
             FROM {q_table} \
             WHERE {q_exp} = {p1} \
             ORDER BY {q_arm} ASC \
             {limit_tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(trimmed_exp.to_owned())],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_DIALECTS: [SqlDialect; 6] = [
        SqlDialect::Sqlite,
        SqlDialect::Postgres,
        SqlDialect::MySql,
        SqlDialect::MariaDb,
        SqlDialect::Mssql,
        SqlDialect::Oracle,
    ];

    #[test]
    fn creates_bandit_arms_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl =
                BanditArmSqlCatalog::create_bandit_arms_ddl(dialect, DEFAULT_BANDIT_ARMS_TABLE)
                    .expect("valid bandit arms ddl");
            assert!(ddl.contains("linda_bandit_arms"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("alpha_milli"), "{dialect:?}: {ddl}");
        }
        assert!(BanditArmSqlCatalog::create_bandit_arms_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_bandit_posterior_upsert_across_all_six_dialects() {
        let rec = BanditArmPosteriorRecord {
            arm_key: "checkout:primary-v1".to_owned(),
            experiment_id: "checkout-canary".to_owned(),
            route_target: "http://orders-v1.internal:8080".to_owned(),
            alpha_milli: 84_500,
            beta_milli: 2_100,
            total_pulls: 90,
            ewma_latency_us: 11_400,
            updated_at_secs: 1_793_290_000,
        };
        for dialect in ALL_DIALECTS {
            let q = BanditArmSqlCatalog::upsert_bandit_arm_posterior_query(
                dialect,
                DEFAULT_BANDIT_ARMS_TABLE,
                &rec,
            )
            .expect("upsert");
            assert_eq!(q.params.len(), 8);
        }
    }

    #[test]
    fn selects_active_experiment_arms_across_all_six_engines_and_validates_inputs() {
        for dialect in ALL_DIALECTS {
            let q = BanditArmSqlCatalog::select_active_bandit_arms_query(
                dialect,
                DEFAULT_BANDIT_ARMS_TABLE,
                "checkout-canary",
                32,
            )
            .expect("select arms");
            assert!(q.sql.contains("ORDER BY"), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 1);
        }
        assert!(BanditArmSqlCatalog::select_active_bandit_arms_query(
            SqlDialect::Oracle,
            DEFAULT_BANDIT_ARMS_TABLE,
            "",
            32,
        )
        .is_err());
        assert!(BanditArmSqlCatalog::select_active_bandit_arms_query(
            SqlDialect::Mssql,
            DEFAULT_BANDIT_ARMS_TABLE,
            "exp",
            0,
        )
        .is_err());
    }
}
