//! 6-engine SQL DDL and parameterized ledger queries for SHA-256 hash-chained
//! tamper-evident audit logs (`linda_starter_data::audit_sql`).
//!
//! Pairs directly with [`linda_core::audit_chain::AuditLogPort`] and
//! [`linda_core::audit_chain::verify_audit_chain`], providing dialect-native
//! schema DDL, tail lookup, range verification reads, and parameterized appends
//! across `SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, and `Oracle`.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing SHA-256 hash-chained tamper-evident audit entries.
pub const DEFAULT_AUDIT_CHAIN_TABLE: &str = "linda_audit_chain";

/// 6-engine SQL catalog for append-only hash-chained audit ledgers.
pub struct AuditChainSqlCatalog;

impl AuditChainSqlCatalog {
    /// Generates dialect-native `CREATE TABLE` DDL with primary key `sequence`
    /// and unique constraint on `entry_hash_hex`.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"sequence\" INTEGER PRIMARY KEY NOT NULL, \
                 \"occurred_at_millis\" INTEGER NOT NULL, \
                 \"actor\" TEXT, \
                 \"tenant\" TEXT, \
                 \"action\" TEXT NOT NULL, \
                 \"resource_id\" TEXT NOT NULL, \
                 \"correlation_id\" TEXT NOT NULL, \
                 \"metadata_json\" TEXT NOT NULL, \
                 \"prev_hash_hex\" TEXT NOT NULL, \
                 \"entry_hash_hex\" TEXT NOT NULL UNIQUE)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"sequence\" BIGINT PRIMARY KEY NOT NULL, \
                 \"occurred_at_millis\" BIGINT NOT NULL, \
                 \"actor\" VARCHAR(128), \
                 \"tenant\" VARCHAR(64), \
                 \"action\" VARCHAR(128) NOT NULL, \
                 \"resource_id\" VARCHAR(128) NOT NULL, \
                 \"correlation_id\" VARCHAR(128) NOT NULL, \
                 \"metadata_json\" JSONB NOT NULL, \
                 \"prev_hash_hex\" CHAR(64) NOT NULL, \
                 \"entry_hash_hex\" CHAR(64) NOT NULL UNIQUE)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `sequence` BIGINT PRIMARY KEY NOT NULL, \
                 `occurred_at_millis` BIGINT NOT NULL, \
                 `actor` VARCHAR(128), \
                 `tenant` VARCHAR(64), \
                 `action` VARCHAR(128) NOT NULL, \
                 `resource_id` VARCHAR(128) NOT NULL, \
                 `correlation_id` VARCHAR(128) NOT NULL, \
                 `metadata_json` JSON NOT NULL, \
                 `prev_hash_hex` CHAR(64) NOT NULL, \
                 `entry_hash_hex` CHAR(64) NOT NULL UNIQUE) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE {q_table} (\
                 [sequence] BIGINT NOT NULL PRIMARY KEY, \
                 [occurred_at_millis] BIGINT NOT NULL, \
                 [actor] NVARCHAR(128) NULL, \
                 [tenant] NVARCHAR(64) NULL, \
                 [action] NVARCHAR(128) NOT NULL, \
                 [resource_id] NVARCHAR(128) NOT NULL, \
                 [correlation_id] NVARCHAR(128) NOT NULL, \
                 [metadata_json] NVARCHAR(MAX) NOT NULL, \
                 [prev_hash_hex] CHAR(64) NOT NULL, \
                 [entry_hash_hex] CHAR(64) NOT NULL UNIQUE)"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q_table} (\
                 \"sequence\" NUMBER(19) PRIMARY KEY NOT NULL, \
                 \"occurred_at_millis\" NUMBER(19) NOT NULL, \
                 \"actor\" VARCHAR2(128 CHAR), \
                 \"tenant\" VARCHAR2(64 CHAR), \
                 \"action\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"resource_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"metadata_json\" CLOB NOT NULL, \
                 \"prev_hash_hex\" CHAR(64 CHAR) NOT NULL, \
                 \"entry_hash_hex\" CHAR(64 CHAR) NOT NULL UNIQUE)"
            ),
        };
        Ok(ddl)
    }

    /// Queries the latest `(sequence, entry_hash_hex)` tail anchor so the next
    /// appended entry links cleanly onto it.
    pub fn build_fetch_tail(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_seq = dialect.quote_identifier("sequence")?;
        let q_hash = dialect.quote_identifier("entry_hash_hex")?;

        let sql = match dialect {
            SqlDialect::Sqlite
            | SqlDialect::Postgres
            | SqlDialect::MySql
            | SqlDialect::MariaDb => {
                format!("SELECT {q_seq}, {q_hash} FROM {q_table} ORDER BY {q_seq} DESC LIMIT 1")
            }
            SqlDialect::Mssql => {
                format!("SELECT TOP (1) {q_seq}, {q_hash} FROM {q_table} ORDER BY {q_seq} DESC")
            }
            SqlDialect::Oracle => format!(
                "SELECT {q_seq}, {q_hash} FROM {q_table} ORDER BY {q_seq} DESC FETCH FIRST 1 ROWS ONLY"
            ),
        };

        Ok(BuiltQuery {
            dialect,
            sql,
            params: Vec::new(),
        })
    }

    /// Parameterized `INSERT` appending a hash-chained audit entry.
    #[allow(clippy::too_many_arguments)]
    pub fn build_append_entry(
        dialect: SqlDialect,
        table_name: &str,
        sequence: i64,
        occurred_at_millis: i64,
        actor: Option<&str>,
        tenant: Option<&str>,
        action: &str,
        resource_id: &str,
        correlation_id: &str,
        metadata_json: &str,
        prev_hash_hex: &str,
        entry_hash_hex: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let actor_val = actor.map_or(SqlValue::Null, SqlValue::from);
        let tenant_val = tenant.map_or(SqlValue::Null, SqlValue::from);
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "sequence",
                "occurred_at_millis",
                "actor",
                "tenant",
                "action",
                "resource_id",
                "correlation_id",
                "metadata_json",
                "prev_hash_hex",
                "entry_hash_hex",
            ])
            .row([
                SqlValue::Int64(sequence),
                SqlValue::Int64(occurred_at_millis),
                actor_val,
                tenant_val,
                SqlValue::from(action),
                SqlValue::from(resource_id),
                SqlValue::from(correlation_id),
                SqlValue::from(metadata_json),
                SqlValue::from(prev_hash_hex),
                SqlValue::from(entry_hash_hex),
            ])
            .build()
    }

    /// Parameterized `SELECT` reading a contiguous `[from_sequence..=to_sequence]`
    /// slice in ascending order for [`linda_core::audit_chain::verify_audit_chain`].
    pub fn build_fetch_range(
        dialect: SqlDialect,
        table_name: &str,
        from_sequence: i64,
        to_sequence: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_seq = dialect.quote_identifier("sequence")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let sql = format!(
            "SELECT * FROM {q_table} WHERE {q_seq} >= {p1} AND {q_seq} <= {p2} ORDER BY {q_seq} ASC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(from_sequence), SqlValue::Int64(to_sequence)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_chain_sql_catalog_generates_ddl_tail_append_and_range_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = AuditChainSqlCatalog::create_table_ddl(dialect, DEFAULT_AUDIT_CHAIN_TABLE)
                .expect("ddl");
            assert!(ddl.contains("UNIQUE"));

            let tail = AuditChainSqlCatalog::build_fetch_tail(dialect, DEFAULT_AUDIT_CHAIN_TABLE)
                .expect("tail");
            assert!(tail.sql.contains("DESC"));

            let append = AuditChainSqlCatalog::build_append_entry(
                dialect,
                DEFAULT_AUDIT_CHAIN_TABLE,
                1,
                1_760_000_000_000,
                Some("admin-1"),
                Some("tenant-a"),
                "invoice.approve",
                "inv-100",
                "corr-100",
                r#"{"amount":1000}"#,
                &"0".repeat(64),
                &"a".repeat(64),
            )
            .expect("append");
            assert_eq!(append.params.len(), 10);

            let range =
                AuditChainSqlCatalog::build_fetch_range(dialect, DEFAULT_AUDIT_CHAIN_TABLE, 1, 500)
                    .expect("range");
            assert_eq!(range.params.len(), 2);
            assert!(range.sql.contains("ORDER BY"));
        }
    }
}
