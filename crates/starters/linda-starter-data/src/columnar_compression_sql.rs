//! 6-Engine Columnar Archival & Cold-Tier Compression SQL Catalog (`columnar_compression_sql`).
//!
//! Generates native columnar / page-compressed cold storage DDL and parameterized tier-compaction
//! ledger queries across `SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `SQL Server`, and `Oracle`.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default metadata table tracking cold-tier / columnar partition compactions.
pub const DEFAULT_COLUMNAR_TIERS_TABLE: &str = "linda_columnar_tiers";

/// Metadata record for a compacted cold/columnar table or partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColdTierPartitionRecord {
    pub table_name: String,
    pub partition_key: String,
    pub compression_codec: String,
    pub raw_bytes: i64,
    pub compressed_bytes: i64,
    pub compacted_at_millis: i64,
}

/// Multi-engine SQL catalog for HTAP columnar indexes and cold-tier storage compression.
pub struct ColumnarTierSqlCatalog;

impl ColumnarTierSqlCatalog {
    /// Creates the `linda_columnar_tiers` ledger table across all 6 database engines.
    pub fn create_columnar_tiers_ledger_ddl(
        dialect: SqlDialect,
        ledger_table: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(ledger_table)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"table_name\" TEXT NOT NULL, \
                 \"compression_codec\" TEXT NOT NULL, \
                 \"raw_bytes\" INTEGER NOT NULL, \
                 \"compressed_bytes\" INTEGER NOT NULL, \
                 \"compacted_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_key\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"table_name\" VARCHAR(128) NOT NULL, \
                 \"compression_codec\" VARCHAR(64) NOT NULL, \
                 \"raw_bytes\" BIGINT NOT NULL, \
                 \"compressed_bytes\" BIGINT NOT NULL, \
                 \"compacted_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `partition_key` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `table_name` VARCHAR(128) NOT NULL, \
                 `compression_codec` VARCHAR(64) NOT NULL, \
                 `raw_bytes` BIGINT NOT NULL, \
                 `compressed_bytes` BIGINT NOT NULL, \
                 `compacted_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{ledger_table}', N'U') IS NULL \
                 CREATE TABLE {q_table} (\
                 [partition_key] NVARCHAR(128) PRIMARY KEY NOT NULL, \
                 [table_name] NVARCHAR(128) NOT NULL, \
                 [compression_codec] NVARCHAR(64) NOT NULL, \
                 [raw_bytes] BIGINT NOT NULL, \
                 [compressed_bytes] BIGINT NOT NULL, \
                 [compacted_at_millis] BIGINT NOT NULL)"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN EXECUTE IMMEDIATE 'CREATE TABLE {q_table} (\
                 \"partition_key\" VARCHAR2(128) PRIMARY KEY NOT NULL, \
                 \"table_name\" VARCHAR2(128) NOT NULL, \
                 \"compression_codec\" VARCHAR2(64) NOT NULL, \
                 \"raw_bytes\" NUMBER(19) NOT NULL, \
                 \"compressed_bytes\" NUMBER(19) NOT NULL, \
                 \"compacted_at_millis\" NUMBER(19) NOT NULL)'; \
                 EXCEPTION WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; END;"
            ),
        };
        Ok(ddl)
    }

    /// Generates engine-native columnar / cold-storage compression DDL for `target_table`
    /// and sort/projection column `order_column`.
    pub fn apply_columnar_cold_compression_ddl(
        dialect: SqlDialect,
        target_table: &str,
        order_column: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(target_table)?;
        let q_col = dialect.quote_identifier(order_column)?;
        let idx_name = format!("cci_{target_table}_cold");
        let q_idx = dialect.quote_identifier(&idx_name)?;

        let sql = match dialect {
            SqlDialect::Mssql => format!(
                "CREATE CLUSTERED COLUMNSTORE INDEX {q_idx} ON {q_table} \
                 WITH (DROP_EXISTING = OFF, COMPRESSION_DELAY = 0, DATA_COMPRESSION = COLUMNSTORE_ARCHIVE)"
            ),
            SqlDialect::Postgres => format!(
                "ALTER TABLE {q_table} ALTER COLUMN {q_col} SET COMPRESSION lz4; \
                 CREATE INDEX IF NOT EXISTS {q_idx} ON {q_table} USING brin ({q_col})"
            ),
            SqlDialect::Oracle => format!(
                "ALTER TABLE {q_table} MOVE ROW STORE COMPRESS ADVANCED ONLINE"
            ),
            SqlDialect::MySql => format!(
                "ALTER TABLE {q_table} ROW_FORMAT=COMPRESSED KEY_BLOCK_SIZE=8, ALGORITHM=INPLACE, LOCK=NONE"
            ),
            SqlDialect::MariaDb => format!(
                "ALTER TABLE {q_table} PAGE_COMPRESSED=1 PAGE_COMPRESSION_LEVEL=6, ALGORITHM=NOCOPY"
            ),
            SqlDialect::Sqlite => format!(
                "CREATE INDEX IF NOT EXISTS {q_idx} ON {q_table} ({q_col}); PRAGMA optimize"
            ),
        };
        Ok(sql)
    }

    /// Builds a parameterized `UPSERT` recording compression ratios in `linda_columnar_tiers`.
    pub fn upsert_tier_metadata_query(
        dialect: SqlDialect,
        ledger_table: &str,
        record: &ColdTierPartitionRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if record.raw_bytes < 0 || record.compressed_bytes < 0 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: record.partition_key.clone(),
                reason: "raw_bytes and compressed_bytes must be non-negative",
            }));
        }
        QueryBuilder::upsert(dialect, ledger_table, "partition_key")
            .value("partition_key", record.partition_key.clone())
            .value("table_name", record.table_name.clone())
            .value("compression_codec", record.compression_codec.clone())
            .value("raw_bytes", SqlValue::Int64(record.raw_bytes))
            .value("compressed_bytes", SqlValue::Int64(record.compressed_bytes))
            .value(
                "compacted_at_millis",
                SqlValue::Int64(record.compacted_at_millis),
            )
            .build()
    }

    /// Selects cold partitions compacted before `older_than_millis` eligible for archival tiering.
    pub fn select_compacted_before_query(
        dialect: SqlDialect,
        ledger_table: &str,
        older_than_millis: i64,
        limit: u32,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let bounded = limit.clamp(1, 10_000);
        let q_table = dialect.quote_identifier(ledger_table)?;
        let q_key = dialect.quote_identifier("partition_key")?;
        let q_tbl = dialect.quote_identifier("table_name")?;
        let q_codec = dialect.quote_identifier("compression_codec")?;
        let q_raw = dialect.quote_identifier("raw_bytes")?;
        let q_comp = dialect.quote_identifier("compressed_bytes")?;
        let q_ts = dialect.quote_identifier("compacted_at_millis")?;
        let p1 = dialect.placeholder(1);

        let cols = format!("{q_key}, {q_tbl}, {q_codec}, {q_raw}, {q_comp}, {q_ts}");
        let sql = match dialect {
            SqlDialect::Mssql => format!(
                "SELECT TOP ({bounded}) {cols} FROM {q_table} WHERE {q_ts} <= {p1} ORDER BY {q_ts} ASC"
            ),
            SqlDialect::Oracle => format!(
                "SELECT {cols} FROM {q_table} WHERE {q_ts} <= {p1} ORDER BY {q_ts} ASC FETCH FIRST {bounded} ROWS ONLY"
            ),
            SqlDialect::Sqlite
            | SqlDialect::Postgres
            | SqlDialect::MySql
            | SqlDialect::MariaDb => format!(
                "SELECT {cols} FROM {q_table} WHERE {q_ts} <= {p1} ORDER BY {q_ts} ASC LIMIT {bounded}"
            ),
        };
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(older_than_millis)],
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
    fn creates_columnar_tiers_ledger_ddl_across_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = ColumnarTierSqlCatalog::create_columnar_tiers_ledger_ddl(
                dialect,
                DEFAULT_COLUMNAR_TIERS_TABLE,
            )
            .expect("valid ledger ddl");
            assert!(ddl.contains("linda_columnar_tiers"), "{dialect:?}: {ddl}");
        }
        assert!(ColumnarTierSqlCatalog::create_columnar_tiers_ledger_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn renders_native_columnstore_and_lz4_page_compression_ddl_across_all_six_engines() {
        let mssql = ColumnarTierSqlCatalog::apply_columnar_cold_compression_ddl(
            SqlDialect::Mssql,
            "telemetry_archive",
            "recorded_at_ms",
        )
        .unwrap();
        assert!(mssql.contains("CLUSTERED COLUMNSTORE INDEX"), "{mssql}");

        let pg = ColumnarTierSqlCatalog::apply_columnar_cold_compression_ddl(
            SqlDialect::Postgres,
            "telemetry_archive",
            "recorded_at_ms",
        )
        .unwrap();
        assert!(pg.contains("SET COMPRESSION lz4"), "{pg}");

        let ora = ColumnarTierSqlCatalog::apply_columnar_cold_compression_ddl(
            SqlDialect::Oracle,
            "telemetry_archive",
            "recorded_at_ms",
        )
        .unwrap();
        assert!(ora.contains("ROW STORE COMPRESS ADVANCED"), "{ora}");

        for dialect in [SqlDialect::Sqlite, SqlDialect::MySql, SqlDialect::MariaDb] {
            let sql = ColumnarTierSqlCatalog::apply_columnar_cold_compression_ddl(
                dialect,
                "telemetry_archive",
                "recorded_at_ms",
            )
            .unwrap();
            assert!(!sql.is_empty());
        }
    }

    #[test]
    fn builds_parameterized_upsert_and_cold_tier_scan_queries_across_six_dialects() {
        let rec = ColdTierPartitionRecord {
            table_name: "telemetry_archive".to_owned(),
            partition_key: "2026_10".to_owned(),
            compression_codec: "COLUMNSTORE_ARCHIVE".to_owned(),
            raw_bytes: 104_857_600,
            compressed_bytes: 12_582_912,
            compacted_at_millis: 1_730_000_000_000,
        };
        for dialect in ALL_DIALECTS {
            let up = ColumnarTierSqlCatalog::upsert_tier_metadata_query(
                dialect,
                DEFAULT_COLUMNAR_TIERS_TABLE,
                &rec,
            )
            .expect("upsert");
            assert_eq!(up.params.len(), 6);

            let scan = ColumnarTierSqlCatalog::select_compacted_before_query(
                dialect,
                DEFAULT_COLUMNAR_TIERS_TABLE,
                1_730_100_000_000,
                50,
            )
            .expect("scan");
            assert_eq!(scan.params.len(), 1);
            assert!(scan.sql.contains("ORDER BY"));
        }
    }
}
