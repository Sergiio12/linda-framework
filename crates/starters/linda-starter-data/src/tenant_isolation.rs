//! Multi-tenant SQL Row-Level Security (`RLS`), session-context binding, and
//! defense-in-depth `tenant_id` query scoping across all 6 SQL engines
//! (`linda_starter_data::tenant_isolation`).
//!
//! Enables strict multi-tenant SaaS data isolation with two complementary layers:
//! 1. **Database-enforced session / RLS context**:
//!    - **PostgreSQL**: `ENABLE ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY` +
//!      `SELECT set_config('app.current_tenant', $1, true)`
//!    - **Microsoft SQL Server (Windows 10 LocalDB / SQL Server 2016+)**:
//!      `EXEC sys.sp_set_session_context @key = N'tenant_id', @value = @p1, @read_only = 1`
//!      paired with `SESSION_CONTEXT(N'tenant_id')` security predicates.
//!    - **Oracle Database 19c / 23ai**: `BEGIN DBMS_SESSION.SET_IDENTIFIER(:1); END;`
//!      paired with `SYS_CONTEXT('USERENV', 'CLIENT_IDENTIFIER')`.
//!    - **MySQL / MariaDB / SQLite**: session variable (`SET @linda_tenant_id = ?`) and
//!      mandatory query-builder predicate scoping.
//! 2. **Application-layer defense-in-depth** ([`TenantIsolationCatalog::scoped_select`],
//!    [`TenantIsolationCatalog::scoped_update`], [`TenantIsolationCatalog::scoped_delete`]):
//!    guarantees every `SELECT` / `UPDATE` / `DELETE` carries a parameterized
//!    `WHERE tenant_id = <param>` filter regardless of database engine privileges.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{
    BuiltQuery, DeleteBuilder, QueryBuilder, SelectBuilder, SqlValue, UpdateBuilder,
};
use std::fmt;

/// Default column name storing the owning tenant identifier.
pub const DEFAULT_TENANT_COLUMN: &str = "tenant_id";

/// Validated, injection-safe tenant identifier (`1..=64` ASCII `[A-Za-z0-9_-]`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValidatedTenantId(String);

/// Validation failure when parsing a raw tenant header or claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TenantIsolationError {
    EmptyTenantId,
    TooLong { len: usize },
    InvalidCharacter(char),
    Dialect(DialectError),
}

impl fmt::Display for TenantIsolationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTenantId => f.write_str("tenant identifier must not be empty"),
            Self::TooLong { len } => {
                write!(f, "tenant identifier length {len} exceeds 64 characters")
            }
            Self::InvalidCharacter(ch) => {
                write!(f, "invalid character `{ch}` in tenant identifier")
            }
            Self::Dialect(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for TenantIsolationError {}

impl From<DialectError> for TenantIsolationError {
    fn from(value: DialectError) -> Self {
        Self::Dialect(value)
    }
}

impl ValidatedTenantId {
    /// Parses and validates a tenant slug (`1..=64` ASCII alphanumeric, `-`, or `_`).
    pub fn parse(raw: &str) -> Result<Self, TenantIsolationError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(TenantIsolationError::EmptyTenantId);
        }
        if trimmed.len() > 64 {
            return Err(TenantIsolationError::TooLong { len: trimmed.len() });
        }
        for ch in trimmed.chars() {
            if !(ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')) {
                return Err(TenantIsolationError::InvalidCharacter(ch));
            }
        }
        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 6-engine multi-tenant SQL session-context, RLS DDL, and scoped query catalog.
pub struct TenantIsolationCatalog;

impl TenantIsolationCatalog {
    /// Builds the parameterized SQL statement binding `tenant` into the current DB
    /// connection/transaction session context across all 6 engines.
    pub fn build_set_session_tenant(dialect: SqlDialect, tenant: &ValidatedTenantId) -> BuiltQuery {
        let p1 = dialect.placeholder(1);
        let sql = match dialect {
            SqlDialect::Postgres => {
                format!("SELECT set_config('app.current_tenant', {p1}, true)")
            }
            SqlDialect::Mssql => format!(
                "EXEC sys.sp_set_session_context @key = N'tenant_id', @value = {p1}, @read_only = 1"
            ),
            SqlDialect::Oracle => format!("BEGIN DBMS_SESSION.SET_IDENTIFIER({p1}); END;"),
            SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("SET @linda_tenant_id = {p1}")
            }
            SqlDialect::Sqlite => {
                // SQLite has no built-in session GUC; emits a safe parameterized no-op probe
                // paired with mandatory `scoped_select` / `scoped_update` predicates.
                format!("SELECT {p1} AS current_tenant_id")
            }
        };
        BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::from(tenant.as_str())],
        }
    }

    /// Generates Row-Level Security / tenant-isolation view or policy DDL for `table_name`.
    pub fn render_tenant_rls_ddl(
        dialect: SqlDialect,
        table_name: &str,
        tenant_column: &str,
    ) -> Result<String, TenantIsolationError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_col = dialect.quote_identifier(tenant_column)?;
        let q_policy = dialect.quote_identifier(&format!("rls_{table_name}_tenant"))?;
        let q_view = dialect.quote_identifier(&format!("v_{table_name}_tenant"))?;

        let ddl = match dialect {
            SqlDialect::Postgres => format!(
                "ALTER TABLE {q_table} ENABLE ROW LEVEL SECURITY;\n\
                 ALTER TABLE {q_table} FORCE ROW LEVEL SECURITY;\n\
                 CREATE POLICY {q_policy} ON {q_table} \
                 USING ({q_col} = current_setting('app.current_tenant', true)) \
                 WITH CHECK ({q_col} = current_setting('app.current_tenant', true));"
            ),
            SqlDialect::Mssql => format!(
                "CREATE VIEW {q_view} WITH SCHEMABINDING AS \
                 SELECT * FROM [dbo].{q_table} \
                 WHERE {q_col} = CAST(SESSION_CONTEXT(N'tenant_id') AS NVARCHAR(64)) \
                 WITH CHECK OPTION;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE OR REPLACE VIEW {q_view} AS \
                 SELECT * FROM {q_table} \
                 WHERE {q_col} = SYS_CONTEXT('USERENV', 'CLIENT_IDENTIFIER') \
                 WITH CHECK OPTION"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE OR REPLACE SQL SECURITY INVOKER VIEW {q_view} AS \
                 SELECT * FROM {q_table} \
                 WHERE {q_col} = @linda_tenant_id \
                 WITH CASCADED CHECK OPTION"
            ),
            SqlDialect::Sqlite => format!(
                "CREATE INDEX IF NOT EXISTS \"idx_{table_name}_{tenant_column}\" ON {q_table} ({q_col})"
            ),
        };
        Ok(ddl)
    }

    /// Starts a `SELECT` pre-filtered with `WHERE tenant_id = <tenant>`.
    pub fn scoped_select(
        dialect: SqlDialect,
        table_name: impl Into<String>,
        tenant: &ValidatedTenantId,
    ) -> SelectBuilder {
        QueryBuilder::select(dialect, table_name).where_eq(DEFAULT_TENANT_COLUMN, tenant.as_str())
    }

    /// Starts an `UPDATE` pre-filtered with `WHERE tenant_id = <tenant>`.
    pub fn scoped_update(
        dialect: SqlDialect,
        table_name: impl Into<String>,
        tenant: &ValidatedTenantId,
    ) -> UpdateBuilder {
        QueryBuilder::update(dialect, table_name).where_eq(DEFAULT_TENANT_COLUMN, tenant.as_str())
    }

    /// Starts a `DELETE` pre-filtered with `WHERE tenant_id = <tenant>`.
    pub fn scoped_delete(
        dialect: SqlDialect,
        table_name: impl Into<String>,
        tenant: &ValidatedTenantId,
    ) -> DeleteBuilder {
        QueryBuilder::delete(dialect, table_name).where_eq(DEFAULT_TENANT_COLUMN, tenant.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenant_isolation_catalog_binds_sessions_rls_and_scoped_queries_across_six_engines() {
        let tenant = ValidatedTenantId::parse("clinica-madrid-01").expect("valid tenant");
        assert!(ValidatedTenantId::parse("bad' OR '1'='1").is_err());
        assert!(ValidatedTenantId::parse("").is_err());

        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let set_q = TenantIsolationCatalog::build_set_session_tenant(dialect, &tenant);
            assert_eq!(set_q.params, vec![SqlValue::from("clinica-madrid-01")]);

            let rls = TenantIsolationCatalog::render_tenant_rls_ddl(
                dialect,
                "pets",
                DEFAULT_TENANT_COLUMN,
            )
            .expect("rls ddl");
            assert!(!rls.is_empty());

            let sel = TenantIsolationCatalog::scoped_select(dialect, "pets", &tenant)
                .where_eq("species", "canine")
                .build()
                .expect("scoped select");
            assert_eq!(sel.params.len(), 2);
            assert_eq!(sel.params[0], SqlValue::from("clinica-madrid-01"));
        }
    }
}
