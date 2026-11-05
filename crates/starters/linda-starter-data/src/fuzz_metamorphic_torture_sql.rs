//! Multi-engine SQL catalog (#63) for **Continuous Property-Based Differential Fuzzing (`SplitMix64`)**,
//! **`BTreeMap` Storage/Cache State-Machine Oracles**, and **WAF/RAG Evasion Regression Audits (`AUD-08`..`AUD-13`)**
//! across SQLite, PostgreSQL, MySQL, MariaDB, SQL Server (`@P1`), and Oracle (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};
use std::fmt;

/// Default table storing `SplitMix64` adversarial mutation fuzzing campaign summaries.
pub const DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE: &str = "linda_fuzz_campaign_runs";
/// Default table storing differential `BTreeMap` oracle verification runs (`Masstree`/`ART`/`S3-FIFO`/`SIEVE`).
pub const DEFAULT_DIFFERENTIAL_ORACLE_CHECKS_TABLE: &str = "linda_differential_oracle_checks";
/// Default table storing verified WAF/RAG/Wire evasion regression audits (`AUD-08`..`AUD-13`).
pub const DEFAULT_WAF_EVASION_REGRESSIONS_TABLE: &str = "linda_waf_evasion_regressions";

/// Row persisted into `linda_fuzz_campaign_runs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedFuzzCampaignRunRow {
    pub campaign_id: String,
    pub rng_seed: i64,
    pub mutations_executed: i64,
    pub waf_blocked_count: i64,
    pub rag_blocked_count: i64,
    pub panics_observed: i64,
}

/// Row persisted into `linda_differential_oracle_checks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedDifferentialOracleRow {
    pub check_id: String,
    pub operations_executed: i64,
    pub live_oracle_keys: i64,
    pub s3_fifo_hits: i64,
    pub sieve_hits: i64,
    pub divergences_found: i64,
}

/// Row persisted into `linda_waf_evasion_regressions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedWafEvasionRegressionRow {
    pub regression_id: String,
    pub finding_code: String,
    pub attack_vector_family: String,
    pub matched_waf_rule: String,
    pub http_status_code: i64,
    pub blocked_100pct: String,
}

/// Typed SQL catalog error for differential fuzzing, state-machine oracle, and evasion regression tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FuzzMetamorphicSqlError {
    Dialect(DialectError),
    Query(QueryBuildError),
    EmptyField(&'static str),
    MetamorphicSqlMismatch(&'static str),
}

impl fmt::Display for FuzzMetamorphicSqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dialect(e) => write!(f, "SQL dialect identifier error: {e}"),
            Self::Query(e) => write!(f, "SQL query builder error: {e}"),
            Self::EmptyField(field) => write!(f, "required field `{field}` must not be empty"),
            Self::MetamorphicSqlMismatch(reason) => {
                write!(f, "6-dialect metamorphic SQL invariant failed: {reason}")
            }
        }
    }
}

impl std::error::Error for FuzzMetamorphicSqlError {}

impl From<DialectError> for FuzzMetamorphicSqlError {
    fn from(value: DialectError) -> Self {
        Self::Dialect(value)
    }
}

impl From<QueryBuildError> for FuzzMetamorphicSqlError {
    fn from(value: QueryBuildError) -> Self {
        Self::Query(value)
    }
}

/// Multi-dialect SQL catalog (#63) + 6-Engine Metamorphic SQL Equivalence Verifier.
#[derive(Debug, Clone, Copy, Default)]
pub struct DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog;

impl DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog {
    /// Generates idempotent DDL for `linda_fuzz_campaign_runs`.
    pub fn create_fuzz_campaign_runs_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, FuzzMetamorphicSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"campaign_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"rng_seed\" INTEGER NOT NULL, \
                    \"mutations_executed\" INTEGER NOT NULL, \
                    \"waf_blocked_count\" INTEGER NOT NULL, \
                    \"rag_blocked_count\" INTEGER NOT NULL, \
                    \"panics_observed\" INTEGER NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"campaign_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"rng_seed\" BIGINT NOT NULL, \
                    \"mutations_executed\" BIGINT NOT NULL, \
                    \"waf_blocked_count\" BIGINT NOT NULL, \
                    \"rag_blocked_count\" BIGINT NOT NULL, \
                    \"panics_observed\" BIGINT NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `campaign_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `rng_seed` BIGINT NOT NULL, \
                    `mutations_executed` BIGINT NOT NULL, \
                    `waf_blocked_count` BIGINT NOT NULL, \
                    `rag_blocked_count` BIGINT NOT NULL, \
                    `panics_observed` BIGINT NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [campaign_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [rng_seed] BIGINT NOT NULL, \
                    [mutations_executed] BIGINT NOT NULL, \
                    [waf_blocked_count] BIGINT NOT NULL, \
                    [rag_blocked_count] BIGINT NOT NULL, \
                    [panics_observed] BIGINT NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"campaign_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"rng_seed\" NUMBER(19) NOT NULL, \
                    \"mutations_executed\" NUMBER(19) NOT NULL, \
                    \"waf_blocked_count\" NUMBER(19) NOT NULL, \
                    \"rag_blocked_count\" NUMBER(19) NOT NULL, \
                    \"panics_observed\" NUMBER(10) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_differential_oracle_checks`.
    pub fn create_differential_oracle_checks_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, FuzzMetamorphicSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"check_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"operations_executed\" INTEGER NOT NULL, \
                    \"live_oracle_keys\" INTEGER NOT NULL, \
                    \"s3_fifo_hits\" INTEGER NOT NULL, \
                    \"sieve_hits\" INTEGER NOT NULL, \
                    \"divergences_found\" INTEGER NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"check_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"operations_executed\" BIGINT NOT NULL, \
                    \"live_oracle_keys\" BIGINT NOT NULL, \
                    \"s3_fifo_hits\" BIGINT NOT NULL, \
                    \"sieve_hits\" BIGINT NOT NULL, \
                    \"divergences_found\" BIGINT NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `check_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `operations_executed` BIGINT NOT NULL, \
                    `live_oracle_keys` BIGINT NOT NULL, \
                    `s3_fifo_hits` BIGINT NOT NULL, \
                    `sieve_hits` BIGINT NOT NULL, \
                    `divergences_found` BIGINT NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [check_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [operations_executed] BIGINT NOT NULL, \
                    [live_oracle_keys] BIGINT NOT NULL, \
                    [s3_fifo_hits] BIGINT NOT NULL, \
                    [sieve_hits] BIGINT NOT NULL, \
                    [divergences_found] BIGINT NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"check_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"operations_executed\" NUMBER(19) NOT NULL, \
                    \"live_oracle_keys\" NUMBER(19) NOT NULL, \
                    \"s3_fifo_hits\" NUMBER(19) NOT NULL, \
                    \"sieve_hits\" NUMBER(19) NOT NULL, \
                    \"divergences_found\" NUMBER(10) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_waf_evasion_regressions`.
    pub fn create_waf_evasion_regressions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, FuzzMetamorphicSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"regression_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"finding_code\" TEXT NOT NULL, \
                    \"attack_vector_family\" TEXT NOT NULL, \
                    \"matched_waf_rule\" TEXT NOT NULL, \
                    \"http_status_code\" INTEGER NOT NULL, \
                    \"blocked_100pct\" TEXT NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"regression_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"finding_code\" VARCHAR(24) NOT NULL, \
                    \"attack_vector_family\" VARCHAR(96) NOT NULL, \
                    \"matched_waf_rule\" VARCHAR(48) NOT NULL, \
                    \"http_status_code\" BIGINT NOT NULL, \
                    \"blocked_100pct\" VARCHAR(16) NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `regression_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `finding_code` VARCHAR(24) NOT NULL, \
                    `attack_vector_family` VARCHAR(96) NOT NULL, \
                    `matched_waf_rule` VARCHAR(48) NOT NULL, \
                    `http_status_code` BIGINT NOT NULL, \
                    `blocked_100pct` VARCHAR(16) NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [regression_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [finding_code] NVARCHAR(24) NOT NULL, \
                    [attack_vector_family] NVARCHAR(96) NOT NULL, \
                    [matched_waf_rule] NVARCHAR(48) NOT NULL, \
                    [http_status_code] BIGINT NOT NULL, \
                    [blocked_100pct] NVARCHAR(16) NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"regression_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"finding_code\" VARCHAR2(24 CHAR) NOT NULL, \
                    \"attack_vector_family\" VARCHAR2(96 CHAR) NOT NULL, \
                    \"matched_waf_rule\" VARCHAR2(48 CHAR) NOT NULL, \
                    \"http_status_code\" NUMBER(10) NOT NULL, \
                    \"blocked_100pct\" VARCHAR2(16 CHAR) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized INSERT for a fuzz campaign run.
    pub fn insert_fuzz_campaign_run_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedFuzzCampaignRunRow,
    ) -> Result<BuiltQuery, FuzzMetamorphicSqlError> {
        if row.campaign_id.trim().is_empty() {
            return Err(FuzzMetamorphicSqlError::EmptyField("campaign_id"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "campaign_id",
                "rng_seed",
                "mutations_executed",
                "waf_blocked_count",
                "rag_blocked_count",
                "panics_observed",
            ])
            .row([
                SqlValue::Text(row.campaign_id.clone()),
                SqlValue::Int64(row.rng_seed),
                SqlValue::Int64(row.mutations_executed),
                SqlValue::Int64(row.waf_blocked_count),
                SqlValue::Int64(row.rag_blocked_count),
                SqlValue::Int64(row.panics_observed),
            ])
            .build()?)
    }

    /// Parameterized INSERT for a differential oracle check run.
    pub fn insert_differential_oracle_check_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedDifferentialOracleRow,
    ) -> Result<BuiltQuery, FuzzMetamorphicSqlError> {
        if row.check_id.trim().is_empty() {
            return Err(FuzzMetamorphicSqlError::EmptyField("check_id"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "check_id",
                "operations_executed",
                "live_oracle_keys",
                "s3_fifo_hits",
                "sieve_hits",
                "divergences_found",
            ])
            .row([
                SqlValue::Text(row.check_id.clone()),
                SqlValue::Int64(row.operations_executed),
                SqlValue::Int64(row.live_oracle_keys),
                SqlValue::Int64(row.s3_fifo_hits),
                SqlValue::Int64(row.sieve_hits),
                SqlValue::Int64(row.divergences_found),
            ])
            .build()?)
    }

    /// Parameterized INSERT for a WAF/RAG evasion regression audit entry.
    pub fn insert_waf_evasion_regression_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedWafEvasionRegressionRow,
    ) -> Result<BuiltQuery, FuzzMetamorphicSqlError> {
        if row.regression_id.trim().is_empty() {
            return Err(FuzzMetamorphicSqlError::EmptyField("regression_id"));
        }
        if row.finding_code.trim().is_empty() {
            return Err(FuzzMetamorphicSqlError::EmptyField("finding_code"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "regression_id",
                "finding_code",
                "attack_vector_family",
                "matched_waf_rule",
                "http_status_code",
                "blocked_100pct",
            ])
            .row([
                SqlValue::Text(row.regression_id.clone()),
                SqlValue::Text(row.finding_code.clone()),
                SqlValue::Text(row.attack_vector_family.clone()),
                SqlValue::Text(row.matched_waf_rule.clone()),
                SqlValue::Int64(row.http_status_code),
                SqlValue::Text(row.blocked_100pct.clone()),
            ])
            .build()?)
    }

    /// Parameterized SELECT of evasion regression records filtered by finding code (`AUD-08`..`AUD-13`).
    pub fn select_evasion_regressions_by_finding_query(
        dialect: SqlDialect,
        table_name: &str,
        finding_code: &str,
    ) -> Result<BuiltQuery, FuzzMetamorphicSqlError> {
        if finding_code.trim().is_empty() {
            return Err(FuzzMetamorphicSqlError::EmptyField("finding_code"));
        }
        let q = dialect.quote_identifier(table_name)?;
        let c_id = dialect.quote_identifier("regression_id")?;
        let c_fc = dialect.quote_identifier("finding_code")?;
        let c_rule = dialect.quote_identifier("matched_waf_rule")?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!("SELECT {c_id}, {c_fc}, {c_rule} FROM {q} WHERE {c_fc} = {p1}"),
            params: vec![SqlValue::Text(finding_code.to_owned())],
        })
    }

    /// Metamorphic 6-Dialect SQL Equivalence & Injection-Immunity Verifier:
    /// proves that across all 6 relational engines (`SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`,
    /// `SQL Server`, `Oracle`), hostile SQLi payloads inside values remain 100% bound in `params`
    /// (never interpolated into `sql`), while hostile SQLi identifiers are rejected lexically.
    pub fn verify_six_dialect_metamorphic_invariants() -> Result<usize, FuzzMetamorphicSqlError> {
        let hostile_row = PersistedWafEvasionRegressionRow {
            regression_id: "reg-aud12-01".to_owned(),
            finding_code: "AUD-12".to_owned(),
            attack_vector_family: "x'; DROP TABLE linda_waf_evasion_regressions;--".to_owned(),
            matched_waf_rule: "WAF-SQLI-001".to_owned(),
            http_status_code: 403,
            blocked_100pct: "TRUE".to_owned(),
        };
        let mut verified = 0_usize;
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            // 1. Hostile identifier injection MUST fail dialect lexical guard across all 6 engines
            for bad_ident in [
                "users; DROP TABLE x",
                "users\"--",
                "users`--",
                "users]--",
                "",
                "123_starts_with_digit",
            ] {
                if Self::create_fuzz_campaign_runs_ddl(dialect, bad_ident).is_ok() {
                    return Err(FuzzMetamorphicSqlError::MetamorphicSqlMismatch(
                        "hostile SQL identifier was not rejected by quote_identifier",
                    ));
                }
            }
            // 2. Hostile value payload MUST never appear inside the emitted SQL text (100% bound parameter)
            let ins = Self::insert_waf_evasion_regression_query(
                dialect,
                DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
                &hostile_row,
            )?;
            if ins.sql.contains("DROP TABLE") || ins.params.len() != 6 {
                return Err(FuzzMetamorphicSqlError::MetamorphicSqlMismatch(
                    "SQLi payload leaked into SQL text or parameter count diverged",
                ));
            }
            verified += 1;
        }
        Ok(verified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_ddl_and_parameterized_queries_across_all_six_sql_dialects() {
        let fuzz_row = PersistedFuzzCampaignRunRow {
            campaign_id: "fuzz-2026-11-03-01".to_owned(),
            rng_seed: 20_261_103,
            mutations_executed: 4_096,
            waf_blocked_count: 1_024,
            rag_blocked_count: 1_024,
            panics_observed: 0,
        };
        let oracle_row = PersistedDifferentialOracleRow {
            check_id: "oracle-10k-01".to_owned(),
            operations_executed: 10_000,
            live_oracle_keys: 245,
            s3_fifo_hits: 1_820,
            sieve_hits: 1_910,
            divergences_found: 0,
        };
        for (dialect, expected_ph) in [
            (SqlDialect::Sqlite, "?"),
            (SqlDialect::Postgres, "$1"),
            (SqlDialect::MySql, "?"),
            (SqlDialect::MariaDb, "?"),
            (SqlDialect::Mssql, "@P1"),
            (SqlDialect::Oracle, ":1"),
        ] {
            let d1 = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::create_fuzz_campaign_runs_ddl(
                dialect,
                DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE,
            )
            .expect("fuzz ddl");
            let d2 = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::create_differential_oracle_checks_ddl(
                dialect,
                DEFAULT_DIFFERENTIAL_ORACLE_CHECKS_TABLE,
            )
            .expect("oracle ddl");
            let d3 = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::create_waf_evasion_regressions_ddl(
                dialect,
                DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
            )
            .expect("evasion ddl");
            assert!(!d1.is_empty() && !d2.is_empty() && !d3.is_empty());

            let q1 = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::insert_fuzz_campaign_run_query(
                dialect,
                DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE,
                &fuzz_row,
            )
            .expect("insert fuzz");
            assert!(q1.sql.contains(expected_ph) && q1.params.len() == 6);

            let q2 = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::insert_differential_oracle_check_query(
                dialect,
                DEFAULT_DIFFERENTIAL_ORACLE_CHECKS_TABLE,
                &oracle_row,
            )
            .expect("insert oracle");
            assert!(q2.sql.contains(expected_ph) && q2.params.len() == 6);

            let sel = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::select_evasion_regressions_by_finding_query(
                dialect,
                DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
                "AUD-10",
            )
            .expect("select evasion");
            assert!(sel.sql.contains(expected_ph) && sel.params.len() == 1);
        }
    }

    #[test]
    fn six_dialect_metamorphic_verifier_proves_zero_sql_injection_leakage() {
        let engines =
            DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::verify_six_dialect_metamorphic_invariants()
                .expect("6-dialect metamorphic check");
        assert_eq!(engines, 6);
    }

    #[test]
    fn rejects_empty_fields_and_formats_errors_cleanly() {
        let bad = PersistedFuzzCampaignRunRow {
            campaign_id: "   ".to_owned(),
            rng_seed: 1,
            mutations_executed: 16,
            waf_blocked_count: 4,
            rag_blocked_count: 4,
            panics_observed: 0,
        };
        let err =
            DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::insert_fuzz_campaign_run_query(
                SqlDialect::Postgres,
                DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE,
                &bad,
            )
            .expect_err("empty campaign_id");
        assert!(err.to_string().contains("campaign_id"));
        assert!(DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::select_evasion_regressions_by_finding_query(
            SqlDialect::Sqlite,
            DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
            "",
        )
        .is_err());
    }
}
