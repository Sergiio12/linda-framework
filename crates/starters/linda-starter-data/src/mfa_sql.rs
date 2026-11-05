//! 6-engine MFA / RFC 6238 TOTP credential enrollment & atomic cluster-wide
//! step replay-guard SQL catalog (`linda_starter_data::mfa_sql`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing enrolled TOTP MFA credentials and replay watermarks.
pub const DEFAULT_MFA_CREDENTIALS_TABLE: &str = "linda_mfa_credentials";

/// 6-engine SQL catalog for TOTP MFA enrollment and cluster-wide anti-replay watermarks.
pub struct MfaEnrollmentSqlCatalog;

impl MfaEnrollmentSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"subject_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT, \
                 \"encrypted_secret\" TEXT NOT NULL, \
                 \"algorithm\" TEXT NOT NULL DEFAULT 'SHA1', \
                 \"digits\" INTEGER NOT NULL DEFAULT 6, \
                 \"enabled\" INTEGER NOT NULL DEFAULT 1, \
                 \"last_used_step\" INTEGER, \
                 \"enrolled_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"subject_id\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(64), \
                 \"encrypted_secret\" TEXT NOT NULL, \
                 \"algorithm\" VARCHAR(16) NOT NULL DEFAULT 'SHA1', \
                 \"digits\" SMALLINT NOT NULL DEFAULT 6, \
                 \"enabled\" SMALLINT NOT NULL DEFAULT 1, \
                 \"last_used_step\" BIGINT, \
                 \"enrolled_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `subject_id` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(64) NULL, \
                 `encrypted_secret` TEXT NOT NULL, \
                 `algorithm` VARCHAR(16) NOT NULL DEFAULT 'SHA1', \
                 `digits` SMALLINT NOT NULL DEFAULT 6, \
                 `enabled` SMALLINT NOT NULL DEFAULT 1, \
                 `last_used_step` BIGINT NULL, \
                 `enrolled_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [subject_id] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(64) NULL, \
                 [encrypted_secret] NVARCHAR(MAX) NOT NULL, \
                 [algorithm] NVARCHAR(16) NOT NULL DEFAULT N'SHA1', \
                 [digits] SMALLINT NOT NULL DEFAULT 6, \
                 [enabled] SMALLINT NOT NULL DEFAULT 1, \
                 [last_used_step] BIGINT NULL, \
                 [enrolled_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"subject_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR), \
                 \"encrypted_secret\" CLOB NOT NULL, \
                 \"algorithm\" VARCHAR2(16 CHAR) DEFAULT 'SHA1' NOT NULL, \
                 \"digits\" NUMBER(5) DEFAULT 6 NOT NULL, \
                 \"enabled\" NUMBER(5) DEFAULT 1 NOT NULL, \
                 \"last_used_step\" NUMBER(19), \
                 \"enrolled_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized native `UPSERT` (`ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE INTO`)
    /// enrolling or rotating a subject's encrypted TOTP secret.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_enrollment_sql(
        dialect: SqlDialect,
        table_name: &str,
        subject_id: &str,
        tenant_id: Option<&str>,
        encrypted_secret: &str,
        algorithm: &str,
        digits: i64,
        enrolled_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "subject_id")
            .value("subject_id", subject_id)
            .value(
                "tenant_id",
                tenant_id.map_or(SqlValue::Null, SqlValue::from),
            )
            .value("encrypted_secret", encrypted_secret)
            .value("algorithm", algorithm)
            .value("digits", SqlValue::Int64(digits))
            .value("enabled", SqlValue::Int64(1))
            .value("enrolled_at_millis", SqlValue::Int64(enrolled_at_millis))
            .build()
    }

    /// Selects an enabled MFA credential row for `subject_id`.
    pub fn select_active_enrollment_sql(
        dialect: SqlDialect,
        table_name: &str,
        subject_id: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_sub = dialect.quote_identifier("subject_id")?;
        let q_en = dialect.quote_identifier("enabled")?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!("SELECT * FROM {q_table} WHERE {q_sub} = {p1} AND {q_en} = 1"),
            params: vec![SqlValue::from(subject_id)],
        })
    }

    /// Atomic compare-and-advance TOTP step watermark (`rows_affected == 1` iff `time_step`
    /// is strictly newer than any previously redeemed step across all cluster instances).
    pub fn claim_totp_step_sql(
        dialect: SqlDialect,
        table_name: &str,
        subject_id: &str,
        time_step: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_sub = dialect.quote_identifier("subject_id")?;
        let q_en = dialect.quote_identifier("enabled")?;
        let q_step = dialect.quote_identifier("last_used_step")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_step} = {p1} \
                 WHERE {q_sub} = {p2} AND {q_en} = 1 AND ({q_step} IS NULL OR {q_step} < {p3})"
            ),
            params: vec![
                SqlValue::Int64(time_step),
                SqlValue::from(subject_id),
                SqlValue::Int64(time_step),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_mfa_enrollment_ddl_upsert_and_atomic_step_watermark_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl =
                MfaEnrollmentSqlCatalog::create_table_ddl(dialect, DEFAULT_MFA_CREDENTIALS_TABLE)
                    .expect("mfa ddl");
            assert!(ddl.contains("last_used_step"));

            let ups = MfaEnrollmentSqlCatalog::upsert_enrollment_sql(
                dialect,
                DEFAULT_MFA_CREDENTIALS_TABLE,
                "usr-7",
                Some("acme"),
                "dpapi:AQAAANCMnd8BFdERjHoAwE...",
                "SHA1",
                6,
                1_760_000_000_000,
            )
            .expect("mfa upsert");
            assert!(ups.params.len() >= 7);

            let sel = MfaEnrollmentSqlCatalog::select_active_enrollment_sql(
                dialect,
                DEFAULT_MFA_CREDENTIALS_TABLE,
                "usr-7",
            )
            .expect("mfa select");
            assert!(sel.sql.contains("= 1"));

            let claim = MfaEnrollmentSqlCatalog::claim_totp_step_sql(
                dialect,
                DEFAULT_MFA_CREDENTIALS_TABLE,
                "usr-7",
                58_666_667,
            )
            .expect("mfa claim step");
            assert_eq!(claim.params.len(), 3);
            assert!(claim.sql.contains("IS NULL OR"));
        }
    }
}
