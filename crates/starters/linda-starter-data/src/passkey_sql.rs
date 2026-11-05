//! 6-engine W3C WebAuthn / FIDO2 Passkey Credential & Clone-Detection SQL Catalog
//! (`linda_starter_data::passkey_sql`).
//!
//! Persists passwordless FIDO2 / Passkey credentials across SQLite, PostgreSQL, MySQL,
//! MariaDB, Microsoft SQL Server, and Oracle Database, providing atomic monotonic
//! `sign_count` compare-and-swap (`UPDATE ... WHERE sign_count = 0 OR sign_count < ?`)
//! so cloned hardware/software authenticators are caught immediately across cluster nodes.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing FIDO2 / WebAuthn passkey credentials.
pub const DEFAULT_PASSKEY_CREDENTIALS_TABLE: &str = "linda_passkey_credentials";

/// 6-engine SQL catalog for WebAuthn / FIDO2 Passkey persistence and clone detection.
pub struct PasskeySqlCatalog;

impl PasskeySqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL across all 6 enterprise SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"credential_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"subject_id\" TEXT NOT NULL, \
                 \"public_key_cose_b64\" TEXT NOT NULL, \
                 \"sign_count\" INTEGER NOT NULL DEFAULT 0, \
                 \"backup_eligible\" INTEGER NOT NULL DEFAULT 0, \
                 \"created_at_millis\" INTEGER NOT NULL, \
                 \"last_used_at_millis\" INTEGER)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"credential_id\" VARCHAR(256) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(64) NOT NULL, \
                 \"subject_id\" VARCHAR(128) NOT NULL, \
                 \"public_key_cose_b64\" TEXT NOT NULL, \
                 \"sign_count\" BIGINT NOT NULL DEFAULT 0, \
                 \"backup_eligible\" SMALLINT NOT NULL DEFAULT 0, \
                 \"created_at_millis\" BIGINT NOT NULL, \
                 \"last_used_at_millis\" BIGINT)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `credential_id` VARCHAR(255) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `subject_id` VARCHAR(128) NOT NULL, \
                 `public_key_cose_b64` TEXT NOT NULL, \
                 `sign_count` BIGINT NOT NULL DEFAULT 0, \
                 `backup_eligible` SMALLINT NOT NULL DEFAULT 0, \
                 `created_at_millis` BIGINT NOT NULL, \
                 `last_used_at_millis` BIGINT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [credential_id] NVARCHAR(256) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(64) NOT NULL, \
                 [subject_id] NVARCHAR(128) NOT NULL, \
                 [public_key_cose_b64] NVARCHAR(MAX) NOT NULL, \
                 [sign_count] BIGINT NOT NULL DEFAULT 0, \
                 [backup_eligible] SMALLINT NOT NULL DEFAULT 0, \
                 [created_at_millis] BIGINT NOT NULL, \
                 [last_used_at_millis] BIGINT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"credential_id\" VARCHAR2(256 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"subject_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"public_key_cose_b64\" CLOB NOT NULL, \
                 \"sign_count\" NUMBER(19) DEFAULT 0 NOT NULL, \
                 \"backup_eligible\" NUMBER(5) DEFAULT 0 NOT NULL, \
                 \"created_at_millis\" NUMBER(19) NOT NULL, \
                 \"last_used_at_millis\" NUMBER(19))"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a newly registered FIDO2 passkey credential.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_credential_sql(
        dialect: SqlDialect,
        table_name: &str,
        credential_id: &str,
        tenant_id: &str,
        subject_id: &str,
        public_key_cose_b64: &str,
        sign_count: i64,
        backup_eligible: bool,
        created_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "credential_id",
                "tenant_id",
                "subject_id",
                "public_key_cose_b64",
                "sign_count",
                "backup_eligible",
                "created_at_millis",
            ])
            .row([
                SqlValue::from(credential_id),
                SqlValue::from(tenant_id),
                SqlValue::from(subject_id),
                SqlValue::from(public_key_cose_b64),
                SqlValue::Int64(sign_count),
                SqlValue::Int64(i64::from(backup_eligible)),
                SqlValue::Int64(created_at_millis),
            ])
            .build()
    }

    /// Lists all active passkey credentials bound to `(tenant_id, subject_id)`.
    pub fn select_subject_credentials_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        subject_id: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::select(dialect, table_name)
            .where_eq("tenant_id", tenant_id)
            .where_eq("subject_id", subject_id)
            .build()
    }

    /// Atomic monotonic `sign_count` CAS advance (`0` affected rows indicates a replayed/cloned passkey).
    pub fn advance_sign_count_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        credential_id: &str,
        new_sign_count: i64,
        used_at_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_sc = dialect.quote_identifier("sign_count")?;
        let q_last = dialect.quote_identifier("last_used_at_millis")?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_cred = dialect.quote_identifier("credential_id")?;

        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_sc} = {p1}, {q_last} = {p2} \
                 WHERE {q_tenant} = {p3} AND {q_cred} = {p4} AND ({q_sc} = 0 OR {q_sc} < {p5})"
            ),
            params: vec![
                SqlValue::Int64(new_sign_count),
                SqlValue::Int64(used_at_millis),
                SqlValue::from(tenant_id),
                SqlValue::from(credential_id),
                SqlValue::Int64(new_sign_count),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_passkey_ddl_insert_lookup_and_clone_safe_sign_count_cas_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl =
                PasskeySqlCatalog::create_table_ddl(dialect, DEFAULT_PASSKEY_CREDENTIALS_TABLE)
                    .expect("valid ddl");
            assert!(ddl.contains("public_key_cose_b64"), "{dialect:?}: {ddl}");

            let ins = PasskeySqlCatalog::insert_credential_sql(
                dialect,
                DEFAULT_PASSKEY_CREDENTIALS_TABLE,
                "cred-1",
                "acme",
                "user-1",
                "pQECAy...",
                1,
                true,
                1_760_000_000_000,
            )
            .expect("valid insert");
            assert_eq!(ins.params.len(), 7);

            let sel = PasskeySqlCatalog::select_subject_credentials_sql(
                dialect,
                DEFAULT_PASSKEY_CREDENTIALS_TABLE,
                "acme",
                "user-1",
            )
            .expect("valid select");
            assert_eq!(sel.params.len(), 2);

            let cas = PasskeySqlCatalog::advance_sign_count_sql(
                dialect,
                DEFAULT_PASSKEY_CREDENTIALS_TABLE,
                "acme",
                "cred-1",
                2,
                1_760_000_005_000,
            )
            .expect("valid cas");
            assert!(cas.sql.contains("UPDATE"), "{}", cas.sql);
            assert_eq!(cas.params.len(), 5);
        }
    }
}
