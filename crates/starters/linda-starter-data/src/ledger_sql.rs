//! 6-engine Immutable Double-Entry Financial Postings & Trial-Balance SQL Catalog
//! (`linda_starter_data::ledger_sql`).
//!
//! Persists double-entry accounting legs across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server, and Oracle Database with database-level `CHECK` constraints
//! (`amount_minor > 0` and `side IN ('DEBIT', 'CREDIT')`), parameterized account
//! net-balance aggregation, and trial-balance zero-sum audit queries.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing immutable double-entry ledger postings.
pub const DEFAULT_LEDGER_POSTINGS_TABLE: &str = "linda_ledger_postings";

/// 6-engine SQL catalog for double-entry financial ledger persistence & reconciliation.
pub struct DoubleEntryLedgerSqlCatalog;

impl DoubleEntryLedgerSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL with `CHECK` constraints across all 6 SQL engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"posting_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"journal_id\" TEXT NOT NULL, \
                 \"account_code\" TEXT NOT NULL, \
                 \"side\" TEXT NOT NULL CHECK (\"side\" IN ('DEBIT', 'CREDIT')), \
                 \"amount_minor\" INTEGER NOT NULL CHECK (\"amount_minor\" > 0), \
                 \"currency\" TEXT NOT NULL, \
                 \"posted_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"posting_id\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(64) NOT NULL, \
                 \"journal_id\" VARCHAR(128) NOT NULL, \
                 \"account_code\" VARCHAR(64) NOT NULL, \
                 \"side\" VARCHAR(8) NOT NULL CHECK (\"side\" IN ('DEBIT', 'CREDIT')), \
                 \"amount_minor\" BIGINT NOT NULL CHECK (\"amount_minor\" > 0), \
                 \"currency\" CHAR(3) NOT NULL, \
                 \"posted_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `posting_id` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `journal_id` VARCHAR(128) NOT NULL, \
                 `account_code` VARCHAR(64) NOT NULL, \
                 `side` VARCHAR(8) NOT NULL, \
                 `amount_minor` BIGINT NOT NULL, \
                 `currency` CHAR(3) NOT NULL, \
                 `posted_at_millis` BIGINT NOT NULL, \
                 CONSTRAINT `chk_{table_name}_side` CHECK (`side` IN ('DEBIT', 'CREDIT')), \
                 CONSTRAINT `chk_{table_name}_amt` CHECK (`amount_minor` > 0)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [posting_id] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(64) NOT NULL, \
                 [journal_id] NVARCHAR(128) NOT NULL, \
                 [account_code] NVARCHAR(64) NOT NULL, \
                 [side] NVARCHAR(8) NOT NULL CHECK ([side] IN (N'DEBIT', N'CREDIT')), \
                 [amount_minor] BIGINT NOT NULL CHECK ([amount_minor] > 0), \
                 [currency] NCHAR(3) NOT NULL, \
                 [posted_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"posting_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"journal_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"account_code\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"side\" VARCHAR2(8 CHAR) NOT NULL CHECK (\"side\" IN ('DEBIT', 'CREDIT')), \
                 \"amount_minor\" NUMBER(19) NOT NULL CHECK (\"amount_minor\" > 0), \
                 \"currency\" CHAR(3 CHAR) NOT NULL, \
                 \"posted_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an immutable posting leg.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_posting_sql(
        dialect: SqlDialect,
        table_name: &str,
        posting_id: &str,
        tenant_id: &str,
        journal_id: &str,
        account_code: &str,
        side: &str,
        amount_minor: i64,
        currency: &str,
        posted_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "posting_id",
                "tenant_id",
                "journal_id",
                "account_code",
                "side",
                "amount_minor",
                "currency",
                "posted_at_millis",
            ])
            .row([
                SqlValue::from(posting_id),
                SqlValue::from(tenant_id),
                SqlValue::from(journal_id),
                SqlValue::from(account_code),
                SqlValue::from(side),
                SqlValue::Int64(amount_minor),
                SqlValue::from(currency),
                SqlValue::Int64(posted_at_millis),
            ])
            .build()
    }

    /// Computes net `(Debit - Credit)` minor units for `(tenant_id, account_code, currency)`.
    pub fn select_account_balance_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
        account_code: &str,
        currency: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_side = dialect.quote_identifier("side")?;
        let q_amt = dialect.quote_identifier("amount_minor")?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let q_acc = dialect.quote_identifier("account_code")?;
        let q_cur = dialect.quote_identifier("currency")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT COALESCE(SUM(CASE WHEN {q_side} = 'DEBIT' THEN {q_amt} ELSE -{q_amt} END), 0) AS net_minor \
                 FROM {q_table} WHERE {q_tenant} = {p1} AND {q_acc} = {p2} AND {q_cur} = {p3}"
            ),
            params: vec![
                SqlValue::from(tenant_id),
                SqlValue::from(account_code),
                SqlValue::from(currency),
            ],
        })
    }

    /// Audits global Pacioli zero-sum integrity per currency for `tenant_id`
    /// (returns only currencies whose global `SUM(Debit - Credit) <> 0`).
    pub fn select_trial_balance_discrepancy_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_id: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_cur = dialect.quote_identifier("currency")?;
        let q_side = dialect.quote_identifier("side")?;
        let q_amt = dialect.quote_identifier("amount_minor")?;
        let q_tenant = dialect.quote_identifier("tenant_id")?;
        let p1 = dialect.placeholder(1);
        let expr = format!("SUM(CASE WHEN {q_side} = 'DEBIT' THEN {q_amt} ELSE -{q_amt} END)");

        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT {q_cur}, {expr} AS discrepancy_minor FROM {q_table} \
                 WHERE {q_tenant} = {p1} GROUP BY {q_cur} HAVING {expr} <> 0"
            ),
            params: vec![SqlValue::from(tenant_id)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_double_entry_ledger_ddl_insert_balance_and_trial_audit_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = DoubleEntryLedgerSqlCatalog::create_table_ddl(
                dialect,
                DEFAULT_LEDGER_POSTINGS_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("DEBIT"), "{dialect:?}: {ddl}");

            let ins = DoubleEntryLedgerSqlCatalog::insert_posting_sql(
                dialect,
                DEFAULT_LEDGER_POSTINGS_TABLE,
                "post-1",
                "acme",
                "jrn-1",
                "assets:cash:eur",
                "DEBIT",
                10_000,
                "EUR",
                1_760_000_000_000,
            )
            .expect("valid insert");
            assert_eq!(ins.params.len(), 8);

            let bal = DoubleEntryLedgerSqlCatalog::select_account_balance_sql(
                dialect,
                DEFAULT_LEDGER_POSTINGS_TABLE,
                "acme",
                "assets:cash:eur",
                "EUR",
            )
            .expect("valid balance query");
            assert_eq!(bal.params.len(), 3);

            let audit = DoubleEntryLedgerSqlCatalog::select_trial_balance_discrepancy_sql(
                dialect,
                DEFAULT_LEDGER_POSTINGS_TABLE,
                "acme",
            )
            .expect("valid trial balance query");
            assert!(audit.sql.contains("HAVING"), "{}", audit.sql);
            assert_eq!(audit.params.len(), 1);
        }
    }
}
