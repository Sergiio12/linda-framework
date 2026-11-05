//! 6-engine Cross-Shard Two-Phase Commit (`2PC` / X/Open `XA`) Coordinator &
//! Indoubt Prepared Transaction Recovery SQL Catalog (`linda_starter_data::xa_two_phase_sql`).
//!
//! Coordinates atomic multi-shard transactions across SQLite (`SAVEPOINT`),
//! PostgreSQL (`PREPARE TRANSACTION` / `COMMIT PREPARED`), MySQL & MariaDB (`XA START` / `XA PREPARE`),
//! Microsoft SQL Server (`BEGIN DISTRIBUTED TRANSACTION` / `SAVE TRANSACTION`), and
//! Oracle Database (`XA` / autonomous coordinator log).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing durable 2PC global transaction coordinator states.
pub const DEFAULT_XA_COORDINATOR_TABLE: &str = "linda_xa_transactions";

/// Lifecycle state of a 2PC / XA global transaction branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XaBranchState {
    Preparing,
    Prepared,
    Committed,
    Aborted,
}

impl XaBranchState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "PREPARING",
            Self::Prepared => "PREPARED",
            Self::Committed => "COMMITTED",
            Self::Aborted => "ABORTED",
        }
    }
}

/// Durable 2PC coordinator record linking a `global_xid` across participating shards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XaGlobalTransactionRecord {
    pub global_xid: String,
    pub tenant_id: String,
    pub participant_shards_csv: String,
    pub state: XaBranchState,
    pub coordinator_node: String,
    pub deadline_millis: i64,
}

fn validate_safe_xid(dialect: SqlDialect, xid: &str) -> Result<String, DialectError> {
    let trimmed = xid.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
    {
        return Err(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: xid.to_owned(),
            reason: "XA global_xid must be 1..=64 ASCII [A-Za-z0-9_:-] characters",
        });
    }
    Ok(trimmed.to_owned())
}

/// 6-engine SQL catalog for 2PC / XA coordinator state transitions, indoubt recovery & native PREPARE DDL.
pub struct XaTwoPhaseSqlCatalog;

impl XaTwoPhaseSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for the 2PC coordinator log across all 6 engines.
    pub fn create_coordinator_table_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"global_xid\" TEXT PRIMARY KEY NOT NULL, \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"participant_shards\" TEXT NOT NULL, \
                 \"xa_state\" TEXT NOT NULL, \
                 \"coordinator_node\" TEXT NOT NULL, \
                 \"deadline_millis\" INTEGER NOT NULL, \
                 \"updated_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"global_xid\" VARCHAR(64) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR(64) NOT NULL, \
                 \"participant_shards\" VARCHAR(512) NOT NULL, \
                 \"xa_state\" VARCHAR(16) NOT NULL, \
                 \"coordinator_node\" VARCHAR(128) NOT NULL, \
                 \"deadline_millis\" BIGINT NOT NULL, \
                 \"updated_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `global_xid` VARCHAR(64) PRIMARY KEY NOT NULL, \
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `participant_shards` VARCHAR(512) NOT NULL, \
                 `xa_state` VARCHAR(16) NOT NULL, \
                 `coordinator_node` VARCHAR(128) NOT NULL, \
                 `deadline_millis` BIGINT NOT NULL, \
                 `updated_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [global_xid] NVARCHAR(64) NOT NULL PRIMARY KEY, \
                 [tenant_id] NVARCHAR(64) NOT NULL, \
                 [participant_shards] NVARCHAR(512) NOT NULL, \
                 [xa_state] NVARCHAR(16) NOT NULL, \
                 [coordinator_node] NVARCHAR(128) NOT NULL, \
                 [deadline_millis] BIGINT NOT NULL, \
                 [updated_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"global_xid\" VARCHAR2(64 CHAR) PRIMARY KEY NOT NULL, \
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"participant_shards\" VARCHAR2(512 CHAR) NOT NULL, \
                 \"xa_state\" VARCHAR2(16 CHAR) NOT NULL, \
                 \"coordinator_node\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"deadline_millis\" NUMBER(19) NOT NULL, \
                 \"updated_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Renders the engine-native Phase-1 `PREPARE` statement for a validated `global_xid`.
    pub fn native_prepare_branch_statement(
        dialect: SqlDialect,
        global_xid: &str,
    ) -> Result<String, DialectError> {
        let xid = validate_safe_xid(dialect, global_xid)?;
        let safe_ident = xid.replace(['-', ':'], "_");
        let stmt = match dialect {
            SqlDialect::Postgres => format!("PREPARE TRANSACTION '{xid}'"),
            SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("XA END '{xid}'; XA PREPARE '{xid}'")
            }
            SqlDialect::Mssql => format!("SAVE TRANSACTION [xa_{safe_ident}]"),
            SqlDialect::Oracle => format!("SAVEPOINT \"xa_{safe_ident}\""),
            SqlDialect::Sqlite => format!("SAVEPOINT \"xa_{safe_ident}\""),
        };
        Ok(stmt)
    }

    /// Renders the engine-native Phase-2 `COMMIT PREPARED` statement for a validated `global_xid`.
    pub fn native_commit_prepared_statement(
        dialect: SqlDialect,
        global_xid: &str,
    ) -> Result<String, DialectError> {
        let xid = validate_safe_xid(dialect, global_xid)?;
        let safe_ident = xid.replace(['-', ':'], "_");
        let stmt = match dialect {
            SqlDialect::Postgres => format!("COMMIT PREPARED '{xid}'"),
            SqlDialect::MySql | SqlDialect::MariaDb => format!("XA COMMIT '{xid}'"),
            SqlDialect::Mssql => "COMMIT TRANSACTION".to_owned(),
            SqlDialect::Oracle => "COMMIT WRITE IMMEDIATE WAIT".to_owned(),
            SqlDialect::Sqlite => format!("RELEASE SAVEPOINT \"xa_{safe_ident}\""),
        };
        Ok(stmt)
    }

    /// Renders the engine-native Phase-2 abort statement for a validated `global_xid`.
    ///
    /// A coordinator that decides to roll back needs the same engine-native
    /// path `COMMIT PREPARED` has: an indoubt `PREPARE TRANSACTION` on
    /// PostgreSQL can only be discarded with `ROLLBACK PREPARED`, and an
    /// indoubt MySQL `XA PREPARE` with `XA ROLLBACK`.
    pub fn native_rollback_prepared_statement(
        dialect: SqlDialect,
        global_xid: &str,
    ) -> Result<String, DialectError> {
        let xid = validate_safe_xid(dialect, global_xid)?;
        let safe_ident = xid.replace(['-', ':'], "_");
        let stmt = match dialect {
            SqlDialect::Postgres => format!("ROLLBACK PREPARED '{xid}'"),
            SqlDialect::MySql | SqlDialect::MariaDb => format!("XA ROLLBACK '{xid}'"),
            SqlDialect::Mssql => format!("ROLLBACK TRANSACTION [xa_{safe_ident}]"),
            SqlDialect::Oracle => format!("ROLLBACK TO SAVEPOINT \"xa_{safe_ident}\""),
            SqlDialect::Sqlite => format!("ROLLBACK TO SAVEPOINT \"xa_{safe_ident}\""),
        };
        Ok(stmt)
    }

    /// Dialect-native `UPSERT` persisting a 2PC coordinator record (`PREPARING -> PREPARED -> COMMITTED|ABORTED`).
    pub fn upsert_global_tx_sql(
        dialect: SqlDialect,
        table_name: &str,
        record: &XaGlobalTransactionRecord,
        updated_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "global_xid")
            .value("global_xid", record.global_xid.clone())
            .value("tenant_id", record.tenant_id.clone())
            .value("participant_shards", record.participant_shards_csv.clone())
            .value("xa_state", record.state.as_str())
            .value("coordinator_node", record.coordinator_node.clone())
            .value("deadline_millis", SqlValue::Int64(record.deadline_millis))
            .value("updated_at_millis", SqlValue::Int64(updated_at_millis))
            .build()
    }

    /// Scans expired `PREPARED` indoubt global transactions requiring coordinator recovery.
    pub fn select_indoubt_prepared_transactions_sql(
        dialect: SqlDialect,
        table_name: &str,
        now_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_xid = dialect.quote_identifier("global_xid")?;
        let q_shards = dialect.quote_identifier("participant_shards")?;
        let q_state = dialect.quote_identifier("xa_state")?;
        let q_deadline = dialect.quote_identifier("deadline_millis")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let sql = format!(
            "SELECT {q_xid}, {q_shards}, {q_deadline} FROM {q_table} \
             WHERE {q_state} = {p1} AND {q_deadline} <= {p2} \
             ORDER BY {q_deadline} ASC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(XaBranchState::Prepared.as_str().to_owned()),
                SqlValue::Int64(now_millis),
            ],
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
    fn creates_xa_coordinator_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = XaTwoPhaseSqlCatalog::create_coordinator_table_ddl(
                dialect,
                DEFAULT_XA_COORDINATOR_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("global_xid"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("participant_shards"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("deadline_millis"), "{dialect:?}: {ddl}");
        }
        assert!(XaTwoPhaseSqlCatalog::create_coordinator_table_ddl(
            SqlDialect::Mssql,
            "bad; DROP TABLE xa"
        )
        .is_err());
    }

    #[test]
    fn renders_native_two_phase_prepare_and_commit_statements_and_rejects_unsafe_xid() {
        let pg_prep =
            XaTwoPhaseSqlCatalog::native_prepare_branch_statement(SqlDialect::Postgres, "tx_9001")
                .unwrap();
        assert_eq!(pg_prep, "PREPARE TRANSACTION 'tx_9001'");
        let pg_commit =
            XaTwoPhaseSqlCatalog::native_commit_prepared_statement(SqlDialect::Postgres, "tx_9001")
                .unwrap();
        assert_eq!(pg_commit, "COMMIT PREPARED 'tx_9001'");

        let mysql_prep =
            XaTwoPhaseSqlCatalog::native_prepare_branch_statement(SqlDialect::MySql, "tx_9001")
                .unwrap();
        assert!(mysql_prep.contains("XA PREPARE 'tx_9001'"));

        let pg_rollback = XaTwoPhaseSqlCatalog::native_rollback_prepared_statement(
            SqlDialect::Postgres,
            "tx_9001",
        )
        .unwrap();
        assert_eq!(pg_rollback, "ROLLBACK PREPARED 'tx_9001'");
        let mysql_rollback =
            XaTwoPhaseSqlCatalog::native_rollback_prepared_statement(SqlDialect::MySql, "tx_9001")
                .unwrap();
        assert!(mysql_rollback.contains("XA ROLLBACK 'tx_9001'"));

        for dialect in ALL_DIALECTS {
            assert!(
                !XaTwoPhaseSqlCatalog::native_prepare_branch_statement(dialect, "tx_9001")
                    .unwrap()
                    .is_empty()
            );
            assert!(
                !XaTwoPhaseSqlCatalog::native_commit_prepared_statement(dialect, "tx_9001")
                    .unwrap()
                    .is_empty()
            );
            assert!(
                !XaTwoPhaseSqlCatalog::native_rollback_prepared_statement(dialect, "tx_9001")
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(XaTwoPhaseSqlCatalog::native_prepare_branch_statement(
            SqlDialect::Postgres,
            "tx'; DROP DATABASE--"
        )
        .is_err());
        assert!(XaTwoPhaseSqlCatalog::native_rollback_prepared_statement(
            SqlDialect::Postgres,
            "tx'; DROP DATABASE--"
        )
        .is_err());
    }

    #[test]
    fn builds_xa_upsert_and_indoubt_recovery_scan_across_all_six_dialects() {
        let rec = XaGlobalTransactionRecord {
            global_xid: "xid-eu-2026-0001".to_owned(),
            tenant_id: "acme-bank".to_owned(),
            participant_shards_csv: "shard-01,shard-04".to_owned(),
            state: XaBranchState::Prepared,
            coordinator_node: "raft-eu-1".to_owned(),
            deadline_millis: 1_760_000_050_000,
        };
        for dialect in ALL_DIALECTS {
            let up = XaTwoPhaseSqlCatalog::upsert_global_tx_sql(
                dialect,
                DEFAULT_XA_COORDINATOR_TABLE,
                &rec,
                1_760_000_000_000,
            )
            .expect("xa upsert");
            assert!(!up.sql.is_empty());

            let scan = XaTwoPhaseSqlCatalog::select_indoubt_prepared_transactions_sql(
                dialect,
                DEFAULT_XA_COORDINATOR_TABLE,
                1_760_000_100_000,
            )
            .expect("indoubt scan");
            assert!(scan.sql.contains("SELECT"));
            assert!(scan.sql.contains("deadline_millis"));
            assert_eq!(scan.params.len(), 2);
        }
    }
}
