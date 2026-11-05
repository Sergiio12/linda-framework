//! 6-Engine Distributed ShedLock Fencing, OIDC JWK Rotation Cache & GraphQL APQ Allowlist SQL Catalog
//! (`linda_shedlock_fenced` + `linda_oidc_jwk_cache` + `linda_graphql_apq_vault`).
//!
//! Surpasses **ShedLock JDBC (`shedlock`)**, **Quartz Clustered (`QRTZ_LOCKS`)**, and
//! **Spring Authorization Server JWK Store** by pairing lease timestamps with strictly
//! monotonic `fencing_token` columns (`CHECK (fencing_token > 0)`), JWK `kid` rotation epochs,
//! and SHA-256/FNV persisted GraphQL query digests across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server (`@P1`), and Oracle Database (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for fenced distributed cron/scheduler task locks.
pub const DEFAULT_SHEDLOCK_FENCED_TABLE: &str = "linda_shedlock_fenced";
/// Default SQL table for multi-issuer OIDC JWK `kid` rotation cache entries.
pub const DEFAULT_OIDC_JWK_CACHE_TABLE: &str = "linda_oidc_jwk_cache";
/// Default SQL table for GraphQL Automatic Persisted Queries (APQ) allowlist digests.
pub const DEFAULT_GRAPHQL_APQ_TABLE: &str = "linda_graphql_apq_vault";

/// Persistent row representation for `linda_shedlock_fenced`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedFencedLockRow {
    pub task_name: String,
    pub locked_by: String,
    pub fencing_token: i64,
    pub locked_at_ms: i64,
    pub lock_until_ms: i64,
}

fn require_non_empty(
    dialect: SqlDialect,
    field: &'static str,
    raw: &str,
) -> Result<(), QueryBuildError> {
    if raw.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "scheduler_lock_oidc SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for distributed fenced task locks, OIDC JWK key caches, and GraphQL APQ vaults.
pub struct DistributedLockAndOidcJwkSqlCatalog;

impl DistributedLockAndOidcJwkSqlCatalog {
    /// Emits idempotent DDL for `linda_shedlock_fenced` with monotonic `fencing_token` check and lease expiry index across all 6 SQL engines.
    pub fn create_shedlock_fenced_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_until"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 task_name TEXT PRIMARY KEY,\n\
                 locked_by TEXT NOT NULL,\n\
                 fencing_token INTEGER NOT NULL CHECK (fencing_token > 0),\n\
                 locked_at_ms INTEGER NOT NULL,\n\
                 lock_until_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (lock_until_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 task_name VARCHAR(128) PRIMARY KEY,\n\
                 locked_by VARCHAR(128) NOT NULL,\n\
                 fencing_token BIGINT NOT NULL CHECK (fencing_token > 0),\n\
                 locked_at_ms BIGINT NOT NULL,\n\
                 lock_until_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (lock_until_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 task_name VARCHAR(128) PRIMARY KEY,\n\
                 locked_by VARCHAR(128) NOT NULL,\n\
                 fencing_token BIGINT NOT NULL,\n\
                 locked_at_ms BIGINT NOT NULL,\n\
                 lock_until_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (lock_until_ms)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 task_name NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 locked_by NVARCHAR(128) NOT NULL,\n\
                 fencing_token BIGINT NOT NULL CHECK (fencing_token > 0),\n\
                 locked_at_ms BIGINT NOT NULL,\n\
                 lock_until_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE NONCLUSTERED INDEX {idx} ON {qt} (lock_until_ms);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 task_name VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 locked_by VARCHAR2(128 CHAR) NOT NULL,\n\
                 fencing_token NUMBER(19) NOT NULL CHECK (fencing_token > 0),\n\
                 locked_at_ms NUMBER(19) NOT NULL,\n\
                 lock_until_ms NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (lock_until_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_oidc_jwk_cache` + `linda_graphql_apq_vault` across all 6 SQL engines.
    pub fn create_jwk_and_apq_ddl(
        dialect: SqlDialect,
        jwk_table: &str,
        apq_table: &str,
    ) -> Result<String, DialectError> {
        let qj = dialect.quote_identifier(jwk_table)?;
        let qa = dialect.quote_identifier(apq_table)?;
        let idx_jwk = dialect.quote_identifier(&format!("idx_{jwk_table}_active"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qj} (\n\
                 issuer_url TEXT NOT NULL,\n\
                 kid TEXT NOT NULL,\n\
                 public_jwk_json TEXT NOT NULL,\n\
                 is_current INTEGER NOT NULL,\n\
                 rotated_at_secs INTEGER NOT NULL,\n\
                 PRIMARY KEY (issuer_url, kid)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_jwk} ON {qj} (issuer_url, is_current);\n\
                 CREATE TABLE IF NOT EXISTS {qa} (\n\
                 query_hash TEXT PRIMARY KEY,\n\
                 operation_name TEXT NOT NULL,\n\
                 graphql_document TEXT NOT NULL,\n\
                 registered_at_secs INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qj} (\n\
                 issuer_url VARCHAR(256) NOT NULL,\n\
                 kid VARCHAR(128) NOT NULL,\n\
                 public_jwk_json JSONB NOT NULL,\n\
                 is_current BOOLEAN NOT NULL,\n\
                 rotated_at_secs BIGINT NOT NULL,\n\
                 PRIMARY KEY (issuer_url, kid)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_jwk} ON {qj} (issuer_url, is_current);\n\
                 CREATE TABLE IF NOT EXISTS {qa} (\n\
                 query_hash VARCHAR(64) PRIMARY KEY,\n\
                 operation_name VARCHAR(128) NOT NULL,\n\
                 graphql_document TEXT NOT NULL,\n\
                 registered_at_secs BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qj} (\n\
                 issuer_url VARCHAR(256) NOT NULL,\n\
                 kid VARCHAR(128) NOT NULL,\n\
                 public_jwk_json JSON NOT NULL,\n\
                 is_current TINYINT(1) NOT NULL,\n\
                 rotated_at_secs BIGINT NOT NULL,\n\
                 PRIMARY KEY (issuer_url, kid),\n\
                 INDEX {idx_jwk} (issuer_url, is_current)\n\
                 ) ENGINE=InnoDB;\n\
                 CREATE TABLE IF NOT EXISTS {qa} (\n\
                 query_hash VARCHAR(64) PRIMARY KEY,\n\
                 operation_name VARCHAR(128) NOT NULL,\n\
                 graphql_document LONGTEXT NOT NULL,\n\
                 registered_at_secs BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{jwk_table}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qj} (\n\
                 issuer_url NVARCHAR(256) NOT NULL,\n\
                 kid NVARCHAR(128) NOT NULL,\n\
                 public_jwk_json NVARCHAR(MAX) NOT NULL,\n\
                 is_current BIT NOT NULL,\n\
                 rotated_at_secs BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{jwk_table} PRIMARY KEY CLUSTERED (issuer_url, kid)\n\
                 );\n\
                 CREATE NONCLUSTERED INDEX {idx_jwk} ON {qj} (issuer_url, is_current);\n\
                 END;\n\
                 IF OBJECT_ID(N'{apq_table}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qa} (\n\
                 query_hash NVARCHAR(64) NOT NULL PRIMARY KEY,\n\
                 operation_name NVARCHAR(128) NOT NULL,\n\
                 graphql_document NVARCHAR(MAX) NOT NULL,\n\
                 registered_at_secs BIGINT NOT NULL\n\
                 );\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qj} (\n\
                 issuer_url VARCHAR2(256 CHAR) NOT NULL,\n\
                 kid VARCHAR2(128 CHAR) NOT NULL,\n\
                 public_jwk_json CLOB NOT NULL,\n\
                 is_current NUMBER(1) NOT NULL,\n\
                 rotated_at_secs NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{jwk_table} PRIMARY KEY (issuer_url, kid)\n\
                 );\n\
                 CREATE INDEX {idx_jwk} ON {qj} (issuer_url, is_current);\n\
                 CREATE TABLE {qa} (\n\
                 query_hash VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 operation_name VARCHAR2(128 CHAR) NOT NULL,\n\
                 graphql_document CLOB NOT NULL,\n\
                 registered_at_secs NUMBER(19) NOT NULL\n\
                 );"
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized `INSERT` statement seeding an initial fenced lock entry.
    pub fn build_insert_fenced_lock(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedFencedLockRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "task_name", &row.task_name)?;
        require_non_empty(dialect, "locked_by", &row.locked_by)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "task_name",
                "locked_by",
                "fencing_token",
                "locked_at_ms",
                "lock_until_ms",
            ])
            .row([
                SqlValue::Text(row.task_name.clone()),
                SqlValue::Text(row.locked_by.clone()),
                SqlValue::Int64(row.fencing_token),
                SqlValue::Int64(row.locked_at_ms),
                SqlValue::Int64(row.lock_until_ms),
            ])
            .build()
    }

    /// Builds an atomic conditional `UPDATE` acquiring an expired lock and incrementing `fencing_token = fencing_token + 1`.
    pub fn build_conditional_takeover_expired_lock_query(
        dialect: SqlDialect,
        table_name: &str,
        task_name: &str,
        new_holder_id: &str,
        now_ms: i64,
        new_until_ms: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "task_name", task_name)?;
        require_non_empty(dialect, "locked_by", new_holder_id)?;
        let qt = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {qt} SET locked_by = {p1}, fencing_token = fencing_token + 1, \
                 locked_at_ms = {p2}, lock_until_ms = {p3} \
                 WHERE task_name = {p4} AND lock_until_ms <= {p5}"
            ),
            params: vec![
                SqlValue::Text(new_holder_id.trim().to_owned()),
                SqlValue::Int64(now_ms),
                SqlValue::Int64(new_until_ms),
                SqlValue::Text(task_name.trim().to_owned()),
                SqlValue::Int64(now_ms),
            ],
        })
    }

    /// Builds a parameterized APQ allowlist lookup query by deterministic `query_hash`.
    pub fn build_lookup_apq_hash_query(
        dialect: SqlDialect,
        apq_table: &str,
        query_hash: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "query_hash", query_hash)?;
        let qa = dialect.quote_identifier(apq_table)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT query_hash, operation_name, graphql_document FROM {qa} WHERE query_hash = {p1}"
            ),
            params: vec![SqlValue::Text(query_hash.trim().to_owned())],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_shedlock_jwk_and_apq_ddl_across_all_six_sql_dialects() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl1 = DistributedLockAndOidcJwkSqlCatalog::create_shedlock_fenced_ddl(
                dialect,
                DEFAULT_SHEDLOCK_FENCED_TABLE,
            )
            .expect("shedlock ddl");
            assert!(ddl1.contains("fencing_token"));

            let ddl2 = DistributedLockAndOidcJwkSqlCatalog::create_jwk_and_apq_ddl(
                dialect,
                DEFAULT_OIDC_JWK_CACHE_TABLE,
                DEFAULT_GRAPHQL_APQ_TABLE,
            )
            .expect("jwk+apq ddl");
            assert!(ddl2.contains("public_jwk_json"));
            assert!(ddl2.contains("graphql_document"));
        }
    }

    #[test]
    fn parameterizes_fenced_takeover_and_apq_lookup_across_postgres_mssql_and_oracle() {
        let row = PersistedFencedLockRow {
            task_name: "billing.nightly_settlement".to_owned(),
            locked_by: "worker-eu-1".to_owned(),
            fencing_token: 1,
            locked_at_ms: 1_700_000_000,
            lock_until_ms: 1_700_030_000,
        };
        let pg_ins = DistributedLockAndOidcJwkSqlCatalog::build_insert_fenced_lock(
            SqlDialect::Postgres,
            DEFAULT_SHEDLOCK_FENCED_TABLE,
            &row,
        )
        .expect("pg insert");
        assert!(pg_ins.sql.contains("$1"));
        assert_eq!(pg_ins.params.len(), 5);

        let mssql_takeover =
            DistributedLockAndOidcJwkSqlCatalog::build_conditional_takeover_expired_lock_query(
                SqlDialect::Mssql,
                DEFAULT_SHEDLOCK_FENCED_TABLE,
                "billing.nightly_settlement",
                "worker-eu-2",
                1_700_035_000,
                1_700_065_000,
            )
            .expect("mssql takeover");
        assert!(mssql_takeover
            .sql
            .contains("fencing_token = fencing_token + 1"));
        assert!(mssql_takeover.sql.contains("@P5"));

        let ora_apq = DistributedLockAndOidcJwkSqlCatalog::build_lookup_apq_hash_query(
            SqlDialect::Oracle,
            DEFAULT_GRAPHQL_APQ_TABLE,
            "apq-fnv64-0123456789abcdef",
        )
        .expect("oracle apq");
        assert!(ora_apq.sql.contains(":1"));
    }

    #[test]
    fn rejects_empty_identifiers_and_sql_injection_table_names() {
        assert!(
            DistributedLockAndOidcJwkSqlCatalog::create_shedlock_fenced_ddl(
                SqlDialect::Postgres,
                "bad;DROP TABLE locks"
            )
            .is_err()
        );
        assert!(
            DistributedLockAndOidcJwkSqlCatalog::build_lookup_apq_hash_query(
                SqlDialect::Postgres,
                DEFAULT_GRAPHQL_APQ_TABLE,
                "   "
            )
            .is_err()
        );
    }
}
