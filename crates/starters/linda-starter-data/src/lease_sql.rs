//! 6-engine Distributed Lease, Leader Election & Monotonic Fencing-Token SQL Catalog
//! (`linda_starter_data::lease_sql`).
//!
//! Coordinates cluster-wide singleton workers, cron leaders, and distributed sagas
//! across SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server, and Oracle Database
//! using atomic compare-and-set `UPDATE`s with monotonic `fencing_token = fencing_token + 1`
//! to prevent split-brain zombies (Kleppmann fencing pattern).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing cluster-wide distributed leases & fencing tokens.
pub const DEFAULT_DISTRIBUTED_LEASES_TABLE: &str = "linda_distributed_leases";

/// 6-engine SQL catalog for leader election and fencing-token leases.
pub struct DistributedLeaseSqlCatalog;

impl DistributedLeaseSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"lease_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"owner_id\" TEXT NOT NULL, \
                 \"fencing_token\" INTEGER NOT NULL DEFAULT 1, \
                 \"acquired_at_millis\" INTEGER NOT NULL, \
                 \"expires_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"lease_key\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"owner_id\" VARCHAR(128) NOT NULL, \
                 \"fencing_token\" BIGINT NOT NULL DEFAULT 1, \
                 \"acquired_at_millis\" BIGINT NOT NULL, \
                 \"expires_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `lease_key` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `owner_id` VARCHAR(128) NOT NULL, \
                 `fencing_token` BIGINT NOT NULL DEFAULT 1, \
                 `acquired_at_millis` BIGINT NOT NULL, \
                 `expires_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [lease_key] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [owner_id] NVARCHAR(128) NOT NULL, \
                 [fencing_token] BIGINT NOT NULL DEFAULT 1, \
                 [acquired_at_millis] BIGINT NOT NULL, \
                 [expires_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"lease_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"owner_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"fencing_token\" NUMBER(19) DEFAULT 1 NOT NULL, \
                 \"acquired_at_millis\" NUMBER(19) NOT NULL, \
                 \"expires_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Seeds or refreshes a lease row via dialect-native `UPSERT` (`fencing_token = 1`).
    pub fn seed_lease_row_sql(
        dialect: SqlDialect,
        table_name: &str,
        lease_key: &str,
        owner_id: &str,
        now_millis: i64,
        expires_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "lease_key")
            .value("lease_key", lease_key)
            .value("owner_id", owner_id)
            .value("fencing_token", SqlValue::Int64(1))
            .value("acquired_at_millis", SqlValue::Int64(now_millis))
            .value("expires_at_millis", SqlValue::Int64(expires_at_millis))
            .build()
    }

    /// Atomic compare-and-set lease takeover or renewal: succeeds (`rows_affected == 1`)
    /// ONLY if `lease_key` is currently owned by `owner_id` OR its `expires_at_millis <= now_millis`,
    /// atomically incrementing `fencing_token = fencing_token + 1`.
    pub fn try_acquire_or_renew_sql(
        dialect: SqlDialect,
        table_name: &str,
        lease_key: &str,
        owner_id: &str,
        now_millis: i64,
        new_expires_at_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_key = dialect.quote_identifier("lease_key")?;
        let q_owner = dialect.quote_identifier("owner_id")?;
        let q_fence = dialect.quote_identifier("fencing_token")?;
        let q_acq = dialect.quote_identifier("acquired_at_millis")?;
        let q_exp = dialect.quote_identifier("expires_at_millis")?;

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
                 SET {q_owner} = {p1}, {q_fence} = {q_fence} + 1, {q_acq} = {p2}, {q_exp} = {p3} \
                 WHERE {q_key} = {p4} AND ({q_owner} = {p5} OR {q_exp} <= {p6})"
            ),
            params: vec![
                SqlValue::from(owner_id),
                SqlValue::Int64(now_millis),
                SqlValue::Int64(new_expires_at_millis),
                SqlValue::from(lease_key),
                SqlValue::from(owner_id),
                SqlValue::Int64(now_millis),
            ],
        })
    }

    /// Owner-guarded lease release (`DELETE ... WHERE lease_key = ? AND owner_id = ?`).
    pub fn release_lease_sql(
        dialect: SqlDialect,
        table_name: &str,
        lease_key: &str,
        owner_id: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_key = dialect.quote_identifier("lease_key")?;
        let q_owner = dialect.quote_identifier("owner_id")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        Ok(BuiltQuery {
            dialect,
            sql: format!("DELETE FROM {q_table} WHERE {q_key} = {p1} AND {q_owner} = {p2}"),
            params: vec![SqlValue::from(lease_key), SqlValue::from(owner_id)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_distributed_lease_ddl_fencing_cas_and_release_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = DistributedLeaseSqlCatalog::create_table_ddl(
                dialect,
                DEFAULT_DISTRIBUTED_LEASES_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("fencing_token"), "{dialect:?}: {ddl}");

            let seed = DistributedLeaseSqlCatalog::seed_lease_row_sql(
                dialect,
                DEFAULT_DISTRIBUTED_LEASES_TABLE,
                "cron:daily-settlement",
                "node-win10-01",
                1_760_000_000_000,
                1_760_000_030_000,
            )
            .expect("valid seed upsert");
            assert!(seed.params.len() >= 5);

            let cas = DistributedLeaseSqlCatalog::try_acquire_or_renew_sql(
                dialect,
                DEFAULT_DISTRIBUTED_LEASES_TABLE,
                "cron:daily-settlement",
                "node-win10-01",
                1_760_000_010_000,
                1_760_000_040_000,
            )
            .expect("valid cas");
            assert!(cas.sql.contains("+ 1"), "{}", cas.sql);
            assert_eq!(cas.params.len(), 6);

            let rel = DistributedLeaseSqlCatalog::release_lease_sql(
                dialect,
                DEFAULT_DISTRIBUTED_LEASES_TABLE,
                "cron:daily-settlement",
                "node-win10-01",
            )
            .expect("valid release");
            assert_eq!(rel.params.len(), 2);
        }
    }
}
