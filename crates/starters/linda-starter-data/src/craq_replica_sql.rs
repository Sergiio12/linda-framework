//! 6-Engine `CRAQ` (Chain Replication with Apportioned Queries) Version Slot SQL Catalog.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing `CRAQ` multi-version `Clean` / `Dirty` replica slots.
pub const DEFAULT_CRAQ_VERSIONS_TABLE: &str = "linda_craq_versions";

/// Persistent `CRAQ` version slot record stored on each chain replica.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraqVersionSlotRecord {
    pub slot_id: String,
    pub object_key: String,
    pub version: i64,
    pub is_clean: bool,
    pub replica_node: String,
    pub payload_sha256_hex: String,
    pub payload_uri: String,
    pub updated_at_secs: i64,
}

/// Multi-engine SQL catalog for `CRAQ` linearizable chain replication version slots.
pub struct CraqChainSqlCatalog;

impl CraqChainSqlCatalog {
    pub fn create_craq_versions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_key_clean_ver"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    slot_id TEXT PRIMARY KEY NOT NULL,\n\
                    object_key TEXT NOT NULL,\n\
                    version INTEGER NOT NULL,\n\
                    is_clean INTEGER NOT NULL,\n\
                    replica_node TEXT NOT NULL,\n\
                    payload_sha256_hex TEXT NOT NULL,\n\
                    payload_uri TEXT NOT NULL,\n\
                    updated_at_secs INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (object_key, is_clean, version DESC);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    slot_id VARCHAR(160) PRIMARY KEY,\n\
                    object_key VARCHAR(128) NOT NULL,\n\
                    version BIGINT NOT NULL,\n\
                    is_clean SMALLINT NOT NULL,\n\
                    replica_node VARCHAR(96) NOT NULL,\n\
                    payload_sha256_hex CHAR(64) NOT NULL,\n\
                    payload_uri VARCHAR(512) NOT NULL,\n\
                    updated_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (object_key, is_clean, version DESC);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    slot_id VARCHAR(160) PRIMARY KEY,\n\
                    object_key VARCHAR(128) NOT NULL,\n\
                    version BIGINT NOT NULL,\n\
                    is_clean TINYINT NOT NULL,\n\
                    replica_node VARCHAR(96) NOT NULL,\n\
                    payload_sha256_hex CHAR(64) NOT NULL,\n\
                    payload_uri VARCHAR(512) NOT NULL,\n\
                    updated_at_secs BIGINT NOT NULL,\n\
                    INDEX {idx_name} (object_key, is_clean, version DESC)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                     CREATE TABLE {quoted_table} (\n\
                         slot_id NVARCHAR(160) NOT NULL PRIMARY KEY,\n\
                         object_key NVARCHAR(128) NOT NULL,\n\
                         version BIGINT NOT NULL,\n\
                         is_clean SMALLINT NOT NULL,\n\
                         replica_node NVARCHAR(96) NOT NULL,\n\
                         payload_sha256_hex CHAR(64) NOT NULL,\n\
                         payload_uri NVARCHAR(512) NOT NULL,\n\
                         updated_at_secs BIGINT NOT NULL\n\
                     );\n\
                     CREATE INDEX {idx_name} ON {quoted_table} (object_key, is_clean, version DESC);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {quoted_table} (\n\
                    slot_id VARCHAR2(160) PRIMARY KEY,\n\
                    object_key VARCHAR2(128) NOT NULL,\n\
                    version NUMBER(19) NOT NULL,\n\
                    is_clean NUMBER(1) NOT NULL,\n\
                    replica_node VARCHAR2(96) NOT NULL,\n\
                    payload_sha256_hex CHAR(64) NOT NULL,\n\
                    payload_uri VARCHAR2(512) NOT NULL,\n\
                    updated_at_secs NUMBER(19) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    pub fn upsert_version_slot_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &CraqVersionSlotRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "slot_id", &record.slot_id)?;
        validate_non_empty(dialect, "object_key", &record.object_key)?;
        validate_non_empty(dialect, "replica_node", &record.replica_node)?;
        validate_non_empty(dialect, "payload_uri", &record.payload_uri)?;
        if record.version <= 0 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "version".to_owned(),
                reason: "CRAQ slot version must be >= 1",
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

        QueryBuilder::upsert(dialect, table_name, "slot_id")
            .value("slot_id", record.slot_id.clone())
            .value("object_key", record.object_key.clone())
            .value("version", record.version)
            .value("is_clean", if record.is_clean { 1_i64 } else { 0_i64 })
            .value("replica_node", record.replica_node.clone())
            .value("payload_sha256_hex", record.payload_sha256_hex.clone())
            .value("payload_uri", record.payload_uri.clone())
            .value("updated_at_secs", record.updated_at_secs)
            .build()
    }

    pub fn select_clean_versions_for_key_query(
        dialect: SqlDialect,
        table_name: &str,
        object_key: &str,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "object_key", object_key)?;
        if !(1..=1_000).contains(&limit) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "limit".to_owned(),
                reason: "limit must be in 1..=1000",
            }));
        }
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };
        let sql = format!(
            "SELECT slot_id, object_key, version, is_clean, replica_node, \
             payload_sha256_hex, payload_uri, updated_at_secs \
             FROM {quoted_table} WHERE object_key = {p1} AND is_clean = 1 \
             ORDER BY version DESC {tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(object_key.trim().to_owned())],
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
    fn creates_craq_versions_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl =
                CraqChainSqlCatalog::create_craq_versions_ddl(dialect, DEFAULT_CRAQ_VERSIONS_TABLE)
                    .expect("valid craq versions ddl");
            assert!(ddl.contains("linda_craq_versions"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("payload_sha256_hex"), "{dialect:?}: {ddl}");
        }
        assert!(CraqChainSqlCatalog::create_craq_versions_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_craq_slot_upsert_and_validates_sha256_digest() {
        let rec = CraqVersionSlotRecord {
            slot_id: "acct:42:v7".to_owned(),
            object_key: "acct:42".to_owned(),
            version: 7,
            is_clean: true,
            replica_node: "replica-mid".to_owned(),
            payload_sha256_hex: "b".repeat(64),
            payload_uri: "s3://craq-state/acct-42-v7.bin".to_owned(),
            updated_at_secs: 1_760_000_120,
        };
        for dialect in ALL_DIALECTS {
            let q = CraqChainSqlCatalog::upsert_version_slot_query(
                dialect,
                DEFAULT_CRAQ_VERSIONS_TABLE,
                &rec,
            )
            .expect("upsert craq version slot");
            assert_eq!(q.params.len(), 8);
        }
        let mut bad = rec;
        bad.payload_sha256_hex = "invalid".to_owned();
        assert!(CraqChainSqlCatalog::upsert_version_slot_query(
            SqlDialect::Sqlite,
            DEFAULT_CRAQ_VERSIONS_TABLE,
            &bad,
        )
        .is_err());
    }

    #[test]
    fn selects_clean_craq_versions_ordered_by_version_desc_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = CraqChainSqlCatalog::select_clean_versions_for_key_query(
                dialect,
                DEFAULT_CRAQ_VERSIONS_TABLE,
                "acct:42",
                8,
            )
            .expect("select clean craq versions");
            assert!(q.sql.contains("ORDER BY"), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 1);
        }
        assert!(CraqChainSqlCatalog::select_clean_versions_for_key_query(
            SqlDialect::Oracle,
            DEFAULT_CRAQ_VERSIONS_TABLE,
            "",
            8,
        )
        .is_err());
    }
}
