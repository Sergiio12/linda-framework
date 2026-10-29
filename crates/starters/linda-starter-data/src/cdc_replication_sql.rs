//! 6-engine Change Data Capture (CDC) Watermarks & Engine LSN / GTID / SCN SQL Catalog
//! (`linda_starter_data::cdc_replication_sql`).
//!
//! Enables reliable, resumable Change Data Capture (CDC) & event-stream tailing across
//! SQLite (`PRAGMA data_version`), PostgreSQL (`pg_current_wal_lsn()`), MySQL (`gtid_executed`),
//! MariaDB (`gtid_current_pos`), Microsoft SQL Server (`CHANGE_TRACKING_CURRENT_VERSION()`),
//! and Oracle Database (`V$DATABASE.CURRENT_SCN`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing durable consumer CDC high-watermarks.
pub const DEFAULT_CDC_WATERMARKS_TABLE: &str = "linda_cdc_watermarks";

/// 6-engine SQL catalog for CDC consumer watermarks & native engine LSN/GTID/SCN probes.
pub struct CdcReplicationSqlCatalog;

impl CdcReplicationSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for CDC consumer offset watermarks across all 6 engines.
    pub fn create_watermark_table_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"slot_name\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"source_table\" TEXT NOT NULL, \
                 \"last_lsn_or_scn\" TEXT NOT NULL, \
                 \"updated_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"slot_name\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(64) NOT NULL, \
                 \"source_table\" VARCHAR(128) NOT NULL, \
                 \"last_lsn_or_scn\" VARCHAR(256) NOT NULL, \
                 \"updated_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `slot_name` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `source_table` VARCHAR(128) NOT NULL, \
                 `last_lsn_or_scn` VARCHAR(255) NOT NULL, \
                 `updated_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [slot_name] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(64) NOT NULL, \
                 [source_table] NVARCHAR(128) NOT NULL, \
                 [last_lsn_or_scn] NVARCHAR(256) NOT NULL, \
                 [updated_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"slot_name\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"source_table\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"last_lsn_or_scn\" VARCHAR2(256 CHAR) NOT NULL, \
                 \"updated_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Dialect-native `UPSERT` (`ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE INTO`) checkpointing a CDC watermark.
    pub fn upsert_watermark_sql(
        dialect: SqlDialect,
        table_name: &str,
        slot_name: &str,
        tenant_id: &str,
        source_table: &str,
        last_lsn_or_scn: &str,
        updated_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "slot_name")
            .value("slot_name", slot_name)
            .value("tenant_id", tenant_id)
            .value("source_table", source_table)
            .value("last_lsn_or_scn", last_lsn_or_scn)
            .value("updated_at_millis", SqlValue::Int64(updated_at_millis))
            .build()
    }

    /// Returns the dialect-native SQL query reading the database's current WAL LSN, Binlog GTID,
    /// Change Tracking version, or System Change Number (`SCN`).
    #[must_use]
    pub const fn current_engine_position_sql(dialect: SqlDialect) -> &'static str {
        match dialect {
            SqlDialect::Sqlite => "PRAGMA data_version",
            SqlDialect::Postgres => "SELECT CAST(pg_current_wal_lsn() AS TEXT) AS current_position",
            SqlDialect::MySql => "SELECT @@GLOBAL.gtid_executed AS current_position",
            SqlDialect::MariaDb => "SELECT @@GLOBAL.gtid_current_pos AS current_position",
            SqlDialect::Mssql => {
                "SELECT CONVERT(NVARCHAR(64), COALESCE(CHANGE_TRACKING_CURRENT_VERSION(), 0)) AS current_position"
            }
            SqlDialect::Oracle => "SELECT TO_CHAR(CURRENT_SCN) AS current_position FROM V$DATABASE",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_cdc_watermark_ddl_upsert_and_engine_lsn_gtid_scn_queries_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = CdcReplicationSqlCatalog::create_watermark_table_ddl(
                dialect,
                DEFAULT_CDC_WATERMARKS_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("last_lsn_or_scn"), "{dialect:?}: {ddl}");

            let ups = CdcReplicationSqlCatalog::upsert_watermark_sql(
                dialect,
                DEFAULT_CDC_WATERMARKS_TABLE,
                "orders-cdc-slot",
                "acme",
                "orders",
                "0/16B3748",
                1_760_000_000_000,
            )
            .expect("valid upsert");
            assert_eq!(ups.params.len(), 5);

            let pos_sql = CdcReplicationSqlCatalog::current_engine_position_sql(dialect);
            assert!(!pos_sql.is_empty());
        }
    }
}
