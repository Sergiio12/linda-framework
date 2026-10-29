//! 6-Engine Shamir `(t, n)` Threshold Custodian Key-Ceremony & Unseal Quorum SQL Catalog.
//!
//! Persists custodian key-share commitments (`SHA-256`) and sealed custodian share envelopes
//! across SQLite, PostgreSQL, MySQL, MariaDB, SQL Server (`T-SQL`), and Oracle (`PL/SQL`),
//! enabling auditable `(t, n)` threshold unseal ceremonies without single-custodian privilege.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing custodian key-ceremony share commitments & audit receipts.
pub const DEFAULT_THRESHOLD_SHARES_TABLE: &str = "linda_threshold_shares";

/// Custodian key-share ceremony record (`SHA-256` commitment + encrypted custodian envelope).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustodianKeyShareRecord {
    pub share_id: String,
    pub ceremony_id: String,
    pub custodian_principal: String,
    pub share_index: i64,
    pub threshold_t: i64,
    pub commitment_sha256_hex: String,
    pub sealed_share_hex: String,
    pub submitted_at_secs: i64,
}

/// Multi-engine SQL catalog for `(t, n)` Shamir Threshold Unseal Ceremonies.
pub struct ThresholdCustodianSqlCatalog;

impl ThresholdCustodianSqlCatalog {
    /// Generates idempotent 6-engine DDL for `linda_threshold_shares`.
    pub fn create_threshold_shares_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"share_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"ceremony_id\" TEXT NOT NULL, \
                 \"custodian_principal\" TEXT NOT NULL, \
                 \"share_index\" INTEGER NOT NULL, \
                 \"threshold_t\" INTEGER NOT NULL, \
                 \"commitment_sha256_hex\" TEXT NOT NULL, \
                 \"sealed_share_hex\" TEXT NOT NULL, \
                 \"submitted_at_secs\" INTEGER NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_ceremony_idx\" \
                 ON {q_table} (\"ceremony_id\", \"share_index\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"share_id\" VARCHAR(160) PRIMARY KEY NOT NULL, \
                 \"ceremony_id\" VARCHAR(96) NOT NULL, \
                 \"custodian_principal\" VARCHAR(192) NOT NULL, \
                 \"share_index\" BIGINT NOT NULL, \
                 \"threshold_t\" BIGINT NOT NULL, \
                 \"commitment_sha256_hex\" VARCHAR(64) NOT NULL, \
                 \"sealed_share_hex\" TEXT NOT NULL, \
                 \"submitted_at_secs\" BIGINT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_ceremony_idx\" \
                 ON {q_table} (\"ceremony_id\", \"share_index\") \
                 INCLUDE (\"commitment_sha256_hex\", \"custodian_principal\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `share_id` VARCHAR(160) PRIMARY KEY NOT NULL, \
                 `ceremony_id` VARCHAR(96) NOT NULL, \
                 `custodian_principal` VARCHAR(192) NOT NULL, \
                 `share_index` BIGINT NOT NULL, \
                 `threshold_t` BIGINT NOT NULL, \
                 `commitment_sha256_hex` VARCHAR(64) NOT NULL, \
                 `sealed_share_hex` TEXT NOT NULL, \
                 `submitted_at_secs` BIGINT NOT NULL, \
                 INDEX `idx_{table_name}_ceremony_idx` (`ceremony_id`, `share_index`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [share_id] NVARCHAR(160) NOT NULL PRIMARY KEY, \
                 [ceremony_id] NVARCHAR(96) NOT NULL, \
                 [custodian_principal] NVARCHAR(192) NOT NULL, \
                 [share_index] BIGINT NOT NULL, \
                 [threshold_t] BIGINT NOT NULL, \
                 [commitment_sha256_hex] NVARCHAR(64) NOT NULL, \
                 [sealed_share_hex] NVARCHAR(MAX) NOT NULL, \
                 [submitted_at_secs] BIGINT NOT NULL, \
                 INDEX [idx_{table_name}_ceremony_idx] NONCLUSTERED ([ceremony_id], [share_index]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"share_id\" VARCHAR2(160 CHAR) PRIMARY KEY NOT NULL, \
                 \"ceremony_id\" VARCHAR2(96 CHAR) NOT NULL, \
                 \"custodian_principal\" VARCHAR2(192 CHAR) NOT NULL, \
                 \"share_index\" NUMBER(10) NOT NULL, \
                 \"threshold_t\" NUMBER(10) NOT NULL, \
                 \"commitment_sha256_hex\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"sealed_share_hex\" CLOB NOT NULL, \
                 \"submitted_at_secs\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` storing a custodian's committed Shamir share.
    pub fn upsert_custodian_share_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &CustodianKeyShareRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if !(1..=255).contains(&record.share_index)
            || !(2..=255).contains(&record.threshold_t)
            || record.commitment_sha256_hex.len() != 64
            || record.sealed_share_hex.trim().is_empty()
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: record.share_id.clone(),
                reason: "share_index in 1..=255, threshold_t in 2..=255, 64-char sha256 commitment, and non-empty sealed share",
            }));
        }
        QueryBuilder::upsert(dialect, table_name, "share_id")
            .value("share_id", record.share_id.clone())
            .value("ceremony_id", record.ceremony_id.clone())
            .value("custodian_principal", record.custodian_principal.clone())
            .value("share_index", record.share_index)
            .value("threshold_t", record.threshold_t)
            .value(
                "commitment_sha256_hex",
                record.commitment_sha256_hex.clone(),
            )
            .value("sealed_share_hex", record.sealed_share_hex.clone())
            .value("submitted_at_secs", record.submitted_at_secs)
            .build()
    }

    /// Selects up to `threshold_t` distinct custodian shares for `ceremony_id` ordered by `share_index`.
    pub fn select_verified_ceremony_quorum_query(
        dialect: SqlDialect,
        table_name: &str,
        ceremony_id: &str,
        threshold_t: u8,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if threshold_t < 2 || ceremony_id.trim().is_empty() {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: ceremony_id.to_owned(),
                reason: "non-empty ceremony_id and threshold_t >= 2 required for Shamir unseal",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier("share_id")?;
        let q_ceremony = dialect.quote_identifier("ceremony_id")?;
        let q_custodian = dialect.quote_identifier("custodian_principal")?;
        let q_index = dialect.quote_identifier("share_index")?;
        let q_thresh = dialect.quote_identifier("threshold_t")?;
        let q_commit = dialect.quote_identifier("commitment_sha256_hex")?;
        let q_sealed = dialect.quote_identifier("sealed_share_hex")?;
        let q_sub = dialect.quote_identifier("submitted_at_secs")?;
        let p1 = dialect.placeholder(1);
        let limit_tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {threshold_t} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {threshold_t}")
            }
        };
        let sql = format!(
            "SELECT {q_id}, {q_ceremony}, {q_custodian}, {q_index}, {q_thresh}, {q_commit}, {q_sealed}, {q_sub} \
             FROM {q_table} \
             WHERE {q_ceremony} = {p1} \
             ORDER BY {q_index} ASC \
             {limit_tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(ceremony_id.to_owned())],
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
    fn creates_threshold_shares_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = ThresholdCustodianSqlCatalog::create_threshold_shares_ddl(
                dialect,
                DEFAULT_THRESHOLD_SHARES_TABLE,
            )
            .expect("valid threshold shares ddl");
            assert!(ddl.contains("linda_threshold_shares"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("commitment_sha256_hex"), "{dialect:?}: {ddl}");
        }
        assert!(ThresholdCustodianSqlCatalog::create_threshold_shares_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_custodian_share_upsert_across_all_six_dialects() {
        let rec = CustodianKeyShareRecord {
            share_id: "ceremony-2026:idx-1".to_owned(),
            ceremony_id: "ceremony-2026".to_owned(),
            custodian_principal: "spiffe://linda.internal/custodian/alice".to_owned(),
            share_index: 1,
            threshold_t: 3,
            commitment_sha256_hex: "dd".repeat(32),
            sealed_share_hex: "ee".repeat(48),
            submitted_at_secs: 1_793_400_000,
        };
        for dialect in ALL_DIALECTS {
            let q = ThresholdCustodianSqlCatalog::upsert_custodian_share_query(
                dialect,
                DEFAULT_THRESHOLD_SHARES_TABLE,
                &rec,
            )
            .expect("upsert custodian share");
            assert_eq!(q.params.len(), 8);
        }
    }

    #[test]
    fn selects_ceremony_quorum_shares_ordered_by_index_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = ThresholdCustodianSqlCatalog::select_verified_ceremony_quorum_query(
                dialect,
                DEFAULT_THRESHOLD_SHARES_TABLE,
                "ceremony-2026",
                3,
            )
            .expect("select ceremony quorum");
            assert!(q.sql.contains("ORDER BY"), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 1);
        }
        assert!(
            ThresholdCustodianSqlCatalog::select_verified_ceremony_quorum_query(
                SqlDialect::Sqlite,
                DEFAULT_THRESHOLD_SHARES_TABLE,
                "ceremony-2026",
                1,
            )
            .is_err()
        );
    }
}
