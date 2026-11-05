//! 6-Engine Reed-Solomon `(k + m)` Erasure-Coded Cold-Storage Shard Manifest & Repair SQL Catalog
//! (`erasure_shard_sql`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing Reed-Solomon `(k + m)` shard stripe manifests.
pub const DEFAULT_ERASURE_SHARDS_TABLE: &str = "linda_erasure_shards";

/// Metadata record for one Reed-Solomon shard in a `(k + m)` stripe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErasureStripeManifestRecord {
    pub shard_id: String,
    pub object_key: String,
    pub shard_idx: i64,
    pub data_k: i64,
    pub parity_m: i64,
    pub shard_bytes: i64,
    pub sha256_hex: String,
    pub storage_zone: String,
    pub status: String,
}

/// Multi-engine SQL catalog for Reed-Solomon `(k + m)` shard manifests and degraded-stripe sweeps.
pub struct ErasureShardSqlCatalog;

impl ErasureShardSqlCatalog {
    /// Generates idempotent 6-engine DDL for `linda_erasure_shards`.
    pub fn create_erasure_shards_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"shard_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"object_key\" TEXT NOT NULL, \
                 \"shard_idx\" INTEGER NOT NULL, \
                 \"data_k\" INTEGER NOT NULL, \
                 \"parity_m\" INTEGER NOT NULL, \
                 \"shard_bytes\" INTEGER NOT NULL, \
                 \"sha256_hex\" TEXT NOT NULL, \
                 \"storage_zone\" TEXT NOT NULL, \
                 \"status\" TEXT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_stripe\" \
                 ON {q_table} (\"object_key\", \"status\", \"storage_zone\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"shard_id\" VARCHAR(255) PRIMARY KEY NOT NULL, \
                 \"object_key\" VARCHAR(192) NOT NULL, \
                 \"shard_idx\" INTEGER NOT NULL, \
                 \"data_k\" INTEGER NOT NULL, \
                 \"parity_m\" INTEGER NOT NULL, \
                 \"shard_bytes\" BIGINT NOT NULL, \
                 \"sha256_hex\" CHAR(64) NOT NULL, \
                 \"storage_zone\" VARCHAR(64) NOT NULL, \
                 \"status\" VARCHAR(32) NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_stripe\" \
                 ON {q_table} (\"object_key\", \"status\") INCLUDE (\"storage_zone\", \"shard_idx\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `shard_id` VARCHAR(255) PRIMARY KEY NOT NULL, \
                 `object_key` VARCHAR(192) NOT NULL, \
                 `shard_idx` INT NOT NULL, \
                 `data_k` INT NOT NULL, \
                 `parity_m` INT NOT NULL, \
                 `shard_bytes` BIGINT NOT NULL, \
                 `sha256_hex` CHAR(64) NOT NULL, \
                 `storage_zone` VARCHAR(64) NOT NULL, \
                 `status` VARCHAR(32) NOT NULL, \
                 INDEX `idx_{table_name}_stripe` (`object_key`, `status`, `storage_zone`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [shard_id] NVARCHAR(255) NOT NULL PRIMARY KEY, \
                 [object_key] NVARCHAR(192) NOT NULL, \
                 [shard_idx] INT NOT NULL, \
                 [data_k] INT NOT NULL, \
                 [parity_m] INT NOT NULL, \
                 [shard_bytes] BIGINT NOT NULL, \
                 [sha256_hex] CHAR(64) NOT NULL, \
                 [storage_zone] NVARCHAR(64) NOT NULL, \
                 [status] NVARCHAR(32) NOT NULL, \
                 INDEX [idx_{table_name}_stripe] NONCLUSTERED ([object_key], [status], [storage_zone]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"shard_id\" VARCHAR2(255 CHAR) PRIMARY KEY NOT NULL, \
                 \"object_key\" VARCHAR2(192 CHAR) NOT NULL, \
                 \"shard_idx\" NUMBER(10) NOT NULL, \
                 \"data_k\" NUMBER(10) NOT NULL, \
                 \"parity_m\" NUMBER(10) NOT NULL, \
                 \"shard_bytes\" NUMBER(19) NOT NULL, \
                 \"sha256_hex\" CHAR(64 CHAR) NOT NULL, \
                 \"storage_zone\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"status\" VARCHAR2(32 CHAR) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` registering or repairing a shard manifest row.
    pub fn upsert_shard_manifest_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &ErasureStripeManifestRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "shard_id")
            .value("shard_id", record.shard_id.clone())
            .value("object_key", record.object_key.clone())
            .value("shard_idx", record.shard_idx)
            .value("data_k", record.data_k)
            .value("parity_m", record.parity_m)
            .value("shard_bytes", record.shard_bytes)
            .value("sha256_hex", record.sha256_hex.clone())
            .value("storage_zone", record.storage_zone.clone())
            .value("status", record.status.clone())
            .build()
    }

    /// Scans `HEALTHY` shard stripes that have fewer than `expected_total_shards` surviving replicas
    /// (`HAVING COUNT(*) < ?`), queuing proactive Reed-Solomon background repair.
    pub fn select_degraded_stripes_query(
        dialect: SqlDialect,
        table_name: &str,
        expected_total_shards: i64,
        limit: u32,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if expected_total_shards < 3 || limit == 0 || limit > 10_000 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: limit.to_string(),
                reason: "expected_total_shards >= 3 and limit in 1..=10000",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_obj = dialect.quote_identifier("object_key")?;
        let q_status = dialect.quote_identifier("status")?;
        let q_cnt = dialect.quote_identifier("healthy_shards")?;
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
            "SELECT {q_obj}, COUNT(*) AS {q_cnt} \
             FROM {q_table} \
             WHERE {q_status} = {p1} \
             GROUP BY {q_obj} \
             HAVING COUNT(*) < {p2} \
             ORDER BY COUNT(*) ASC, {q_obj} ASC \
             {limit_tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text("HEALTHY".to_owned()),
                SqlValue::Int64(expected_total_shards),
            ],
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
    fn creates_erasure_shards_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = ErasureShardSqlCatalog::create_erasure_shards_ddl(
                dialect,
                DEFAULT_ERASURE_SHARDS_TABLE,
            )
            .expect("valid erasure shards ddl");
            assert!(ddl.contains("linda_erasure_shards"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("storage_zone"), "{dialect:?}: {ddl}");
        }
        assert!(ErasureShardSqlCatalog::create_erasure_shards_ddl(
            SqlDialect::Mssql,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_erasure_shard_upsert_across_all_six_dialects() {
        let rec = ErasureStripeManifestRecord {
            shard_id: "sstable-0091#shard-03".to_owned(),
            object_key: "sstable-0091".to_owned(),
            shard_idx: 3,
            data_k: 6,
            parity_m: 3,
            shard_bytes: 1_048_576,
            sha256_hex: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                .to_owned(),
            storage_zone: "eu-south-2a".to_owned(),
            status: "HEALTHY".to_owned(),
        };
        for dialect in ALL_DIALECTS {
            let q = ErasureShardSqlCatalog::upsert_shard_manifest_query(
                dialect,
                DEFAULT_ERASURE_SHARDS_TABLE,
                &rec,
            )
            .expect("upsert");
            assert_eq!(q.params.len(), 9);
        }
    }

    #[test]
    fn builds_degraded_stripes_having_count_sweep_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = ErasureShardSqlCatalog::select_degraded_stripes_query(
                dialect,
                DEFAULT_ERASURE_SHARDS_TABLE,
                9,
                50,
            )
            .expect("degraded sweep");
            assert!(
                q.sql.contains("HAVING COUNT(*) <"),
                "{dialect:?}: {}",
                q.sql
            );
            assert_eq!(q.params.len(), 2);
        }
        assert!(ErasureShardSqlCatalog::select_degraded_stripes_query(
            SqlDialect::Postgres,
            DEFAULT_ERASURE_SHARDS_TABLE,
            2,
            0,
        )
        .is_err());
    }
}
