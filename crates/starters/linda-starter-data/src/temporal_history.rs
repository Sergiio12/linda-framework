//! 6-engine temporal / point-in-time (`AS OF`) entity history SQL catalog
//! (`linda_starter_data::temporal_history`).
//!
//! Enables regulatory point-in-time reconstruction across all 6 supported SQL
//! engines (`SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, and `Oracle`)
//! without requiring proprietary `SYSTEM_VERSIONING` database licenses.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing point-in-time temporal entity snapshots.
pub const DEFAULT_ENTITY_HISTORY_TABLE: &str = "linda_entity_history";

/// 6-engine SQL catalog for temporal (`AS OF`) entity history tracking.
pub struct TemporalHistoryCatalog;

impl TemporalHistoryCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"entity_type\" TEXT NOT NULL, \
                 \"entity_id\" TEXT NOT NULL, \
                 \"valid_from_millis\" INTEGER NOT NULL, \
                 \"valid_to_millis\" INTEGER, \
                 \"operation\" TEXT NOT NULL, \
                 \"changed_by\" TEXT, \
                 \"snapshot_json\" TEXT NOT NULL, \
                 PRIMARY KEY (\"entity_type\", \"entity_id\", \"valid_from_millis\"))"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"entity_type\" VARCHAR(128) NOT NULL, \
                 \"entity_id\" VARCHAR(128) NOT NULL, \
                 \"valid_from_millis\" BIGINT NOT NULL, \
                 \"valid_to_millis\" BIGINT, \
                 \"operation\" VARCHAR(32) NOT NULL, \
                 \"changed_by\" VARCHAR(128), \
                 \"snapshot_json\" JSONB NOT NULL, \
                 PRIMARY KEY (\"entity_type\", \"entity_id\", \"valid_from_millis\"))"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `entity_type` VARCHAR(128) NOT NULL, \
                 `entity_id` VARCHAR(128) NOT NULL, \
                 `valid_from_millis` BIGINT NOT NULL, \
                 `valid_to_millis` BIGINT NULL, \
                 `operation` VARCHAR(32) NOT NULL, \
                 `changed_by` VARCHAR(128) NULL, \
                 `snapshot_json` JSON NOT NULL, \
                 PRIMARY KEY (`entity_type`, `entity_id`, `valid_from_millis`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [entity_type] NVARCHAR(128) NOT NULL, \
                 [entity_id] NVARCHAR(128) NOT NULL, \
                 [valid_from_millis] BIGINT NOT NULL, \
                 [valid_to_millis] BIGINT NULL, \
                 [operation] NVARCHAR(32) NOT NULL, \
                 [changed_by] NVARCHAR(128) NULL, \
                 [snapshot_json] NVARCHAR(MAX) NOT NULL, \
                 CONSTRAINT [PK_{table_name}] PRIMARY KEY ([entity_type], [entity_id], [valid_from_millis]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"entity_type\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"entity_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"valid_from_millis\" NUMBER(19) NOT NULL, \
                 \"valid_to_millis\" NUMBER(19), \
                 \"operation\" VARCHAR2(32 CHAR) NOT NULL, \
                 \"changed_by\" VARCHAR2(128 CHAR), \
                 \"snapshot_json\" CLOB NOT NULL, \
                 CONSTRAINT \"PK_{table_name}\" PRIMARY KEY (\"entity_type\", \"entity_id\", \"valid_from_millis\"))"
            ),
        };
        Ok(ddl)
    }

    /// Closes the currently open validity interval (`valid_to_millis IS NULL`) for `(entity_type, entity_id)`.
    pub fn close_open_version_sql(
        dialect: SqlDialect,
        table_name: &str,
        entity_type: &str,
        entity_id: &str,
        valid_to_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_etype = dialect.quote_identifier("entity_type")?;
        let q_eid = dialect.quote_identifier("entity_id")?;
        let q_vto = dialect.quote_identifier("valid_to_millis")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_vto} = {p1} \
                 WHERE {q_etype} = {p2} AND {q_eid} = {p3} AND {q_vto} IS NULL"
            ),
            params: vec![
                SqlValue::Int64(valid_to_millis),
                SqlValue::from(entity_type),
                SqlValue::from(entity_id),
            ],
        })
    }

    /// Appends a new open-ended temporal snapshot (`valid_to_millis = NULL`).
    #[allow(clippy::too_many_arguments)]
    pub fn append_snapshot_sql(
        dialect: SqlDialect,
        table_name: &str,
        entity_type: &str,
        entity_id: &str,
        valid_from_millis: i64,
        operation: &str,
        changed_by: Option<&str>,
        snapshot_json: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "entity_type",
                "entity_id",
                "valid_from_millis",
                "valid_to_millis",
                "operation",
                "changed_by",
                "snapshot_json",
            ])
            .row([
                SqlValue::from(entity_type),
                SqlValue::from(entity_id),
                SqlValue::Int64(valid_from_millis),
                SqlValue::Null,
                SqlValue::from(operation),
                changed_by.map_or(SqlValue::Null, SqlValue::from),
                SqlValue::from(snapshot_json),
            ])
            .build()
    }

    /// Parameterized Point-in-Time (`AS OF as_of_millis`) query reconstructing the exact
    /// entity snapshot active at `as_of_millis`.
    pub fn select_as_of_sql(
        dialect: SqlDialect,
        table_name: &str,
        entity_type: &str,
        entity_id: &str,
        as_of_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_etype = dialect.quote_identifier("entity_type")?;
        let q_eid = dialect.quote_identifier("entity_id")?;
        let q_vfrom = dialect.quote_identifier("valid_from_millis")?;
        let q_vto = dialect.quote_identifier("valid_to_millis")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT * FROM {q_table} \
                 WHERE {q_etype} = {p1} AND {q_eid} = {p2} \
                 AND {q_vfrom} <= {p3} AND ({q_vto} IS NULL OR {q_vto} > {p4}) \
                 ORDER BY {q_vfrom} DESC"
            ),
            params: vec![
                SqlValue::from(entity_type),
                SqlValue::from(entity_id),
                SqlValue::Int64(as_of_millis),
                SqlValue::Int64(as_of_millis),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_temporal_history_ddl_append_close_and_point_in_time_as_of_for_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl =
                TemporalHistoryCatalog::create_table_ddl(dialect, DEFAULT_ENTITY_HISTORY_TABLE)
                    .expect("history ddl");
            assert!(ddl.contains("valid_from_millis"));

            let close = TemporalHistoryCatalog::close_open_version_sql(
                dialect,
                DEFAULT_ENTITY_HISTORY_TABLE,
                "Order",
                "ord-42",
                1_760_000_500_000,
            )
            .expect("close");
            assert_eq!(close.params.len(), 3);

            let ins = TemporalHistoryCatalog::append_snapshot_sql(
                dialect,
                DEFAULT_ENTITY_HISTORY_TABLE,
                "Order",
                "ord-42",
                1_760_000_500_000,
                "UPDATE",
                Some("usr-7"),
                r#"{"status":"SHIPPED"}"#,
            )
            .expect("append");
            assert_eq!(ins.params.len(), 7);

            let as_of = TemporalHistoryCatalog::select_as_of_sql(
                dialect,
                DEFAULT_ENTITY_HISTORY_TABLE,
                "Order",
                "ord-42",
                1_760_000_600_000,
            )
            .expect("as of");
            assert_eq!(as_of.params.len(), 4);
            assert!(as_of.sql.contains("ORDER BY"));
        }
    }
}
