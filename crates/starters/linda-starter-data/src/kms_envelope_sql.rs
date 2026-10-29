//! 6-Engine ChaCha20-Poly1305 Envelope KMS Wrapped-DEK & Key-Rotation SQL Catalog (`kms_envelope_sql`).
//!
//! Persists versioned Key-Encryption-Key (`KEK`) wrapped Data Encryption Keys (`DEK`) across
//! SQLite, PostgreSQL, MySQL, MariaDB, SQL Server (`T-SQL`), and Oracle (`PL/SQL`), enabling
//! zero-downtime `O(1)` background KEK re-wrapping sweeps without decrypting bulk ciphertext.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing versioned KEK-wrapped Data Encryption Keys (`DEK`) & rewrap metadata.
pub const DEFAULT_KMS_ENVELOPES_TABLE: &str = "linda_kms_envelopes";

/// Metadata record for one envelope-encrypted object's wrapped DEK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrappedDekMetadataRecord {
    pub resource_id: String,
    pub tenant_id: String,
    pub kek_version: i64,
    pub wrapped_dek_hex: String,
    pub dek_nonce_hex: String,
    pub dek_tag_hex: String,
    pub rotated_at_secs: i64,
}

/// Multi-engine SQL catalog for Envelope KMS DEK persistence and background KEK rotation sweeps.
pub struct EnvelopeKeyVaultSqlCatalog;

impl EnvelopeKeyVaultSqlCatalog {
    /// Generates idempotent 6-engine DDL for `linda_kms_envelopes`.
    pub fn create_kms_envelopes_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"resource_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"kek_version\" INTEGER NOT NULL, \
                 \"wrapped_dek_hex\" TEXT NOT NULL, \
                 \"dek_nonce_hex\" TEXT NOT NULL, \
                 \"dek_tag_hex\" TEXT NOT NULL, \
                 \"rotated_at_secs\" INTEGER NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_kek_ver\" \
                 ON {q_table} (\"kek_version\", \"rotated_at_secs\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"resource_id\" VARCHAR(192) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(96) NOT NULL, \
                 \"kek_version\" BIGINT NOT NULL, \
                 \"wrapped_dek_hex\" VARCHAR(128) NOT NULL, \
                 \"dek_nonce_hex\" VARCHAR(48) NOT NULL, \
                 \"dek_tag_hex\" VARCHAR(64) NOT NULL, \
                 \"rotated_at_secs\" BIGINT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_kek_ver\" \
                 ON {q_table} (\"kek_version\", \"rotated_at_secs\") \
                 INCLUDE (\"tenant_id\", \"wrapped_dek_hex\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `resource_id` VARCHAR(192) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(96) NOT NULL, \
                 `kek_version` BIGINT NOT NULL, \
                 `wrapped_dek_hex` VARCHAR(128) NOT NULL, \
                 `dek_nonce_hex` VARCHAR(48) NOT NULL, \
                 `dek_tag_hex` VARCHAR(64) NOT NULL, \
                 `rotated_at_secs` BIGINT NOT NULL, \
                 INDEX `idx_{table_name}_kek_ver` (`kek_version`, `rotated_at_secs`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [resource_id] NVARCHAR(192) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(96) NOT NULL, \
                 [kek_version] BIGINT NOT NULL, \
                 [wrapped_dek_hex] NVARCHAR(128) NOT NULL, \
                 [dek_nonce_hex] NVARCHAR(48) NOT NULL, \
                 [dek_tag_hex] NVARCHAR(64) NOT NULL, \
                 [rotated_at_secs] BIGINT NOT NULL, \
                 INDEX [idx_{table_name}_kek_ver] NONCLUSTERED ([kek_version], [rotated_at_secs]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"resource_id\" VARCHAR2(192 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(96 CHAR) NOT NULL, \
                 \"kek_version\" NUMBER(19) NOT NULL, \
                 \"wrapped_dek_hex\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"dek_nonce_hex\" VARCHAR2(48 CHAR) NOT NULL, \
                 \"dek_tag_hex\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"rotated_at_secs\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` storing or re-wrapping an envelope DEK record.
    pub fn upsert_wrapped_dek_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &WrappedDekMetadataRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if record.kek_version <= 0
            || record.wrapped_dek_hex.len() != 64
            || record.dek_nonce_hex.len() != 24
            || record.dek_tag_hex.len() != 32
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: record.resource_id.clone(),
                reason: "positive kek_version and hex lengths (dek=64, nonce=24, tag=32)",
            }));
        }
        QueryBuilder::upsert(dialect, table_name, "resource_id")
            .value("resource_id", record.resource_id.clone())
            .value("tenant_id", record.tenant_id.clone())
            .value("kek_version", record.kek_version)
            .value("wrapped_dek_hex", record.wrapped_dek_hex.clone())
            .value("dek_nonce_hex", record.dek_nonce_hex.clone())
            .value("dek_tag_hex", record.dek_tag_hex.clone())
            .value("rotated_at_secs", record.rotated_at_secs)
            .build()
    }

    /// Selects envelopes encrypted under `kek_version < active_kek_version` for `O(1)` DEK re-wrapping.
    pub fn select_stale_kek_envelopes_for_rewrap_query(
        dialect: SqlDialect,
        table_name: &str,
        active_kek_version: i64,
        limit: u32,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if active_kek_version <= 0 || limit == 0 || limit > 5_000 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: table_name.to_owned(),
                reason: "active_kek_version >= 1 and limit in 1..=5000",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_res = dialect.quote_identifier("resource_id")?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_kek = dialect.quote_identifier("kek_version")?;
        let q_dek = dialect.quote_identifier("wrapped_dek_hex")?;
        let q_nonce = dialect.quote_identifier("dek_nonce_hex")?;
        let q_tag = dialect.quote_identifier("dek_tag_hex")?;
        let q_rot = dialect.quote_identifier("rotated_at_secs")?;
        let p1 = dialect.placeholder(1);

        let limit_tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };

        let sql = format!(
            "SELECT {q_res}, {q_tenant}, {q_kek}, {q_dek}, {q_nonce}, {q_tag} \
             FROM {q_table} \
             WHERE {q_kek} < {p1} \
             ORDER BY {q_rot} ASC, {q_res} ASC \
             {limit_tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(active_kek_version)],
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
    fn creates_kms_envelopes_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = EnvelopeKeyVaultSqlCatalog::create_kms_envelopes_ddl(
                dialect,
                DEFAULT_KMS_ENVELOPES_TABLE,
            )
            .expect("valid kms envelopes ddl");
            assert!(ddl.contains("linda_kms_envelopes"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("kek_version"), "{dialect:?}: {ddl}");
        }
        assert!(EnvelopeKeyVaultSqlCatalog::create_kms_envelopes_ddl(
            SqlDialect::Mssql,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_wrapped_dek_upsert_across_all_six_dialects() {
        let rec = WrappedDekMetadataRecord {
            resource_id: "invoice:9001".to_owned(),
            tenant_id: "acme-eu".to_owned(),
            kek_version: 2,
            wrapped_dek_hex: "aa".repeat(32),
            dek_nonce_hex: "bb".repeat(12),
            dek_tag_hex: "cc".repeat(16),
            rotated_at_secs: 1_793_300_000,
        };
        for dialect in ALL_DIALECTS {
            let q = EnvelopeKeyVaultSqlCatalog::upsert_wrapped_dek_query(
                dialect,
                DEFAULT_KMS_ENVELOPES_TABLE,
                &rec,
            )
            .expect("upsert");
            assert_eq!(q.params.len(), 7);
        }
    }

    #[test]
    fn selects_stale_kek_envelopes_for_background_rewrap_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = EnvelopeKeyVaultSqlCatalog::select_stale_kek_envelopes_for_rewrap_query(
                dialect,
                DEFAULT_KMS_ENVELOPES_TABLE,
                3,
                50,
            )
            .expect("select stale kek");
            assert!(q.sql.contains('<'), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 1);
        }
        assert!(
            EnvelopeKeyVaultSqlCatalog::select_stale_kek_envelopes_for_rewrap_query(
                SqlDialect::Postgres,
                DEFAULT_KMS_ENVELOPES_TABLE,
                0,
                50,
            )
            .is_err()
        );
    }
}
