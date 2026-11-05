//! 6-engine multi-tenant quota ledger & atomic hard-cap consumption SQL catalog
//! (`linda_starter_data::quota_sql`).
//!
//! Covers SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and
//! Oracle Database with parameterized DDL, initial window provisioning, and
//! cluster-safe compare-and-increment SQL (`WHERE consumed_units + delta <= hard_limit_units`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// Default SQL table storing per-tenant window quota counters.
pub const DEFAULT_TENANT_QUOTAS_TABLE: &str = "linda_tenant_quotas";

/// 6-engine SQL catalog for multi-tenant usage metering and hard quota enforcement.
pub struct TenantQuotaSqlCatalog;

impl TenantQuotaSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"tenant_id\" TEXT NOT NULL, \
                 \"metric_key\" TEXT NOT NULL, \
                 \"window_start_secs\" INTEGER NOT NULL, \
                 \"consumed_units\" INTEGER NOT NULL DEFAULT 0, \
                 \"hard_limit_units\" INTEGER NOT NULL, \
                 \"updated_at_millis\" INTEGER NOT NULL, \
                 PRIMARY KEY (\"tenant_id\", \"metric_key\", \"window_start_secs\"))"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"tenant_id\" VARCHAR(64) NOT NULL, \
                 \"metric_key\" VARCHAR(64) NOT NULL, \
                 \"window_start_secs\" BIGINT NOT NULL, \
                 \"consumed_units\" BIGINT NOT NULL DEFAULT 0, \
                 \"hard_limit_units\" BIGINT NOT NULL, \
                 \"updated_at_millis\" BIGINT NOT NULL, \
                 PRIMARY KEY (\"tenant_id\", \"metric_key\", \"window_start_secs\"))"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `metric_key` VARCHAR(64) NOT NULL, \
                 `window_start_secs` BIGINT NOT NULL, \
                 `consumed_units` BIGINT NOT NULL DEFAULT 0, \
                 `hard_limit_units` BIGINT NOT NULL, \
                 `updated_at_millis` BIGINT NOT NULL, \
                 PRIMARY KEY (`tenant_id`, `metric_key`, `window_start_secs`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [tenant_id] NVARCHAR(64) NOT NULL, \
                 [metric_key] NVARCHAR(64) NOT NULL, \
                 [window_start_secs] BIGINT NOT NULL, \
                 [consumed_units] BIGINT NOT NULL DEFAULT 0, \
                 [hard_limit_units] BIGINT NOT NULL, \
                 [updated_at_millis] BIGINT NOT NULL, \
                 CONSTRAINT [pk_{table_name}] PRIMARY KEY ([tenant_id], [metric_key], [window_start_secs]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"metric_key\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"window_start_secs\" NUMBER(19) NOT NULL, \
                 \"consumed_units\" NUMBER(19) DEFAULT 0 NOT NULL, \
                 \"hard_limit_units\" NUMBER(19) NOT NULL, \
                 \"updated_at_millis\" NUMBER(19) NOT NULL, \
                 CONSTRAINT \"pk_{table_name}\" PRIMARY KEY (\"tenant_id\", \"metric_key\", \"window_start_secs\"))"
            ),
        };
        Ok(ddl)
    }

    /// Atomic cluster-safe quota increment (`rows_affected == 1` iff `consumed_units + delta <= hard_limit_units`).
    pub fn atomic_consume_within_limit_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        metric_key: &str,
        window_start_secs: i64,
        delta: i64,
        updated_at_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_consumed = dialect.quote_identifier("consumed_units")?;
        let q_limit = dialect.quote_identifier("hard_limit_units")?;
        let q_updated = dialect.quote_identifier("updated_at_millis")?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_metric = dialect.quote_identifier("metric_key")?;
        let q_win = dialect.quote_identifier("window_start_secs")?;

        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);
        let p6 = dialect.placeholder(6);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} \
                 SET {q_consumed} = {q_consumed} + {p1}, {q_updated} = {p2} \
                 WHERE {q_tenant} = {p3} AND {q_metric} = {p4} AND {q_win} = {p5} \
                 AND ({q_consumed} + {p6}) <= {q_limit}"
            ),
            params: vec![
                SqlValue::Int64(delta),
                SqlValue::Int64(updated_at_millis),
                SqlValue::from(tenant_id),
                SqlValue::from(metric_key),
                SqlValue::Int64(window_start_secs),
                SqlValue::Int64(delta),
            ],
        })
    }

    /// Selects all quota metrics for `tenant_id` in `window_start_secs`.
    pub fn select_tenant_usage_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        window_start_secs: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_win = dialect.quote_identifier("window_start_secs")?;
        let q_metric = dialect.quote_identifier("metric_key")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT * FROM {q_table} WHERE {q_tenant} = {p1} AND {q_win} = {p2} ORDER BY {q_metric} ASC"
            ),
            params: vec![SqlValue::from(tenant_id), SqlValue::Int64(window_start_secs)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_tenant_quota_ddl_atomic_consume_and_lookup_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = TenantQuotaSqlCatalog::create_table_ddl(dialect, DEFAULT_TENANT_QUOTAS_TABLE)
                .expect("valid ddl");
            assert!(ddl.contains("consumed_units"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("hard_limit_units"), "{dialect:?}: {ddl}");

            let consume = TenantQuotaSqlCatalog::atomic_consume_within_limit_sql(
                dialect,
                DEFAULT_TENANT_QUOTAS_TABLE,
                "acme",
                "api_requests",
                3_600,
                5,
                1_700_000_000_000,
            )
            .expect("valid consume sql");
            assert_eq!(consume.params.len(), 6);
            assert!(consume.sql.contains("<="));

            let usage = TenantQuotaSqlCatalog::select_tenant_usage_sql(
                dialect,
                DEFAULT_TENANT_QUOTAS_TABLE,
                "acme",
                3_600,
            )
            .expect("valid select");
            assert_eq!(usage.params.len(), 2);
            assert!(usage.sql.contains("ORDER BY"));
        }
        assert!(TenantQuotaSqlCatalog::create_table_ddl(SqlDialect::Postgres, "bad;drop").is_err());
    }
}
