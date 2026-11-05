//! 6-engine SQL catalog for Event Sourcing (`linda_event_stream` with composite
//! `(stream_id, stream_version)` optimistic concurrency unique constraint +
//! `linda_aggregate_snapshots` with dialect-native `UPSERT` / `MERGE`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default append-only event stream table name.
pub const DEFAULT_EVENT_STREAM_TABLE: &str = "linda_event_stream";

/// Default aggregate snapshot table name.
pub const DEFAULT_SNAPSHOT_TABLE: &str = "linda_aggregate_snapshots";

/// Generates dialect-native DDL and parameterized queries for Event Sourcing
/// across SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (T-SQL), and Oracle.
pub struct EventStoreSqlCatalog;

impl EventStoreSqlCatalog {
    /// Generates idempotent DDL creating the append-only event stream table with a
    /// composite `UNIQUE (stream_id, stream_version)` constraint enforcing optimistic concurrency.
    pub fn create_event_stream_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q = dialect.quote_identifier(table_name)?;
        Ok(match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\n\
                 \x20   \"stream_id\" TEXT NOT NULL,\n\
                 \x20   \"stream_version\" INTEGER NOT NULL,\n\
                 \x20   \"event_type\" TEXT NOT NULL,\n\
                 \x20   \"payload_json\" TEXT NOT NULL,\n\
                 \x20   \"correlation_id\" TEXT NOT NULL,\n\
                 \x20   \"occurred_at_millis\" INTEGER NOT NULL,\n\
                 \x20   PRIMARY KEY (\"stream_id\", \"stream_version\")\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\n\
                 \x20   \"stream_id\" VARCHAR(128) NOT NULL,\n\
                 \x20   \"stream_version\" BIGINT NOT NULL,\n\
                 \x20   \"event_type\" VARCHAR(128) NOT NULL,\n\
                 \x20   \"payload_json\" JSONB NOT NULL,\n\
                 \x20   \"correlation_id\" VARCHAR(128) NOT NULL,\n\
                 \x20   \"occurred_at_millis\" BIGINT NOT NULL,\n\
                 \x20   PRIMARY KEY (\"stream_id\", \"stream_version\")\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\n\
                 \x20   `stream_id` VARCHAR(128) NOT NULL,\n\
                 \x20   `stream_version` BIGINT NOT NULL,\n\
                 \x20   `event_type` VARCHAR(128) NOT NULL,\n\
                 \x20   `payload_json` JSON NOT NULL,\n\
                 \x20   `correlation_id` VARCHAR(128) NOT NULL,\n\
                 \x20   `occurred_at_millis` BIGINT NOT NULL,\n\
                 \x20   PRIMARY KEY (`stream_id`, `stream_version`)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 \x20   CREATE TABLE {q} (\n\
                 \x20       [stream_id] NVARCHAR(128) NOT NULL,\n\
                 \x20       [stream_version] BIGINT NOT NULL,\n\
                 \x20       [event_type] NVARCHAR(128) NOT NULL,\n\
                 \x20       [payload_json] NVARCHAR(MAX) NOT NULL,\n\
                 \x20       [correlation_id] NVARCHAR(128) NOT NULL,\n\
                 \x20       [occurred_at_millis] BIGINT NOT NULL,\n\
                 \x20       CONSTRAINT [PK_{table_name}] PRIMARY KEY ([stream_id], [stream_version])\n\
                 \x20   );\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\n\
                 \x20   \"stream_id\" VARCHAR2(128 CHAR) NOT NULL,\n\
                 \x20   \"stream_version\" NUMBER(19) NOT NULL,\n\
                 \x20   \"event_type\" VARCHAR2(128 CHAR) NOT NULL,\n\
                 \x20   \"payload_json\" CLOB NOT NULL,\n\
                 \x20   \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL,\n\
                 \x20   \"occurred_at_millis\" NUMBER(19) NOT NULL,\n\
                 \x20   CONSTRAINT \"PK_{table_name}\" PRIMARY KEY (\"stream_id\", \"stream_version\")\n\
                 );"
            ),
        })
    }

    /// Generates DDL creating the aggregate snapshot table keyed by `stream_id`.
    pub fn create_snapshot_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q = dialect.quote_identifier(table_name)?;
        Ok(match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\n\
                 \x20   \"stream_id\" TEXT PRIMARY KEY NOT NULL,\n\
                 \x20   \"stream_version\" INTEGER NOT NULL,\n\
                 \x20   \"state_json\" TEXT NOT NULL,\n\
                 \x20   \"captured_at_millis\" INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\n\
                 \x20   \"stream_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n\
                 \x20   \"stream_version\" BIGINT NOT NULL,\n\
                 \x20   \"state_json\" JSONB NOT NULL,\n\
                 \x20   \"captured_at_millis\" BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\n\
                 \x20   `stream_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n\
                 \x20   `stream_version` BIGINT NOT NULL,\n\
                 \x20   `state_json` JSON NOT NULL,\n\
                 \x20   `captured_at_millis` BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 \x20   CREATE TABLE {q} (\n\
                 \x20       [stream_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 \x20       [stream_version] BIGINT NOT NULL,\n\
                 \x20       [state_json] NVARCHAR(MAX) NOT NULL,\n\
                 \x20       [captured_at_millis] BIGINT NOT NULL\n\
                 \x20   );\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\n\
                 \x20   \"stream_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n\
                 \x20   \"stream_version\" NUMBER(19) NOT NULL,\n\
                 \x20   \"state_json\" CLOB NOT NULL,\n\
                 \x20   \"captured_at_millis\" NUMBER(19) NOT NULL\n\
                 );"
            ),
        })
    }

    /// Parameterized `INSERT` appending one domain event at `stream_version`.
    #[allow(clippy::too_many_arguments)]
    pub fn build_append_event(
        dialect: SqlDialect,
        table_name: &str,
        stream_id: &str,
        stream_version: i64,
        event_type: &str,
        payload_json: &str,
        correlation_id: &str,
        occurred_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "stream_id",
                "stream_version",
                "event_type",
                "payload_json",
                "correlation_id",
                "occurred_at_millis",
            ])
            .row([
                SqlValue::from(stream_id),
                SqlValue::from(stream_version),
                SqlValue::from(event_type),
                SqlValue::from(payload_json),
                SqlValue::from(correlation_id),
                SqlValue::from(occurred_at_millis),
            ])
            .build()
    }

    /// Parameterized `SELECT` loading events strictly after `after_version` in monotonic order.
    pub fn build_load_stream_since(
        dialect: SqlDialect,
        table_name: &str,
        stream_id: &str,
        after_version: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_sid = dialect.quote_identifier("stream_id")?;
        let q_ver = dialect.quote_identifier("stream_version")?;
        let q_type = dialect.quote_identifier("event_type")?;
        let q_payload = dialect.quote_identifier("payload_json")?;
        let q_corr = dialect.quote_identifier("correlation_id")?;
        let q_ts = dialect.quote_identifier("occurred_at_millis")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let sql = format!(
            "SELECT {q_sid}, {q_ver}, {q_type}, {q_payload}, {q_corr}, {q_ts} \
             FROM {q_table} WHERE {q_sid} = {p1} AND {q_ver} > {p2} ORDER BY {q_ver} ASC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::from(stream_id), SqlValue::from(after_version)],
        })
    }

    /// Parameterized dialect-native `UPSERT` / `MERGE` saving an aggregate snapshot.
    pub fn build_upsert_snapshot(
        dialect: SqlDialect,
        table_name: &str,
        stream_id: &str,
        stream_version: i64,
        state_json: &str,
        captured_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "stream_id")
            .value("stream_id", stream_id)
            .value("stream_version", stream_version)
            .value("state_json", state_json)
            .value("captured_at_millis", captured_at_millis)
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_store_sql_catalog_generates_ddl_append_load_and_snapshot_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let stream_ddl =
                EventStoreSqlCatalog::create_event_stream_ddl(dialect, DEFAULT_EVENT_STREAM_TABLE)
                    .expect("stream ddl");
            let snap_ddl =
                EventStoreSqlCatalog::create_snapshot_ddl(dialect, DEFAULT_SNAPSHOT_TABLE)
                    .expect("snap ddl");
            assert!(stream_ddl.contains("PRIMARY KEY"));
            assert!(snap_ddl.contains("PRIMARY KEY"));

            let append = EventStoreSqlCatalog::build_append_event(
                dialect,
                DEFAULT_EVENT_STREAM_TABLE,
                "ord-100",
                1,
                "OrderPlaced",
                r#"{"total":500}"#,
                "corr-100",
                1_760_000_000_000,
            )
            .expect("append");
            assert_eq!(append.params.len(), 6);

            let load = EventStoreSqlCatalog::build_load_stream_since(
                dialect,
                DEFAULT_EVENT_STREAM_TABLE,
                "ord-100",
                0,
            )
            .expect("load");
            assert_eq!(load.params.len(), 2);
            assert!(load.sql.contains("ORDER BY"));

            let upsert = EventStoreSqlCatalog::build_upsert_snapshot(
                dialect,
                DEFAULT_SNAPSHOT_TABLE,
                "ord-100",
                1,
                r#"{"total":500}"#,
                1_760_000_000_000,
            )
            .expect("upsert");
            assert!(!upsert.params.is_empty());
        }
    }
}
