//! 6-engine content-addressed blob metadata and SHA-256 deduplication SQL catalog
//! (`linda_starter_data::blob_sql`).
//!
//! Pairs directly with [`linda_core::blob_storage::BlobStoragePort`], generating
//! dialect-native `linda_blob_objects` DDL, atomic upserts (`ON CONFLICT`,
//! `ON DUPLICATE KEY UPDATE`, `MERGE INTO`), and SHA-256 deduplication lookups
//! across `SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, and `Oracle`.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SortDirection, SqlValue};

/// Default SQL table storing content-addressed blob metadata.
pub const DEFAULT_BLOB_OBJECTS_TABLE: &str = "linda_blob_objects";

/// 6-engine SQL catalog for content-addressed blob metadata and deduplication.
pub struct BlobMetadataSqlCatalog;

impl BlobMetadataSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"object_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"sha256_hex\" TEXT NOT NULL, \
                 \"size_bytes\" INTEGER NOT NULL, \
                 \"content_type\" TEXT NOT NULL, \
                 \"etag\" TEXT NOT NULL, \
                 \"tenant_id\" TEXT, \
                 \"uploaded_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"object_key\" VARCHAR(512) PRIMARY KEY NOT NULL, \
                 \"sha256_hex\" CHAR(64) NOT NULL, \
                 \"size_bytes\" BIGINT NOT NULL, \
                 \"content_type\" VARCHAR(128) NOT NULL, \
                 \"etag\" VARCHAR(64) NOT NULL, \
                 \"tenant_id\" VARCHAR(64), \
                 \"uploaded_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `object_key` VARCHAR(512) PRIMARY KEY NOT NULL, \
                 `sha256_hex` CHAR(64) NOT NULL, \
                 `size_bytes` BIGINT NOT NULL, \
                 `content_type` VARCHAR(128) NOT NULL, \
                 `etag` VARCHAR(64) NOT NULL, \
                 `tenant_id` VARCHAR(64) NULL, \
                 `uploaded_at_millis` BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [object_key] NVARCHAR(512) PRIMARY KEY NOT NULL, \
                 [sha256_hex] CHAR(64) NOT NULL, \
                 [size_bytes] BIGINT NOT NULL, \
                 [content_type] NVARCHAR(128) NOT NULL, \
                 [etag] NVARCHAR(64) NOT NULL, \
                 [tenant_id] NVARCHAR(64) NULL, \
                 [uploaded_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"object_key\" VARCHAR2(512 CHAR) PRIMARY KEY NOT NULL, \
                 \"sha256_hex\" CHAR(64 CHAR) NOT NULL, \
                 \"size_bytes\" NUMBER(19) NOT NULL, \
                 \"content_type\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"etag\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR), \
                 \"uploaded_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an atomic 6-engine `UPSERT` (`ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE INTO`)
    /// persisting content-addressed blob metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_metadata_sql(
        dialect: SqlDialect,
        table_name: &str,
        object_key: &str,
        sha256_hex: &str,
        size_bytes: i64,
        content_type: &str,
        etag: &str,
        tenant_id: Option<&str>,
        uploaded_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "object_key")
            .value("object_key", object_key)
            .value("sha256_hex", sha256_hex)
            .value("size_bytes", size_bytes)
            .value("content_type", content_type)
            .value("etag", etag)
            .value(
                "tenant_id",
                tenant_id.map_or(SqlValue::Null, SqlValue::from),
            )
            .value("uploaded_at_millis", uploaded_at_millis)
            .build()
    }

    /// Looks up existing blob objects sharing `sha256_hex` for content-addressed deduplication.
    pub fn find_by_sha256_sql(
        dialect: SqlDialect,
        table_name: &str,
        sha256_hex: &str,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::select(dialect, table_name)
            .where_eq("sha256_hex", sha256_hex)
            .order_by("uploaded_at_millis", SortDirection::Asc)
            .paginate(limit.clamp(1, 100), 0)
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_metadata_catalog_generates_ddl_upserts_and_dedup_queries_for_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = BlobMetadataSqlCatalog::create_table_ddl(dialect, DEFAULT_BLOB_OBJECTS_TABLE)
                .expect("blob ddl");
            assert!(ddl.contains("sha256_hex"));

            let upsert = BlobMetadataSqlCatalog::upsert_metadata_sql(
                dialect,
                DEFAULT_BLOB_OBJECTS_TABLE,
                "tenants/acme/report.pdf",
                &"a".repeat(64),
                4096,
                "application/pdf",
                "\"0123456789abcdef0123456789abcdef\"",
                Some("acme"),
                1_700_000_000_000,
            )
            .expect("upsert");
            assert!(!upsert.sql.is_empty());

            let dedup = BlobMetadataSqlCatalog::find_by_sha256_sql(
                dialect,
                DEFAULT_BLOB_OBJECTS_TABLE,
                &"a".repeat(64),
                5,
            )
            .expect("dedup");
            assert!(dedup.sql.contains(&dialect.placeholder(1)));
        }
    }
}
