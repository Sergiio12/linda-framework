//! 6-Engine `CORFU` / `Scalog` Shared Flash Log Sequencer & Hole-Fill SQL Catalog.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing `CORFU` global shared log slots & hole-fill states.
pub const DEFAULT_CORFU_SHARED_LOG_TABLE: &str = "linda_corfu_shared_log";

/// Persistent `CORFU` shared log slot record stored across striped SQL/flash units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedLogEntryRecord {
    pub log_offset: i64,
    pub stripe_id: i64,
    pub stream_id: String,
    pub slot_state: String,
    pub payload_sha256_hex: String,
    pub flash_unit_uri: String,
    pub sequenced_at_secs: i64,
}

/// Multi-engine SQL catalog for `CORFU` shared log append slots, hole-filling, and prefix replay.
pub struct SharedLogSequencerSqlCatalog;

impl SharedLogSequencerSqlCatalog {
    pub fn create_corfu_shared_log_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_stream_offset"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    log_offset INTEGER PRIMARY KEY NOT NULL,\n\
                    stripe_id INTEGER NOT NULL,\n\
                    stream_id TEXT NOT NULL,\n\
                    slot_state TEXT NOT NULL,\n\
                    payload_sha256_hex TEXT NOT NULL,\n\
                    flash_unit_uri TEXT NOT NULL,\n\
                    sequenced_at_secs INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (stream_id, log_offset ASC);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    log_offset BIGINT PRIMARY KEY,\n\
                    stripe_id BIGINT NOT NULL,\n\
                    stream_id VARCHAR(128) NOT NULL,\n\
                    slot_state VARCHAR(24) NOT NULL,\n\
                    payload_sha256_hex CHAR(64) NOT NULL,\n\
                    flash_unit_uri VARCHAR(512) NOT NULL,\n\
                    sequenced_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (stream_id, log_offset ASC);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    log_offset BIGINT PRIMARY KEY,\n\
                    stripe_id BIGINT NOT NULL,\n\
                    stream_id VARCHAR(128) NOT NULL,\n\
                    slot_state VARCHAR(24) NOT NULL,\n\
                    payload_sha256_hex CHAR(64) NOT NULL,\n\
                    flash_unit_uri VARCHAR(512) NOT NULL,\n\
                    sequenced_at_secs BIGINT NOT NULL,\n\
                    INDEX {idx_name} (stream_id, log_offset ASC)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                     CREATE TABLE {quoted_table} (\n\
                         log_offset BIGINT NOT NULL PRIMARY KEY,\n\
                         stripe_id BIGINT NOT NULL,\n\
                         stream_id NVARCHAR(128) NOT NULL,\n\
                         slot_state NVARCHAR(24) NOT NULL,\n\
                         payload_sha256_hex CHAR(64) NOT NULL,\n\
                         flash_unit_uri NVARCHAR(512) NOT NULL,\n\
                         sequenced_at_secs BIGINT NOT NULL\n\
                     );\n\
                     CREATE INDEX {idx_name} ON {quoted_table} (stream_id, log_offset ASC);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {quoted_table} (\n\
                    log_offset NUMBER(19) PRIMARY KEY,\n\
                    stripe_id NUMBER(19) NOT NULL,\n\
                    stream_id VARCHAR2(128) NOT NULL,\n\
                    slot_state VARCHAR2(24) NOT NULL,\n\
                    payload_sha256_hex CHAR(64) NOT NULL,\n\
                    flash_unit_uri VARCHAR2(512) NOT NULL,\n\
                    sequenced_at_secs NUMBER(19) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    pub fn upsert_log_slot_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &SharedLogEntryRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if record.log_offset < 0 || record.stripe_id < 0 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "log_offset".to_owned(),
                reason: "CORFU log_offset and stripe_id must be >= 0",
            }));
        }
        validate_non_empty(dialect, "stream_id", &record.stream_id)?;
        validate_non_empty(dialect, "flash_unit_uri", &record.flash_unit_uri)?;
        if !matches!(
            record.slot_state.as_str(),
            "WRITTEN" | "HOLE_FILLED" | "TRIMMED"
        ) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "slot_state".to_owned(),
                reason: "slot_state must be WRITTEN, HOLE_FILLED, or TRIMMED",
            }));
        }
        if record.payload_sha256_hex.len() != 64
            || !record
                .payload_sha256_hex
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "payload_sha256_hex".to_owned(),
                reason: "payload_sha256_hex must be exactly 64 hex characters",
            }));
        }

        QueryBuilder::upsert(dialect, table_name, "log_offset")
            .value("log_offset", record.log_offset)
            .value("stripe_id", record.stripe_id)
            .value("stream_id", record.stream_id.clone())
            .value("slot_state", record.slot_state.clone())
            .value("payload_sha256_hex", record.payload_sha256_hex.clone())
            .value("flash_unit_uri", record.flash_unit_uri.clone())
            .value("sequenced_at_secs", record.sequenced_at_secs)
            .build()
    }

    pub fn select_stream_tail_after_offset_query(
        dialect: SqlDialect,
        table_name: &str,
        stream_id: &str,
        after_log_offset: i64,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "stream_id", stream_id)?;
        if after_log_offset < -1 || !(1..=1_000).contains(&limit) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "limit".to_owned(),
                reason: "after_log_offset must be >= -1 and limit in 1..=1000",
            }));
        }
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };
        let sql = format!(
            "SELECT log_offset, stripe_id, stream_id, slot_state, payload_sha256_hex, \
             flash_unit_uri, sequenced_at_secs \
             FROM {quoted_table} WHERE stream_id = {p1} AND log_offset > {p2} \
             ORDER BY log_offset ASC {tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(stream_id.trim().to_owned()),
                SqlValue::Int64(after_log_offset),
            ],
        })
    }
}

fn validate_non_empty(
    dialect: SqlDialect,
    field: &'static str,
    value: &str,
) -> Result<(), QueryBuildError> {
    if value.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "value must be non-empty",
        }));
    }
    Ok(())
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
    fn creates_corfu_shared_log_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = SharedLogSequencerSqlCatalog::create_corfu_shared_log_ddl(
                dialect,
                DEFAULT_CORFU_SHARED_LOG_TABLE,
            )
            .expect("valid corfu shared log ddl");
            assert!(ddl.contains("linda_corfu_shared_log"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("slot_state"), "{dialect:?}: {ddl}");
        }
        assert!(SharedLogSequencerSqlCatalog::create_corfu_shared_log_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_corfu_slot_upsert_and_validates_state_and_sha256() {
        let rec = SharedLogEntryRecord {
            log_offset: 1024,
            stripe_id: 0,
            stream_id: "orders-smr".to_owned(),
            slot_state: "WRITTEN".to_owned(),
            payload_sha256_hex: "c".repeat(64),
            flash_unit_uri: "nvme://unit-00/offset-1024.bin".to_owned(),
            sequenced_at_secs: 1_760_000_500,
        };
        for dialect in ALL_DIALECTS {
            let q = SharedLogSequencerSqlCatalog::upsert_log_slot_query(
                dialect,
                DEFAULT_CORFU_SHARED_LOG_TABLE,
                &rec,
            )
            .expect("upsert corfu slot");
            assert_eq!(q.params.len(), 7);
        }
        let mut bad = rec;
        bad.slot_state = "ZOMBIE".to_owned();
        assert!(SharedLogSequencerSqlCatalog::upsert_log_slot_query(
            SqlDialect::Sqlite,
            DEFAULT_CORFU_SHARED_LOG_TABLE,
            &bad,
        )
        .is_err());
    }

    #[test]
    fn selects_corfu_stream_tail_ordered_by_log_offset_asc_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = SharedLogSequencerSqlCatalog::select_stream_tail_after_offset_query(
                dialect,
                DEFAULT_CORFU_SHARED_LOG_TABLE,
                "orders-smr",
                100,
                32,
            )
            .expect("select corfu stream tail");
            assert!(
                q.sql.contains("ORDER BY log_offset ASC"),
                "{dialect:?}: {}",
                q.sql
            );
            assert_eq!(q.params.len(), 2);
        }
        assert!(
            SharedLogSequencerSqlCatalog::select_stream_tail_after_offset_query(
                SqlDialect::Oracle,
                DEFAULT_CORFU_SHARED_LOG_TABLE,
                "",
                0,
                10,
            )
            .is_err()
        );
    }
}
