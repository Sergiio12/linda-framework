//! Multi-engine SQL catalog (#61) for **OWASP Red-Team & RFC 9112 Edge WAF Events**,
//! **Multi-Core Scalability Throughput & Tail-Latency Benchmarks**, and **Noisy-Neighbor
//! Multi-Tenant Quota Isolation Audits** across SQLite, PostgreSQL, MySQL, MariaDB,
//! SQL Server (`@P1`), and Oracle Database (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};
use std::fmt;

/// Default table storing blocked edge WAF and OWASP Red-Team pentest events.
pub const DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE: &str = "linda_security_waf_pentest_events";
/// Default table storing multi-core scalability throughput & `DDSketch` tail-latency runs.
pub const DEFAULT_SCALABILITY_LOAD_BENCHMARKS_TABLE: &str = "linda_scalability_load_benchmarks";
/// Default table storing multi-tenant noisy-neighbor flood isolation audits.
pub const DEFAULT_NOISY_NEIGHBOR_QUOTA_AUDITS_TABLE: &str = "linda_noisy_neighbor_quota_audits";

/// Row persisted into `linda_security_waf_pentest_events`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedSecurityWafPentestRow {
    pub event_id: String,
    pub threat_category: String,
    pub rule_id: String,
    pub http_status: i64,
    pub target_subsystem: String,
    pub verdict: String,
}

/// Row persisted into `linda_scalability_load_benchmarks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedScalabilityBenchmarkRow {
    pub run_id: String,
    pub worker_threads: i64,
    pub total_operations: i64,
    pub throughput_ops_per_sec: i64,
    pub latency_p99_micros: i64,
    pub aimd_final_limit: i64,
}

/// Row persisted into `linda_noisy_neighbor_quota_audits`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedNoisyNeighborAuditRow {
    pub audit_id: String,
    pub noisy_tenant_id: String,
    pub throttled_429_count: i64,
    pub enterprise_tenant_id: String,
    pub enterprise_admitted_count: i64,
    pub isolation_verdict: String,
}

/// Typed SQL catalog error for security & scalability telemetry tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityScaleSqlError {
    Dialect(DialectError),
    Query(QueryBuildError),
    EmptyField(&'static str),
}

impl fmt::Display for SecurityScaleSqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dialect(e) => write!(f, "SQL dialect identifier error: {e}"),
            Self::Query(e) => write!(f, "SQL query builder error: {e}"),
            Self::EmptyField(field) => write!(f, "required field `{field}` must not be empty"),
        }
    }
}

impl std::error::Error for SecurityScaleSqlError {}

impl From<DialectError> for SecurityScaleSqlError {
    fn from(value: DialectError) -> Self {
        Self::Dialect(value)
    }
}

impl From<QueryBuildError> for SecurityScaleSqlError {
    fn from(value: QueryBuildError) -> Self {
        Self::Query(value)
    }
}

/// Six-dialect DDL and parameterized query catalog for security & scalability audits.
#[derive(Debug, Clone, Copy, Default)]
pub struct SecurityPentestWafAndScalabilityTelemetrySqlCatalog;

impl SecurityPentestWafAndScalabilityTelemetrySqlCatalog {
    /// Generates idempotent DDL for `linda_security_waf_pentest_events`.
    pub fn create_security_waf_pentest_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, SecurityScaleSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"event_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"threat_category\" TEXT NOT NULL, \
                    \"rule_id\" TEXT NOT NULL, \
                    \"http_status\" INTEGER NOT NULL, \
                    \"target_subsystem\" TEXT NOT NULL, \
                    \"verdict\" TEXT NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"event_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"threat_category\" VARCHAR(64) NOT NULL, \
                    \"rule_id\" VARCHAR(48) NOT NULL, \
                    \"http_status\" BIGINT NOT NULL, \
                    \"target_subsystem\" VARCHAR(96) NOT NULL, \
                    \"verdict\" VARCHAR(48) NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `event_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `threat_category` VARCHAR(64) NOT NULL, \
                    `rule_id` VARCHAR(48) NOT NULL, \
                    `http_status` BIGINT NOT NULL, \
                    `target_subsystem` VARCHAR(96) NOT NULL, \
                    `verdict` VARCHAR(48) NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [event_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [threat_category] NVARCHAR(64) NOT NULL, \
                    [rule_id] NVARCHAR(48) NOT NULL, \
                    [http_status] BIGINT NOT NULL, \
                    [target_subsystem] NVARCHAR(96) NOT NULL, \
                    [verdict] NVARCHAR(48) NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"event_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"threat_category\" VARCHAR2(64 CHAR) NOT NULL, \
                    \"rule_id\" VARCHAR2(48 CHAR) NOT NULL, \
                    \"http_status\" NUMBER(10) NOT NULL, \
                    \"target_subsystem\" VARCHAR2(96 CHAR) NOT NULL, \
                    \"verdict\" VARCHAR2(48 CHAR) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_scalability_load_benchmarks`.
    pub fn create_scalability_load_benchmarks_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, SecurityScaleSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"run_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"worker_threads\" INTEGER NOT NULL, \
                    \"total_operations\" INTEGER NOT NULL, \
                    \"throughput_ops_per_sec\" INTEGER NOT NULL, \
                    \"latency_p99_micros\" INTEGER NOT NULL, \
                    \"aimd_final_limit\" INTEGER NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"run_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"worker_threads\" BIGINT NOT NULL, \
                    \"total_operations\" BIGINT NOT NULL, \
                    \"throughput_ops_per_sec\" BIGINT NOT NULL, \
                    \"latency_p99_micros\" BIGINT NOT NULL, \
                    \"aimd_final_limit\" BIGINT NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `run_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `worker_threads` BIGINT NOT NULL, \
                    `total_operations` BIGINT NOT NULL, \
                    `throughput_ops_per_sec` BIGINT NOT NULL, \
                    `latency_p99_micros` BIGINT NOT NULL, \
                    `aimd_final_limit` BIGINT NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [run_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [worker_threads] BIGINT NOT NULL, \
                    [total_operations] BIGINT NOT NULL, \
                    [throughput_ops_per_sec] BIGINT NOT NULL, \
                    [latency_p99_micros] BIGINT NOT NULL, \
                    [aimd_final_limit] BIGINT NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"run_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"worker_threads\" NUMBER(10) NOT NULL, \
                    \"total_operations\" NUMBER(19) NOT NULL, \
                    \"throughput_ops_per_sec\" NUMBER(19) NOT NULL, \
                    \"latency_p99_micros\" NUMBER(19) NOT NULL, \
                    \"aimd_final_limit\" NUMBER(10) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_noisy_neighbor_quota_audits`.
    pub fn create_noisy_neighbor_quota_audits_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, SecurityScaleSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"audit_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"noisy_tenant_id\" TEXT NOT NULL, \
                    \"throttled_429_count\" INTEGER NOT NULL, \
                    \"enterprise_tenant_id\" TEXT NOT NULL, \
                    \"enterprise_admitted_count\" INTEGER NOT NULL, \
                    \"isolation_verdict\" TEXT NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"audit_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"noisy_tenant_id\" VARCHAR(64) NOT NULL, \
                    \"throttled_429_count\" BIGINT NOT NULL, \
                    \"enterprise_tenant_id\" VARCHAR(64) NOT NULL, \
                    \"enterprise_admitted_count\" BIGINT NOT NULL, \
                    \"isolation_verdict\" VARCHAR(48) NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `audit_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `noisy_tenant_id` VARCHAR(64) NOT NULL, \
                    `throttled_429_count` BIGINT NOT NULL, \
                    `enterprise_tenant_id` VARCHAR(64) NOT NULL, \
                    `enterprise_admitted_count` BIGINT NOT NULL, \
                    `isolation_verdict` VARCHAR(48) NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [audit_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [noisy_tenant_id] NVARCHAR(64) NOT NULL, \
                    [throttled_429_count] BIGINT NOT NULL, \
                    [enterprise_tenant_id] NVARCHAR(64) NOT NULL, \
                    [enterprise_admitted_count] BIGINT NOT NULL, \
                    [isolation_verdict] NVARCHAR(48) NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"audit_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"noisy_tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                    \"throttled_429_count\" NUMBER(19) NOT NULL, \
                    \"enterprise_tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                    \"enterprise_admitted_count\" NUMBER(19) NOT NULL, \
                    \"isolation_verdict\" VARCHAR2(48 CHAR) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized INSERT for a WAF / Red-Team security event.
    pub fn insert_security_waf_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSecurityWafPentestRow,
    ) -> Result<BuiltQuery, SecurityScaleSqlError> {
        if row.event_id.trim().is_empty() {
            return Err(SecurityScaleSqlError::EmptyField("event_id"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "threat_category",
                "rule_id",
                "http_status",
                "target_subsystem",
                "verdict",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.threat_category.clone()),
                SqlValue::Text(row.rule_id.clone()),
                SqlValue::Int64(row.http_status),
                SqlValue::Text(row.target_subsystem.clone()),
                SqlValue::Text(row.verdict.clone()),
            ])
            .build()?)
    }

    /// Parameterized SELECT of blocked threats by category and minimum HTTP status.
    pub fn select_blocked_waf_events_query(
        dialect: SqlDialect,
        table_name: &str,
        threat_category: &str,
        min_http_status: i64,
    ) -> Result<BuiltQuery, SecurityScaleSqlError> {
        if threat_category.trim().is_empty() {
            return Err(SecurityScaleSqlError::EmptyField("threat_category"));
        }
        let q = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT event_id, threat_category, rule_id, http_status, target_subsystem, verdict \
                 FROM {q} WHERE threat_category = {p1} AND http_status >= {p2} ORDER BY event_id DESC"
            ),
            params: vec![
                SqlValue::Text(threat_category.to_owned()),
                SqlValue::Int64(min_http_status),
            ],
        })
    }

    /// Parameterized INSERT for a multi-core scalability benchmark run.
    pub fn insert_scalability_benchmark_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedScalabilityBenchmarkRow,
    ) -> Result<BuiltQuery, SecurityScaleSqlError> {
        if row.run_id.trim().is_empty() {
            return Err(SecurityScaleSqlError::EmptyField("run_id"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "run_id",
                "worker_threads",
                "total_operations",
                "throughput_ops_per_sec",
                "latency_p99_micros",
                "aimd_final_limit",
            ])
            .row([
                SqlValue::Text(row.run_id.clone()),
                SqlValue::Int64(row.worker_threads),
                SqlValue::Int64(row.total_operations),
                SqlValue::Int64(row.throughput_ops_per_sec),
                SqlValue::Int64(row.latency_p99_micros),
                SqlValue::Int64(row.aimd_final_limit),
            ])
            .build()?)
    }

    /// Parameterized INSERT for a noisy-neighbor multi-tenant isolation audit.
    pub fn insert_noisy_neighbor_audit_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedNoisyNeighborAuditRow,
    ) -> Result<BuiltQuery, SecurityScaleSqlError> {
        if row.audit_id.trim().is_empty() {
            return Err(SecurityScaleSqlError::EmptyField("audit_id"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "audit_id",
                "noisy_tenant_id",
                "throttled_429_count",
                "enterprise_tenant_id",
                "enterprise_admitted_count",
                "isolation_verdict",
            ])
            .row([
                SqlValue::Text(row.audit_id.clone()),
                SqlValue::Text(row.noisy_tenant_id.clone()),
                SqlValue::Int64(row.throttled_429_count),
                SqlValue::Text(row.enterprise_tenant_id.clone()),
                SqlValue::Int64(row.enterprise_admitted_count),
                SqlValue::Text(row.isolation_verdict.clone()),
            ])
            .build()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_idempotent_security_waf_and_scalability_ddl_across_all_six_sql_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let d1 = SecurityPentestWafAndScalabilityTelemetrySqlCatalog::create_security_waf_pentest_events_ddl(
                dialect,
                DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
            )
            .expect("waf ddl");
            let d2 = SecurityPentestWafAndScalabilityTelemetrySqlCatalog::create_scalability_load_benchmarks_ddl(
                dialect,
                DEFAULT_SCALABILITY_LOAD_BENCHMARKS_TABLE,
            )
            .expect("bench ddl");
            let d3 = SecurityPentestWafAndScalabilityTelemetrySqlCatalog::create_noisy_neighbor_quota_audits_ddl(
                dialect,
                DEFAULT_NOISY_NEIGHBOR_QUOTA_AUDITS_TABLE,
            )
            .expect("quota ddl");
            assert!(d1.contains("linda_security_waf_pentest_events"));
            assert!(d2.contains("linda_scalability_load_benchmarks"));
            assert!(d3.contains("linda_noisy_neighbor_quota_audits"));
        }
    }

    #[test]
    fn parameterizes_security_and_scalability_queries_for_postgres_mssql_and_oracle() {
        let q_pg =
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::select_blocked_waf_events_query(
                SqlDialect::Postgres,
                DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
                "RFC9112_HTTP_SMUGGLING",
                400,
            )
            .expect("pg select");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$2"));

        let q_ms =
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::select_blocked_waf_events_query(
                SqlDialect::Mssql,
                DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
                "RFC9112_HTTP_SMUGGLING",
                400,
            )
            .expect("mssql select");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P2"));

        let q_or =
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::insert_scalability_benchmark_query(
                SqlDialect::Oracle,
                DEFAULT_SCALABILITY_LOAD_BENCHMARKS_TABLE,
                &PersistedScalabilityBenchmarkRow {
                    run_id: "bench-01".to_owned(),
                    worker_threads: 8,
                    total_operations: 48_000,
                    throughput_ops_per_sec: 3_200_000,
                    latency_p99_micros: 12,
                    aimd_final_limit: 96,
                },
            )
            .expect("oracle insert");
        assert!(q_or.sql.contains(":1") && q_or.params.len() == 6);
    }

    #[test]
    fn blocks_sql_injection_table_names_and_empty_audit_keys() {
        assert!(
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::create_security_waf_pentest_events_ddl(
                SqlDialect::Postgres,
                "events; DROP TABLE users;--",
            )
            .is_err()
        );
        assert!(
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::select_blocked_waf_events_query(
                SqlDialect::Sqlite,
                DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
                "   ",
                400,
            )
            .is_err()
        );
    }
}
