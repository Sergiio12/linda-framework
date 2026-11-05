//! 6-Engine Distributed Session & AI Budget SQL Catalog (`linda_distributed_sessions`).
//!
//! Surpasses Java `Spring Session` JDBC (`SPRING_SESSION` + `SPRING_SESSION_ATTRIBUTES`
//! multi-table join overhead) with a single-table, index-covered, atomic sliding-TTL
//! and rotation-generation SQL catalog across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server (MSSQL), and Oracle Database.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing distributed sessions with client binding & rotation generation.
pub const DEFAULT_DISTRIBUTED_SESSIONS_TABLE: &str = "linda_distributed_sessions";

const MAX_PRINCIPAL_SESSION_LIMIT: usize = 500;

/// Persistent row for an authenticated session in `linda_distributed_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSessionRow {
    pub session_id: String,
    pub principal_id: String,
    pub client_fingerprint_hex: String,
    pub rotation_generation: i64,
    pub issued_at_secs: i64,
    pub last_touched_secs: i64,
    pub idle_expires_secs: i64,
    pub abs_expires_secs: i64,
    pub attributes_json: String,
    pub revoked: bool,
}

fn validate_non_empty(
    dialect: SqlDialect,
    field: &'static str,
    value: &str,
) -> Result<(), QueryBuildError> {
    if value.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "session persistence field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for zero-join distributed session management.
pub struct AiSessionAndConfigSqlCatalog;

impl AiSessionAndConfigSqlCatalog {
    /// Emits idempotent `linda_distributed_sessions` + covering principal/expiry index DDL
    /// across all 6 enterprise SQL dialects.
    pub fn create_distributed_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_principal_exp"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                 session_id TEXT PRIMARY KEY,\n\
                 principal_id TEXT NOT NULL,\n\
                 client_fingerprint_hex TEXT NOT NULL,\n\
                 rotation_generation INTEGER NOT NULL CHECK (rotation_generation >= 0),\n\
                 issued_at_secs INTEGER NOT NULL,\n\
                 last_touched_secs INTEGER NOT NULL,\n\
                 idle_expires_secs INTEGER NOT NULL,\n\
                 abs_expires_secs INTEGER NOT NULL,\n\
                 attributes_json TEXT NOT NULL,\n\
                 revoked INTEGER NOT NULL CHECK (revoked IN (0, 1))\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (principal_id, revoked, abs_expires_secs);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                 session_id VARCHAR(128) PRIMARY KEY,\n\
                 principal_id VARCHAR(128) NOT NULL,\n\
                 client_fingerprint_hex VARCHAR(64) NOT NULL,\n\
                 rotation_generation BIGINT NOT NULL CHECK (rotation_generation >= 0),\n\
                 issued_at_secs BIGINT NOT NULL,\n\
                 last_touched_secs BIGINT NOT NULL,\n\
                 idle_expires_secs BIGINT NOT NULL,\n\
                 abs_expires_secs BIGINT NOT NULL,\n\
                 attributes_json JSONB NOT NULL,\n\
                 revoked SMALLINT NOT NULL CHECK (revoked IN (0, 1))\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (principal_id, revoked, abs_expires_secs);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                 session_id VARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 principal_id VARCHAR(128) NOT NULL,\n\
                 client_fingerprint_hex VARCHAR(64) NOT NULL,\n\
                 rotation_generation BIGINT NOT NULL,\n\
                 issued_at_secs BIGINT NOT NULL,\n\
                 last_touched_secs BIGINT NOT NULL,\n\
                 idle_expires_secs BIGINT NOT NULL,\n\
                 abs_expires_secs BIGINT NOT NULL,\n\
                 attributes_json JSON NOT NULL,\n\
                 revoked TINYINT NOT NULL,\n\
                 INDEX {idx_name} (principal_id, revoked, abs_expires_secs)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {quoted_table} (\n\
                 session_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 principal_id NVARCHAR(128) NOT NULL,\n\
                 client_fingerprint_hex NVARCHAR(64) NOT NULL,\n\
                 rotation_generation BIGINT NOT NULL CHECK (rotation_generation >= 0),\n\
                 issued_at_secs BIGINT NOT NULL,\n\
                 last_touched_secs BIGINT NOT NULL,\n\
                 idle_expires_secs BIGINT NOT NULL,\n\
                 abs_expires_secs BIGINT NOT NULL,\n\
                 attributes_json NVARCHAR(MAX) NOT NULL,\n\
                 revoked TINYINT NOT NULL CHECK (revoked IN (0, 1))\n\
                 );\n\
                 CREATE INDEX {idx_name} ON {quoted_table} (principal_id, revoked, abs_expires_secs);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE\n\
                 e_exists EXCEPTION;\n\
                 PRAGMA EXCEPTION_INIT(e_exists, -955);\n\
                 BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {quoted_table} (\n\
                 session_id VARCHAR2(128) PRIMARY KEY,\n\
                 principal_id VARCHAR2(128) NOT NULL,\n\
                 client_fingerprint_hex VARCHAR2(64) NOT NULL,\n\
                 rotation_generation NUMBER(19) NOT NULL CHECK (rotation_generation >= 0),\n\
                 issued_at_secs NUMBER(19) NOT NULL,\n\
                 last_touched_secs NUMBER(19) NOT NULL,\n\
                 idle_expires_secs NUMBER(19) NOT NULL,\n\
                 abs_expires_secs NUMBER(19) NOT NULL,\n\
                 attributes_json CLOB NOT NULL,\n\
                 revoked NUMBER(1) NOT NULL CHECK (revoked IN (0, 1))\n\
                 )';\n\
                 EXECUTE IMMEDIATE 'CREATE INDEX {idx_name} ON {quoted_table} (principal_id, revoked, abs_expires_secs)';\n\
                 EXCEPTION WHEN e_exists THEN NULL;\n\
                 END;"
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized upsert statement inserting or updating a session row.
    pub fn upsert_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSessionRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "session_id", &row.session_id)?;
        validate_non_empty(dialect, "principal_id", &row.principal_id)?;
        validate_non_empty(
            dialect,
            "client_fingerprint_hex",
            &row.client_fingerprint_hex,
        )?;
        QueryBuilder::upsert(dialect, table_name, "session_id")
            .value("session_id", SqlValue::Text(row.session_id.clone()))
            .value("principal_id", SqlValue::Text(row.principal_id.clone()))
            .value(
                "client_fingerprint_hex",
                SqlValue::Text(row.client_fingerprint_hex.clone()),
            )
            .value(
                "rotation_generation",
                SqlValue::Int64(row.rotation_generation.max(0)),
            )
            .value("issued_at_secs", SqlValue::Int64(row.issued_at_secs))
            .value("last_touched_secs", SqlValue::Int64(row.last_touched_secs))
            .value("idle_expires_secs", SqlValue::Int64(row.idle_expires_secs))
            .value("abs_expires_secs", SqlValue::Int64(row.abs_expires_secs))
            .value(
                "attributes_json",
                SqlValue::Text(row.attributes_json.clone()),
            )
            .value("revoked", SqlValue::Int64(i64::from(row.revoked)))
            .build()
    }

    /// Builds an atomic sliding-TTL touch query guarded against revoked or expired sessions.
    pub fn sliding_touch_session_query(
        dialect: SqlDialect,
        table_name: &str,
        session_id: &str,
        now_secs: i64,
        new_idle_expires_secs: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "session_id", session_id)?;
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);
        let sql = format!(
            "UPDATE {quoted_table} SET last_touched_secs = {p1}, idle_expires_secs = {p2} \
             WHERE session_id = {p3} AND revoked = 0 AND idle_expires_secs > {p4} AND abs_expires_secs > {p5}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Int64(now_secs),
                SqlValue::Int64(new_idle_expires_secs),
                SqlValue::Text(session_id.trim().to_owned()),
                SqlValue::Int64(now_secs),
                SqlValue::Int64(now_secs),
            ],
        })
    }

    /// Lists active, non-revoked, unexpired sessions for a principal ordered oldest-touch first.
    pub fn select_active_sessions_for_principal_query(
        dialect: SqlDialect,
        table_name: &str,
        principal_id: &str,
        now_secs: i64,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "principal_id", principal_id)?;
        let bounded = limit.clamp(1, MAX_PRINCIPAL_SESSION_LIMIT);
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let tail = match dialect {
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {bounded}")
            }
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {bounded} ROWS ONLY")
            }
        };
        let sql = format!(
            "SELECT session_id, client_fingerprint_hex, rotation_generation, last_touched_secs, abs_expires_secs \
             FROM {quoted_table} \
             WHERE principal_id = {p1} AND revoked = 0 AND idle_expires_secs > {p2} AND abs_expires_secs > {p3} \
             ORDER BY last_touched_secs ASC {tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(principal_id.trim().to_owned()),
                SqlValue::Int64(now_secs),
                SqlValue::Int64(now_secs),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_idempotent_distributed_sessions_ddl_across_all_six_sql_engines() {
        let dialects = [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ];
        for dialect in dialects {
            let ddl = AiSessionAndConfigSqlCatalog::create_distributed_sessions_ddl(
                dialect,
                DEFAULT_DISTRIBUTED_SESSIONS_TABLE,
            )
            .expect("valid DDL");
            assert!(ddl.contains(DEFAULT_DISTRIBUTED_SESSIONS_TABLE));
            assert!(ddl.contains("idx_linda_distributed_sessions_principal_exp"));
        }
    }

    #[test]
    fn builds_parameterized_upsert_and_atomic_sliding_touch_queries() {
        let row = PersistedSessionRow {
            session_id: "sess-99".into(),
            principal_id: "user-42".into(),
            client_fingerprint_hex: "cbf29ce484222325".into(),
            rotation_generation: 1,
            issued_at_secs: 1_000,
            last_touched_secs: 1_050,
            idle_expires_secs: 1_950,
            abs_expires_secs: 29_800,
            attributes_json: "{\"mfa\":true}".into(),
            revoked: false,
        };
        let pg_upsert = AiSessionAndConfigSqlCatalog::upsert_session_query(
            SqlDialect::Postgres,
            DEFAULT_DISTRIBUTED_SESSIONS_TABLE,
            &row,
        )
        .expect("pg upsert");
        assert!(pg_upsert.sql.contains("ON CONFLICT"));

        let mssql_touch = AiSessionAndConfigSqlCatalog::sliding_touch_session_query(
            SqlDialect::Mssql,
            DEFAULT_DISTRIBUTED_SESSIONS_TABLE,
            "sess-99",
            1_100,
            2_000,
        )
        .expect("mssql touch");
        assert!(mssql_touch.sql.contains("@P1"));
        assert!(mssql_touch.sql.contains("@P5"));
        assert_eq!(mssql_touch.params.len(), 5);
    }

    #[test]
    fn selects_active_principal_sessions_with_dialect_pagination_and_rejects_empty_principal() {
        let ora = AiSessionAndConfigSqlCatalog::select_active_sessions_for_principal_query(
            SqlDialect::Oracle,
            DEFAULT_DISTRIBUTED_SESSIONS_TABLE,
            "user-42",
            1_200,
            10,
        )
        .expect("oracle active sessions");
        assert!(ora.sql.contains(":1"));
        assert!(ora.sql.contains("FETCH NEXT 10 ROWS ONLY"));

        assert!(
            AiSessionAndConfigSqlCatalog::select_active_sessions_for_principal_query(
                SqlDialect::Postgres,
                DEFAULT_DISTRIBUTED_SESSIONS_TABLE,
                "   ",
                1_200,
                10,
            )
            .is_err()
        );
    }
}
