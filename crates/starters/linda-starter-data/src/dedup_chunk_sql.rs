//! 6-Engine FastCDC Content-Addressed Deduplication Chunk Manifest & Reference-Count GC SQL Catalog
//! (`dedup_chunk_sql`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing SHA-256 content-addressed deduplication chunks & reference counts.
pub const DEFAULT_DEDUP_CHUNKS_TABLE: &str = "linda_dedup_chunks";

/// Metadata record for one content-addressed deduplication chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupChunkManifestRecord {
    pub chunk_sha256: String,
    pub byte_length: i64,
    pub ref_count: i64,
    pub storage_uri: String,
    pub compression_codec: String,
    pub updated_at_secs: i64,
}

/// Multi-engine SQL catalog for FastCDC content-addressed deduplication manifests and orphan GC.
pub struct DedupChunkSqlCatalog;

impl DedupChunkSqlCatalog {
    /// Generates idempotent 6-engine DDL for `linda_dedup_chunks`.
    pub fn create_dedup_chunks_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"chunk_sha256\" TEXT PRIMARY KEY NOT NULL, \
                 \"byte_length\" INTEGER NOT NULL, \
                 \"ref_count\" INTEGER NOT NULL, \
                 \"storage_uri\" TEXT NOT NULL, \
                 \"compression_codec\" TEXT NOT NULL, \
                 \"updated_at_secs\" INTEGER NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_gc\" \
                 ON {q_table} (\"ref_count\", \"updated_at_secs\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"chunk_sha256\" CHAR(64) PRIMARY KEY NOT NULL, \
                 \"byte_length\" BIGINT NOT NULL, \
                 \"ref_count\" BIGINT NOT NULL, \
                 \"storage_uri\" VARCHAR(512) NOT NULL, \
                 \"compression_codec\" VARCHAR(32) NOT NULL, \
                 \"updated_at_secs\" BIGINT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_gc\" \
                 ON {q_table} (\"ref_count\", \"updated_at_secs\") INCLUDE (\"byte_length\", \"storage_uri\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `chunk_sha256` CHAR(64) PRIMARY KEY NOT NULL, \
                 `byte_length` BIGINT NOT NULL, \
                 `ref_count` BIGINT NOT NULL, \
                 `storage_uri` VARCHAR(512) NOT NULL, \
                 `compression_codec` VARCHAR(32) NOT NULL, \
                 `updated_at_secs` BIGINT NOT NULL, \
                 INDEX `idx_{table_name}_gc` (`ref_count`, `updated_at_secs`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [chunk_sha256] CHAR(64) NOT NULL PRIMARY KEY, \
                 [byte_length] BIGINT NOT NULL, \
                 [ref_count] BIGINT NOT NULL, \
                 [storage_uri] NVARCHAR(512) NOT NULL, \
                 [compression_codec] NVARCHAR(32) NOT NULL, \
                 [updated_at_secs] BIGINT NOT NULL, \
                 INDEX [idx_{table_name}_gc] NONCLUSTERED ([ref_count], [updated_at_secs]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"chunk_sha256\" CHAR(64 CHAR) PRIMARY KEY NOT NULL, \
                 \"byte_length\" NUMBER(19) NOT NULL, \
                 \"ref_count\" NUMBER(19) NOT NULL, \
                 \"storage_uri\" VARCHAR2(512 CHAR) NOT NULL, \
                 \"compression_codec\" VARCHAR2(32 CHAR) NOT NULL, \
                 \"updated_at_secs\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` registering or updating a deduplicated chunk row.
    pub fn upsert_chunk_manifest_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &DedupChunkManifestRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "chunk_sha256")
            .value("chunk_sha256", record.chunk_sha256.clone())
            .value("byte_length", record.byte_length)
            .value("ref_count", record.ref_count)
            .value("storage_uri", record.storage_uri.clone())
            .value("compression_codec", record.compression_codec.clone())
            .value("updated_at_secs", record.updated_at_secs)
            .build()
    }

    /// Selects unreferenced (`ref_count <= 0`) content-addressed chunks older than
    /// `grace_before_epoch_secs` for zero-downtime mark-and-sweep garbage collection.
    pub fn select_unreferenced_orphan_chunks_query(
        dialect: SqlDialect,
        table_name: &str,
        grace_before_epoch_secs: i64,
        limit: u32,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if grace_before_epoch_secs < 0 || limit == 0 || limit > 10_000 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: limit.to_string(),
                reason: "grace_before_epoch_secs >= 0 and limit in 1..=10000",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_sha = dialect.quote_identifier("chunk_sha256")?;
        let q_uri = dialect.quote_identifier("storage_uri")?;
        let q_bytes = dialect.quote_identifier("byte_length")?;
        let q_rc = dialect.quote_identifier("ref_count")?;
        let q_ts = dialect.quote_identifier("updated_at_secs")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let limit_tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };

        let sql = format!(
            "SELECT {q_sha}, {q_uri}, {q_bytes} \
             FROM {q_table} \
             WHERE {q_rc} <= {p1} AND {q_ts} <= {p2} \
             ORDER BY {q_ts} ASC, {q_sha} ASC \
             {limit_tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(0), SqlValue::Int64(grace_before_epoch_secs)],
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
    fn creates_dedup_chunks_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl =
                DedupChunkSqlCatalog::create_dedup_chunks_ddl(dialect, DEFAULT_DEDUP_CHUNKS_TABLE)
                    .expect("valid dedup chunks ddl");
            assert!(ddl.contains("linda_dedup_chunks"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("ref_count"), "{dialect:?}: {ddl}");
        }
        assert!(DedupChunkSqlCatalog::create_dedup_chunks_ddl(
            SqlDialect::Oracle,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_dedup_chunk_upsert_across_all_six_dialects() {
        let rec = DedupChunkManifestRecord {
            chunk_sha256: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"
                .to_owned(),
            byte_length: 8192,
            ref_count: 4,
            storage_uri: "s3://linda-cas/ab/cd/abcdef".to_owned(),
            compression_codec: "zstd-3".to_owned(),
            updated_at_secs: 1_793_280_000,
        };
        for dialect in ALL_DIALECTS {
            let q = DedupChunkSqlCatalog::upsert_chunk_manifest_query(
                dialect,
                DEFAULT_DEDUP_CHUNKS_TABLE,
                &rec,
            )
            .expect("upsert");
            assert_eq!(q.params.len(), 6);
        }
    }

    #[test]
    fn builds_orphan_chunk_gc_sweep_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = DedupChunkSqlCatalog::select_unreferenced_orphan_chunks_query(
                dialect,
                DEFAULT_DEDUP_CHUNKS_TABLE,
                1_793_200_000,
                100,
            )
            .expect("orphan gc sweep");
            assert!(q.sql.contains("<="), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 2);
        }
        assert!(
            DedupChunkSqlCatalog::select_unreferenced_orphan_chunks_query(
                SqlDialect::Postgres,
                DEFAULT_DEDUP_CHUNKS_TABLE,
                -1,
                0,
            )
            .is_err()
        );
    }
}
