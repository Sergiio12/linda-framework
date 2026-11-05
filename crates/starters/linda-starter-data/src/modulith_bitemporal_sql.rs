//! 6-Engine Transactional Event Publications & Bi-Temporal Audit SQL Catalog
//! (`linda_event_publications` + `linda_bitemporal_revisions`).
//!
//! Surpasses **Spring Modulith JDBC** (`event_publication`) and **Hibernate Envers**
//! (`REVINFO` + `*_AUD` join overhead) by providing single-table, index-covered DDL
//! and parameterized queries across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server (MSSQL), and Oracle Database.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for durable Spring-Modulith-style event publications.
pub const DEFAULT_EVENT_PUBLICATIONS_TABLE: &str = "linda_event_publications";
/// Default SQL table for 2D bi-temporal (`valid_time` + `tx_time`) entity revisions.
pub const DEFAULT_BITEMPORAL_REVISIONS_TABLE: &str = "linda_bitemporal_revisions";

const MAX_STALLED_SCAN_BATCH: usize = 1_000;

/// Persistent row representation for `linda_event_publications`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedEventPublicationRow {
    pub publication_id: String,
    pub source_module: String,
    pub target_listener: String,
    pub event_type: String,
    pub payload_json: String,
    pub payload_digest_hex: String,
    pub published_at_secs: i64,
    pub last_attempt_secs: i64,
    pub completed_at_secs: Option<i64>,
    pub attempt_count: i64,
}

fn ensure_non_empty(
    dialect: SqlDialect,
    field: &'static str,
    raw: &str,
) -> Result<(), QueryBuildError> {
    if raw.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "modulith/bitemporal field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for transactional event publications and bi-temporal queries.
pub struct ModulithAndBitemporalSqlCatalog;

impl ModulithAndBitemporalSqlCatalog {
    /// Emits idempotent `linda_event_publications` + incomplete-scan covering index DDL
    /// across all 6 enterprise SQL engines.
    pub fn create_event_publications_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_incomplete"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 publication_id TEXT PRIMARY KEY,\n\
                 source_module TEXT NOT NULL,\n\
                 target_listener TEXT NOT NULL,\n\
                 event_type TEXT NOT NULL,\n\
                 payload_json TEXT NOT NULL,\n\
                 payload_digest_hex TEXT NOT NULL,\n\
                 published_at_secs INTEGER NOT NULL,\n\
                 last_attempt_secs INTEGER NOT NULL,\n\
                 completed_at_secs INTEGER NULL,\n\
                 attempt_count INTEGER NOT NULL CHECK (attempt_count >= 1)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (completed_at_secs, last_attempt_secs);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 publication_id VARCHAR(128) PRIMARY KEY,\n\
                 source_module VARCHAR(128) NOT NULL,\n\
                 target_listener VARCHAR(192) NOT NULL,\n\
                 event_type VARCHAR(192) NOT NULL,\n\
                 payload_json JSONB NOT NULL,\n\
                 payload_digest_hex VARCHAR(32) NOT NULL,\n\
                 published_at_secs BIGINT NOT NULL,\n\
                 last_attempt_secs BIGINT NOT NULL,\n\
                 completed_at_secs BIGINT NULL,\n\
                 attempt_count INTEGER NOT NULL CHECK (attempt_count >= 1)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (last_attempt_secs) WHERE completed_at_secs IS NULL;"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 publication_id VARCHAR(128) PRIMARY KEY,\n\
                 source_module VARCHAR(128) NOT NULL,\n\
                 target_listener VARCHAR(192) NOT NULL,\n\
                 event_type VARCHAR(192) NOT NULL,\n\
                 payload_json JSON NOT NULL,\n\
                 payload_digest_hex VARCHAR(32) NOT NULL,\n\
                 published_at_secs BIGINT NOT NULL,\n\
                 last_attempt_secs BIGINT NOT NULL,\n\
                 completed_at_secs BIGINT NULL,\n\
                 attempt_count INT NOT NULL,\n\
                 INDEX {idx} (completed_at_secs, last_attempt_secs)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 publication_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 source_module NVARCHAR(128) NOT NULL,\n\
                 target_listener NVARCHAR(192) NOT NULL,\n\
                 event_type NVARCHAR(192) NOT NULL,\n\
                 payload_json NVARCHAR(MAX) NOT NULL,\n\
                 payload_digest_hex NVARCHAR(32) NOT NULL,\n\
                 published_at_secs BIGINT NOT NULL,\n\
                 last_attempt_secs BIGINT NOT NULL,\n\
                 completed_at_secs BIGINT NULL,\n\
                 attempt_count INT NOT NULL CHECK (attempt_count >= 1)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (last_attempt_secs) WHERE completed_at_secs IS NULL;\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 publication_id VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 source_module VARCHAR2(128 CHAR) NOT NULL,\n\
                 target_listener VARCHAR2(192 CHAR) NOT NULL,\n\
                 event_type VARCHAR2(192 CHAR) NOT NULL,\n\
                 payload_json CLOB NOT NULL,\n\
                 payload_digest_hex VARCHAR2(32 CHAR) NOT NULL,\n\
                 published_at_secs NUMBER(19) NOT NULL,\n\
                 last_attempt_secs NUMBER(19) NOT NULL,\n\
                 completed_at_secs NUMBER(19) NULL,\n\
                 attempt_count NUMBER(10) NOT NULL CHECK (attempt_count >= 1)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (completed_at_secs, last_attempt_secs);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent `linda_bitemporal_revisions` DDL across all 6 enterprise SQL engines.
    pub fn create_bitemporal_revisions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_as_of"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 revision_seq INTEGER PRIMARY KEY,\n\
                 entity_id TEXT NOT NULL,\n\
                 valid_from_secs INTEGER NOT NULL,\n\
                 valid_to_secs INTEGER NOT NULL,\n\
                 tx_recorded_secs INTEGER NOT NULL,\n\
                 tx_superseded_secs INTEGER NOT NULL,\n\
                 recorded_by TEXT NOT NULL,\n\
                 snapshot_json TEXT NOT NULL,\n\
                 CHECK (valid_from_secs < valid_to_secs)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (entity_id, valid_from_secs, tx_recorded_secs);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 revision_seq BIGINT PRIMARY KEY,\n\
                 entity_id VARCHAR(128) NOT NULL,\n\
                 valid_from_secs BIGINT NOT NULL,\n\
                 valid_to_secs BIGINT NOT NULL,\n\
                 tx_recorded_secs BIGINT NOT NULL,\n\
                 tx_superseded_secs BIGINT NOT NULL,\n\
                 recorded_by VARCHAR(128) NOT NULL,\n\
                 snapshot_json JSONB NOT NULL,\n\
                 CHECK (valid_from_secs < valid_to_secs)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (entity_id, valid_from_secs, valid_to_secs, tx_recorded_secs, tx_superseded_secs);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 revision_seq BIGINT PRIMARY KEY,\n\
                 entity_id VARCHAR(128) NOT NULL,\n\
                 valid_from_secs BIGINT NOT NULL,\n\
                 valid_to_secs BIGINT NOT NULL,\n\
                 tx_recorded_secs BIGINT NOT NULL,\n\
                 tx_superseded_secs BIGINT NOT NULL,\n\
                 recorded_by VARCHAR(128) NOT NULL,\n\
                 snapshot_json JSON NOT NULL,\n\
                 INDEX {idx} (entity_id, valid_from_secs, tx_recorded_secs)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 revision_seq BIGINT NOT NULL PRIMARY KEY,\n\
                 entity_id NVARCHAR(128) NOT NULL,\n\
                 valid_from_secs BIGINT NOT NULL,\n\
                 valid_to_secs BIGINT NOT NULL,\n\
                 tx_recorded_secs BIGINT NOT NULL,\n\
                 tx_superseded_secs BIGINT NOT NULL,\n\
                 recorded_by NVARCHAR(128) NOT NULL,\n\
                 snapshot_json NVARCHAR(MAX) NOT NULL,\n\
                 CHECK (valid_from_secs < valid_to_secs)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (entity_id, valid_from_secs, tx_recorded_secs);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 revision_seq NUMBER(19) PRIMARY KEY,\n\
                 entity_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 valid_from_secs NUMBER(19) NOT NULL,\n\
                 valid_to_secs NUMBER(19) NOT NULL,\n\
                 tx_recorded_secs NUMBER(19) NOT NULL,\n\
                 tx_superseded_secs NUMBER(19) NOT NULL,\n\
                 recorded_by VARCHAR2(128 CHAR) NOT NULL,\n\
                 snapshot_json CLOB NOT NULL,\n\
                 CHECK (valid_from_secs < valid_to_secs)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (entity_id, valid_from_secs, tx_recorded_secs);"
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized `INSERT` for a new transactional event publication.
    pub fn insert_publication_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedEventPublicationRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        ensure_non_empty(dialect, "publication_id", &row.publication_id)?;
        ensure_non_empty(dialect, "source_module", &row.source_module)?;
        ensure_non_empty(dialect, "target_listener", &row.target_listener)?;
        ensure_non_empty(dialect, "event_type", &row.event_type)?;

        QueryBuilder::insert(dialect, table_name)
            .columns([
                "publication_id",
                "source_module",
                "target_listener",
                "event_type",
                "payload_json",
                "payload_digest_hex",
                "published_at_secs",
                "last_attempt_secs",
                "completed_at_secs",
                "attempt_count",
            ])
            .row([
                SqlValue::Text(row.publication_id.clone()),
                SqlValue::Text(row.source_module.clone()),
                SqlValue::Text(row.target_listener.clone()),
                SqlValue::Text(row.event_type.clone()),
                SqlValue::Json(row.payload_json.clone()),
                SqlValue::Text(row.payload_digest_hex.clone()),
                SqlValue::Int64(row.published_at_secs),
                SqlValue::Int64(row.last_attempt_secs),
                match row.completed_at_secs {
                    Some(ts) => SqlValue::Int64(ts),
                    None => SqlValue::Null,
                },
                SqlValue::Int64(row.attempt_count.max(1)),
            ])
            .build()
    }

    /// Builds a dialect-native `AS OF (valid_at_secs, system_at_secs)` bi-temporal point-in-time query.
    pub fn select_bitemporal_as_of_query(
        dialect: SqlDialect,
        table_name: &str,
        entity_id: &str,
        valid_at_secs: i64,
        system_at_secs: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        ensure_non_empty(dialect, "entity_id", entity_id)?;
        let qt = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);
        let top_or_limit = match dialect {
            SqlDialect::Mssql => (
                "TOP (1) ".to_owned(),
                "ORDER BY revision_seq DESC".to_owned(),
            ),
            SqlDialect::Oracle => (
                String::new(),
                "ORDER BY revision_seq DESC FETCH FIRST 1 ROWS ONLY".to_owned(),
            ),
            _ => (
                String::new(),
                "ORDER BY revision_seq DESC LIMIT 1".to_owned(),
            ),
        };
        let sql = format!(
            "SELECT {}revision_seq, entity_id, valid_from_secs, valid_to_secs, tx_recorded_secs, tx_superseded_secs, recorded_by, snapshot_json \
             FROM {qt} \
             WHERE entity_id = {p1} \
             AND valid_from_secs <= {p2} AND {p3} < valid_to_secs \
             AND tx_recorded_secs <= {p4} AND {p5} < tx_superseded_secs \
             {}",
            top_or_limit.0, top_or_limit.1
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(entity_id.to_owned()),
                SqlValue::Int64(valid_at_secs),
                SqlValue::Int64(valid_at_secs),
                SqlValue::Int64(system_at_secs),
                SqlValue::Int64(system_at_secs),
            ],
        })
    }

    /// Builds a stalled-publication resubmission scan bounded to `MAX_STALLED_SCAN_BATCH`.
    pub fn select_stalled_publications_query(
        dialect: SqlDialect,
        table_name: &str,
        cutoff_secs: i64,
        batch_limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qt = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let capped = batch_limit.clamp(1, MAX_STALLED_SCAN_BATCH);
        let sql = match dialect {
            SqlDialect::Mssql => format!(
                "SELECT TOP ({capped}) publication_id, source_module, target_listener, event_type, payload_json, attempt_count \
                 FROM {qt} WHERE completed_at_secs IS NULL AND last_attempt_secs <= {p1} ORDER BY last_attempt_secs ASC"
            ),
            SqlDialect::Oracle => format!(
                "SELECT publication_id, source_module, target_listener, event_type, payload_json, attempt_count \
                 FROM {qt} WHERE completed_at_secs IS NULL AND last_attempt_secs <= {p1} ORDER BY last_attempt_secs ASC FETCH FIRST {capped} ROWS ONLY"
            ),
            _ => format!(
                "SELECT publication_id, source_module, target_listener, event_type, payload_json, attempt_count \
                 FROM {qt} WHERE completed_at_secs IS NULL AND last_attempt_secs <= {p1} ORDER BY last_attempt_secs ASC LIMIT {capped}"
            ),
        };
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(cutoff_secs)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_event_publications_and_bitemporal_ddl_for_all_six_sql_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let pub_ddl = ModulithAndBitemporalSqlCatalog::create_event_publications_ddl(
                dialect,
                DEFAULT_EVENT_PUBLICATIONS_TABLE,
            )
            .expect("publications DDL");
            assert!(pub_ddl.contains("publication_id"));
            assert!(pub_ddl.contains("target_listener"));

            let bi_ddl = ModulithAndBitemporalSqlCatalog::create_bitemporal_revisions_ddl(
                dialect,
                DEFAULT_BITEMPORAL_REVISIONS_TABLE,
            )
            .expect("bitemporal DDL");
            assert!(bi_ddl.contains("valid_from_secs"));
            assert!(bi_ddl.contains("tx_superseded_secs"));
        }
    }

    #[test]
    fn builds_parameterized_insert_stalled_scan_and_bitemporal_as_of_queries() {
        let row = PersistedEventPublicationRow {
            publication_id: "pub-900".to_owned(),
            source_module: "orders".to_owned(),
            target_listener: "billing.InvoiceListener".to_owned(),
            event_type: "orders.OrderPlaced.v1".to_owned(),
            payload_json: r#"{"id":"ord-1"}"#.to_owned(),
            payload_digest_hex: "cbf29ce484222325".to_owned(),
            published_at_secs: 1_700_000_000,
            last_attempt_secs: 1_700_000_000,
            completed_at_secs: None,
            attempt_count: 1,
        };
        let pg_insert = ModulithAndBitemporalSqlCatalog::insert_publication_query(
            SqlDialect::Postgres,
            DEFAULT_EVENT_PUBLICATIONS_TABLE,
            &row,
        )
        .expect("pg insert");
        assert!(pg_insert.sql.contains("$1"));
        assert_eq!(pg_insert.params.len(), 10);

        let mssql_as_of = ModulithAndBitemporalSqlCatalog::select_bitemporal_as_of_query(
            SqlDialect::Mssql,
            DEFAULT_BITEMPORAL_REVISIONS_TABLE,
            "contract-42",
            1_600,
            250,
        )
        .expect("mssql as-of");
        assert!(mssql_as_of.sql.contains("TOP (1)"));
        assert!(mssql_as_of.sql.contains("@P1"));
        assert_eq!(mssql_as_of.params.len(), 5);

        let ora_stalled = ModulithAndBitemporalSqlCatalog::select_stalled_publications_query(
            SqlDialect::Oracle,
            DEFAULT_EVENT_PUBLICATIONS_TABLE,
            1_700_000_030,
            50,
        )
        .expect("oracle stalled");
        assert!(ora_stalled.sql.contains("FETCH FIRST 50 ROWS ONLY"));
        assert!(ora_stalled.sql.contains(":1"));
    }

    #[test]
    fn rejects_sql_injection_table_names_and_empty_identifiers() {
        assert!(
            ModulithAndBitemporalSqlCatalog::create_event_publications_ddl(
                SqlDialect::Postgres,
                "linda_pubs; DROP TABLE users--"
            )
            .is_err()
        );
        assert!(
            ModulithAndBitemporalSqlCatalog::select_bitemporal_as_of_query(
                SqlDialect::Sqlite,
                DEFAULT_BITEMPORAL_REVISIONS_TABLE,
                "   ",
                100,
                100
            )
            .is_err()
        );
    }
}
