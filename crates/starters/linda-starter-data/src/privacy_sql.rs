//! 6-engine GDPR / ISO 27701 privacy consent & revocation SQL catalog
//! (`linda_starter_data::privacy_sql`).
//!
//! Covers SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and
//! Oracle Database with parameterized DDL, deterministic `consent_id` native `UPSERT`s,
//! Art. 7(3) revocation updates, and active-consent queries.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing GDPR consent receipts.
pub const DEFAULT_PRIVACY_CONSENTS_TABLE: &str = "linda_privacy_consents";

/// 6-engine SQL catalog for GDPR Art. 6 / Art. 7 consent lifecycle persistence.
pub struct PrivacyConsentSqlCatalog;

impl PrivacyConsentSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"consent_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"subject_id\" TEXT NOT NULL, \
                 \"purpose\" TEXT NOT NULL, \
                 \"legal_basis\" TEXT NOT NULL, \
                 \"policy_version\" TEXT NOT NULL, \
                 \"granted_at_secs\" INTEGER NOT NULL, \
                 \"expires_at_secs\" INTEGER, \
                 \"revoked_at_secs\" INTEGER)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"consent_id\" VARCHAR(256) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(64) NOT NULL, \
                 \"subject_id\" VARCHAR(128) NOT NULL, \
                 \"purpose\" VARCHAR(64) NOT NULL, \
                 \"legal_basis\" VARCHAR(32) NOT NULL, \
                 \"policy_version\" VARCHAR(32) NOT NULL, \
                 \"granted_at_secs\" BIGINT NOT NULL, \
                 \"expires_at_secs\" BIGINT, \
                 \"revoked_at_secs\" BIGINT)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `consent_id` VARCHAR(255) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `subject_id` VARCHAR(128) NOT NULL, \
                 `purpose` VARCHAR(64) NOT NULL, \
                 `legal_basis` VARCHAR(32) NOT NULL, \
                 `policy_version` VARCHAR(32) NOT NULL, \
                 `granted_at_secs` BIGINT NOT NULL, \
                 `expires_at_secs` BIGINT NULL, \
                 `revoked_at_secs` BIGINT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [consent_id] NVARCHAR(256) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(64) NOT NULL, \
                 [subject_id] NVARCHAR(128) NOT NULL, \
                 [purpose] NVARCHAR(64) NOT NULL, \
                 [legal_basis] NVARCHAR(32) NOT NULL, \
                 [policy_version] NVARCHAR(32) NOT NULL, \
                 [granted_at_secs] BIGINT NOT NULL, \
                 [expires_at_secs] BIGINT NULL, \
                 [revoked_at_secs] BIGINT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"consent_id\" VARCHAR2(256 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"subject_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"purpose\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"legal_basis\" VARCHAR2(32 CHAR) NOT NULL, \
                 \"policy_version\" VARCHAR2(32 CHAR) NOT NULL, \
                 \"granted_at_secs\" NUMBER(19) NOT NULL, \
                 \"expires_at_secs\" NUMBER(19), \
                 \"revoked_at_secs\" NUMBER(19))"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized native `UPSERT` (`ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE INTO`)
    /// recording or renewing GDPR consent for `(tenant_id, subject_id, purpose)`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_consent_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        subject_id: &str,
        purpose: &str,
        legal_basis: &str,
        policy_version: &str,
        granted_at_secs: i64,
        expires_at_secs: Option<i64>,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let consent_id = format!("{tenant_id}:{subject_id}:{purpose}");
        QueryBuilder::upsert(dialect, table_name, "consent_id")
            .value("consent_id", consent_id)
            .value("tenant_id", tenant_id)
            .value("subject_id", subject_id)
            .value("purpose", purpose)
            .value("legal_basis", legal_basis)
            .value("policy_version", policy_version)
            .value("granted_at_secs", SqlValue::Int64(granted_at_secs))
            .value(
                "expires_at_secs",
                expires_at_secs.map_or(SqlValue::Null, SqlValue::Int64),
            )
            .value("revoked_at_secs", SqlValue::Null)
            .build()
    }

    /// Marks consent withdrawn (`Art. 7(3)`) at `revoked_at_secs`.
    pub fn revoke_consent_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        subject_id: &str,
        purpose: &str,
        revoked_at_secs: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_rev = dialect.quote_identifier("revoked_at_secs")?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_sub = dialect.quote_identifier("subject_id")?;
        let q_purp = dialect.quote_identifier("purpose")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_rev} = {p1} \
                 WHERE {q_tenant} = {p2} AND {q_sub} = {p3} AND {q_purp} = {p4} AND {q_rev} IS NULL"
            ),
            params: vec![
                SqlValue::Int64(revoked_at_secs),
                SqlValue::from(tenant_id),
                SqlValue::from(subject_id),
                SqlValue::from(purpose),
            ],
        })
    }

    /// Selects all currently active (non-revoked, non-expired) consents for `(tenant_id, subject_id)`.
    pub fn select_active_consents_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        subject_id: &str,
        now_secs: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_sub = dialect.quote_identifier("subject_id")?;
        let q_rev = dialect.quote_identifier("revoked_at_secs")?;
        let q_exp = dialect.quote_identifier("expires_at_secs")?;
        let q_purp = dialect.quote_identifier("purpose")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT * FROM {q_table} \
                 WHERE {q_tenant} = {p1} AND {q_sub} = {p2} AND {q_rev} IS NULL \
                 AND ({q_exp} IS NULL OR {q_exp} > {p3}) ORDER BY {q_purp} ASC"
            ),
            params: vec![
                SqlValue::from(tenant_id),
                SqlValue::from(subject_id),
                SqlValue::Int64(now_secs),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_privacy_consent_ddl_upsert_revoke_and_active_lookup_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl =
                PrivacyConsentSqlCatalog::create_table_ddl(dialect, DEFAULT_PRIVACY_CONSENTS_TABLE)
                    .expect("valid ddl");
            assert!(ddl.contains("legal_basis"), "{dialect:?}: {ddl}");

            let upsert = PrivacyConsentSqlCatalog::upsert_consent_sql(
                dialect,
                DEFAULT_PRIVACY_CONSENTS_TABLE,
                "acme",
                "usr-7",
                "marketing.email",
                "CONSENT",
                "2026-v1",
                1_760_000_000,
                Some(1_800_000_000),
            )
            .expect("valid upsert");
            assert!(upsert.params.len() >= 9);

            let rev = PrivacyConsentSqlCatalog::revoke_consent_sql(
                dialect,
                DEFAULT_PRIVACY_CONSENTS_TABLE,
                "acme",
                "usr-7",
                "marketing.email",
                1_760_100_000,
            )
            .expect("valid revoke");
            assert_eq!(rev.params.len(), 4);

            let active = PrivacyConsentSqlCatalog::select_active_consents_sql(
                dialect,
                DEFAULT_PRIVACY_CONSENTS_TABLE,
                "acme",
                "usr-7",
                1_760_050_000,
            )
            .expect("valid active query");
            assert_eq!(active.params.len(), 3);
        }
    }
}
