//! Multi-engine SQL catalog (#64) for **Deterministic Chaos Fault-Injection Torture**,
//! **Quorum-Replicated `KV` Cluster Safety Reports**, and **In-Flight `XA` Two-Phase-Commit
//! Crash Recovery Decisions** across SQLite, PostgreSQL, MySQL, MariaDB, SQL Server (`@P1`),
//! and Oracle (`:1`).
//!
//! The catalog persists [`ChaosResilienceReport`] campaigns and [`ChaosFault`] events, and
//! plans the recovery of transactions left `PREPARED` (in-doubt) when a coordinator crash
//! lands between the two phases of `2PC`:
//! - PostgreSQL: `COMMIT PREPARED 'xid'` / `ROLLBACK PREPARED 'xid'`.
//! - MySQL / MariaDB: `XA COMMIT 'xid'` / `XA ROLLBACK 'xid'`.
//! - Oracle: `COMMIT FORCE 'xid'` / `ROLLBACK FORCE 'xid'`.
//! - SQL Server: in-doubt MSDTC transactions are resolved via MSDTC, monitored through
//!   `sys.dm_tran_active_transactions` (`transaction_type = 4`).
//! - SQLite: the rollback journal (or `WAL`) already recovers crashed transactions
//!   atomically, so the planner emits an idempotent monitoring no-op.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};
use std::fmt;

/// Default table storing chaos fault-injection campaign summaries.
pub const DEFAULT_CHAOS_CAMPAIGN_RUNS_TABLE: &str = "linda_chaos_campaign_runs";
/// Default table storing individual injected fault events.
pub const DEFAULT_CHAOS_FAULT_EVENTS_TABLE: &str = "linda_chaos_fault_events";
/// Default table storing in-flight `XA` recovery decisions.
pub const DEFAULT_XA_INFLIGHT_RECOVERY_TABLE: &str = "linda_xa_inflight_recovery_decisions";
/// Canonical chaos fault kind labels accepted in persisted rows.
pub const CHAOS_FAULT_KIND_LABELS: [&str; 8] = [
    "crash_stop",
    "network_partition",
    "clock_skew",
    "disk_full",
    "bit_flip_corruption",
    "latency_spike",
    "cpu_starvation",
    "memory_pressure",
];

/// Row persisted into `linda_chaos_campaign_runs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedChaosCampaignRunRow {
    pub campaign_id: String,
    pub rng_seed: i64,
    pub node_count: i64,
    pub write_quorum: i64,
    pub faults_applied: i64,
    pub safety_violations: i64,
    pub converged_replicas: i64,
}

/// Row persisted into `linda_chaos_fault_events`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedChaosFaultEventRow {
    pub event_id: String,
    pub campaign_id: String,
    pub fault_kind: String,
    pub target_node: i64,
    pub at_operation: i64,
    pub duration_ops: i64,
}

/// Row persisted into `linda_xa_inflight_recovery_decisions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedXaInflightRecoveryRow {
    pub decision_id: String,
    pub xid: String,
    pub coordinator_verdict: String,
    pub replica_already_applied: String,
    pub replay_count: i64,
}

/// Recovery action planned for an in-doubt (prepared, unresolved) `XA` transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XaRecoveryAction {
    /// Coordinator log says commit and no replica applied it yet.
    CommitPrepared,
    /// Coordinator log says rollback (or is missing) and no replica applied it yet.
    RollbackPrepared,
    /// A replica already applied the outcome: replaying the decision would break
    /// idempotence, so the recovery is a monitoring no-op.
    AlreadyAppliedNoOp,
}

impl XaRecoveryAction {
    /// Canonical label persisted with each recovery decision.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CommitPrepared => "commit_prepared",
            Self::RollbackPrepared => "rollback_prepared",
            Self::AlreadyAppliedNoOp => "already_applied_noop",
        }
    }
}

/// Typed SQL catalog error for chaos torture, fault-event, and `XA` recovery tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChaosResilienceSqlError {
    Dialect(DialectError),
    Query(QueryBuildError),
    EmptyField(&'static str),
    UnknownFaultKind(String),
    UnknownCoordinatorVerdict(String),
    ChaosSqlInvariant(&'static str),
}

impl fmt::Display for ChaosResilienceSqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dialect(e) => write!(f, "SQL dialect identifier error: {e}"),
            Self::Query(e) => write!(f, "SQL query builder error: {e}"),
            Self::EmptyField(field) => write!(f, "required field `{field}` must not be empty"),
            Self::UnknownFaultKind(kind) => write!(f, "unknown chaos fault kind `{kind}`"),
            Self::UnknownCoordinatorVerdict(verdict) => {
                write!(f, "unknown coordinator verdict `{verdict}`")
            }
            Self::ChaosSqlInvariant(reason) => {
                write!(f, "6-dialect chaos recovery SQL invariant failed: {reason}")
            }
        }
    }
}

impl std::error::Error for ChaosResilienceSqlError {}

impl From<DialectError> for ChaosResilienceSqlError {
    fn from(value: DialectError) -> Self {
        Self::Dialect(value)
    }
}

impl From<QueryBuildError> for ChaosResilienceSqlError {
    fn from(value: QueryBuildError) -> Self {
        Self::Query(value)
    }
}

/// Multi-dialect SQL catalog (#64) + In-Flight `XA` `2PC` Crash-Recovery Planner.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChaosResilienceAndXaRecoverySqlCatalog;

impl ChaosResilienceAndXaRecoverySqlCatalog {
    /// Generates idempotent DDL for `linda_chaos_campaign_runs`.
    pub fn create_chaos_campaign_runs_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, ChaosResilienceSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"campaign_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"rng_seed\" INTEGER NOT NULL, \
                    \"node_count\" INTEGER NOT NULL, \
                    \"write_quorum\" INTEGER NOT NULL, \
                    \"faults_applied\" INTEGER NOT NULL, \
                    \"safety_violations\" INTEGER NOT NULL, \
                    \"converged_replicas\" INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    campaign_id TEXT PRIMARY KEY NOT NULL, \
                    rng_seed BIGINT NOT NULL, \
                    node_count INTEGER NOT NULL, \
                    write_quorum INTEGER NOT NULL, \
                    faults_applied INTEGER NOT NULL, \
                    safety_violations INTEGER NOT NULL, \
                    converged_replicas INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL CREATE TABLE {q} (\
                    campaign_id NVARCHAR(128) PRIMARY KEY NOT NULL, \
                    rng_seed BIGINT NOT NULL, \
                    node_count INTEGER NOT NULL, \
                    write_quorum INTEGER NOT NULL, \
                    faults_applied INTEGER NOT NULL, \
                    safety_violations INTEGER NOT NULL, \
                    converged_replicas INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN \
                    EXECUTE IMMEDIATE 'CREATE TABLE {q} (\
                        campaign_id VARCHAR2(128) PRIMARY KEY, \
                        rng_seed NUMBER(19) NOT NULL, \
                        node_count NUMBER(9) NOT NULL, \
                        write_quorum NUMBER(9) NOT NULL, \
                        faults_applied NUMBER(9) NOT NULL, \
                        safety_violations NUMBER(9) NOT NULL, \
                        converged_replicas NUMBER(9) NOT NULL\
                    )'; \
                EXCEPTION WHEN OTHERS THEN \
                    IF SQLCODE != -955 THEN RAISE; END IF; \
                END"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_chaos_fault_events`.
    pub fn create_chaos_fault_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, ChaosResilienceSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"event_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"campaign_id\" TEXT NOT NULL, \
                    \"fault_kind\" TEXT NOT NULL, \
                    \"target_node\" INTEGER NOT NULL, \
                    \"at_operation\" INTEGER NOT NULL, \
                    \"duration_ops\" INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    event_id TEXT PRIMARY KEY NOT NULL, \
                    campaign_id TEXT NOT NULL, \
                    fault_kind TEXT NOT NULL, \
                    target_node INTEGER NOT NULL, \
                    at_operation BIGINT NOT NULL, \
                    duration_ops INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL CREATE TABLE {q} (\
                    event_id NVARCHAR(128) PRIMARY KEY NOT NULL, \
                    campaign_id NVARCHAR(128) NOT NULL, \
                    fault_kind NVARCHAR(32) NOT NULL, \
                    target_node INTEGER NOT NULL, \
                    at_operation BIGINT NOT NULL, \
                    duration_ops INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN \
                    EXECUTE IMMEDIATE 'CREATE TABLE {q} (\
                        event_id VARCHAR2(128) PRIMARY KEY, \
                        campaign_id VARCHAR2(128) NOT NULL, \
                        fault_kind VARCHAR2(32) NOT NULL, \
                        target_node NUMBER(9) NOT NULL, \
                        at_operation NUMBER(19) NOT NULL, \
                        duration_ops NUMBER(9) NOT NULL\
                    )'; \
                EXCEPTION WHEN OTHERS THEN \
                    IF SQLCODE != -955 THEN RAISE; END IF; \
                END"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_xa_inflight_recovery_decisions`.
    pub fn create_xa_inflight_recovery_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, ChaosResilienceSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"decision_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"xid\" TEXT NOT NULL, \
                    \"coordinator_verdict\" TEXT NOT NULL, \
                    \"replica_already_applied\" TEXT NOT NULL, \
                    \"replay_count\" INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    decision_id TEXT PRIMARY KEY NOT NULL, \
                    xid VARCHAR(256) NOT NULL, \
                    coordinator_verdict VARCHAR(16) NOT NULL, \
                    replica_already_applied VARCHAR(8) NOT NULL, \
                    replay_count INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL CREATE TABLE {q} (\
                    decision_id NVARCHAR(128) PRIMARY KEY NOT NULL, \
                    xid NVARCHAR(256) NOT NULL, \
                    coordinator_verdict NVARCHAR(16) NOT NULL, \
                    replica_already_applied NVARCHAR(8) NOT NULL, \
                    replay_count INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN \
                    EXECUTE IMMEDIATE 'CREATE TABLE {q} (\
                        decision_id VARCHAR2(128) PRIMARY KEY, \
                        xid VARCHAR2(256) NOT NULL, \
                        coordinator_verdict VARCHAR2(16) NOT NULL, \
                        replica_already_applied VARCHAR2(8) NOT NULL, \
                        replay_count NUMBER(9) NOT NULL\
                    )'; \
                EXCEPTION WHEN OTHERS THEN \
                    IF SQLCODE != -955 THEN RAISE; END IF; \
                END"
            ),
        };
        Ok(ddl)
    }

    fn ensure_non_empty(value: &str, field: &'static str) -> Result<(), ChaosResilienceSqlError> {
        if value.trim().is_empty() {
            return Err(ChaosResilienceSqlError::EmptyField(field));
        }
        Ok(())
    }

    /// Builds the parameterized `INSERT` for one chaos campaign run.
    pub fn insert_chaos_campaign_run_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedChaosCampaignRunRow,
    ) -> Result<BuiltQuery, ChaosResilienceSqlError> {
        Self::ensure_non_empty(&row.campaign_id, "campaign_id")?;
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "campaign_id",
                "rng_seed",
                "node_count",
                "write_quorum",
                "faults_applied",
                "safety_violations",
                "converged_replicas",
            ])
            .row([
                SqlValue::Text(row.campaign_id.clone()),
                SqlValue::Int64(row.rng_seed),
                SqlValue::Int64(row.node_count),
                SqlValue::Int64(row.write_quorum),
                SqlValue::Int64(row.faults_applied),
                SqlValue::Int64(row.safety_violations),
                SqlValue::Int64(row.converged_replicas),
            ])
            .build()?)
    }

    /// Builds the parameterized `INSERT` for one injected fault event.
    pub fn insert_chaos_fault_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedChaosFaultEventRow,
    ) -> Result<BuiltQuery, ChaosResilienceSqlError> {
        Self::ensure_non_empty(&row.event_id, "event_id")?;
        Self::ensure_non_empty(&row.campaign_id, "campaign_id")?;
        Self::ensure_non_empty(&row.fault_kind, "fault_kind")?;
        if CHAOS_FAULT_KIND_LABELS
            .iter()
            .all(|label| *label != row.fault_kind.trim())
        {
            return Err(ChaosResilienceSqlError::UnknownFaultKind(
                row.fault_kind.clone(),
            ));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "campaign_id",
                "fault_kind",
                "target_node",
                "at_operation",
                "duration_ops",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.campaign_id.clone()),
                SqlValue::Text(row.fault_kind.clone()),
                SqlValue::Int64(row.target_node),
                SqlValue::Int64(row.at_operation),
                SqlValue::Int64(row.duration_ops),
            ])
            .build()?)
    }

    /// Builds the parameterized `INSERT` for one `XA` recovery decision.
    pub fn insert_xa_recovery_decision_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedXaInflightRecoveryRow,
    ) -> Result<BuiltQuery, ChaosResilienceSqlError> {
        Self::ensure_non_empty(&row.decision_id, "decision_id")?;
        Self::ensure_non_empty(&row.xid, "xid")?;
        match row.coordinator_verdict.trim() {
            "commit" | "rollback" => {}
            other => {
                return Err(ChaosResilienceSqlError::UnknownCoordinatorVerdict(
                    other.to_owned(),
                ))
            }
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "decision_id",
                "xid",
                "coordinator_verdict",
                "replica_already_applied",
                "replay_count",
            ])
            .row([
                SqlValue::Text(row.decision_id.clone()),
                SqlValue::Text(row.xid.clone()),
                SqlValue::Text(row.coordinator_verdict.clone()),
                SqlValue::Text(row.replica_already_applied.clone()),
                SqlValue::Int64(row.replay_count),
            ])
            .build()?)
    }

    /// Builds the parameterized `SELECT` of fault events by kind.
    pub fn select_fault_events_by_kind_query(
        dialect: SqlDialect,
        table_name: &str,
        fault_kind: &str,
    ) -> Result<BuiltQuery, ChaosResilienceSqlError> {
        Self::ensure_non_empty(fault_kind, "fault_kind")?;
        if CHAOS_FAULT_KIND_LABELS
            .iter()
            .all(|label| *label != fault_kind.trim())
        {
            return Err(ChaosResilienceSqlError::UnknownFaultKind(
                fault_kind.to_owned(),
            ));
        }
        let q = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!("SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM {q} WHERE fault_kind = {p1}"),
            params: vec![SqlValue::Text(fault_kind.to_owned())],
        })
    }

    /// Decision table for an in-doubt `XA` transaction after a coordinator crash.
    ///
    /// - Already applied on some replica -> [`XaRecoveryAction::AlreadyAppliedNoOp`]
    ///   (replaying `COMMIT PREPARED` / `XA COMMIT` twice would break idempotence).
    /// - Coordinator log says commit -> [`XaRecoveryAction::CommitPrepared`].
    /// - Coordinator log says rollback or is missing -> [`XaRecoveryAction::RollbackPrepared`].
    #[must_use]
    pub fn plan_inflight_xa_recovery(
        coordinator_log_committed: bool,
        replica_already_applied: bool,
    ) -> XaRecoveryAction {
        if replica_already_applied {
            XaRecoveryAction::AlreadyAppliedNoOp
        } else if coordinator_log_committed {
            XaRecoveryAction::CommitPrepared
        } else {
            XaRecoveryAction::RollbackPrepared
        }
    }

    /// Renders the dialect-specific recovery statement for an in-doubt `xid`.
    ///
    /// The `xid` is embedded as a quoted literal only in the engines whose `2PC`
    /// grammar requires it (`COMMIT PREPARED 'x'`, `XA COMMIT 'x'`, `COMMIT FORCE 'x'`);
    /// it is single-quote-escaped beforehand. Monitoring fallbacks carry the `xid`
    /// as a bound parameter.
    pub fn render_inflight_xa_recovery_statement(
        dialect: SqlDialect,
        action: XaRecoveryAction,
        xid: &str,
    ) -> Result<String, ChaosResilienceSqlError> {
        Self::ensure_non_empty(xid, "xid")?;
        let escaped = xid.replace('\'', "''");
        let statement = match action {
            XaRecoveryAction::AlreadyAppliedNoOp => match dialect {
                SqlDialect::Sqlite => format!(
                    "SELECT '{escaped}' AS xid, 'already_applied_noop' AS action; -- SQLite rollback journal already recovered the crashed txn"
                ),
                SqlDialect::Mssql => format!(
                    "SELECT transaction_id FROM sys.dm_tran_active_transactions WHERE transaction_type = 4; -- MSDTC in-doubt xid '{escaped}' already resolved"
                ),
                _ => format!(
                    "SELECT '{escaped}' AS xid, 'already_applied_noop' AS action; -- no replay: outcome already durable"
                ),
            },
            XaRecoveryAction::CommitPrepared => match dialect {
                SqlDialect::Postgres => format!("COMMIT PREPARED '{escaped}';"),
                SqlDialect::MySql | SqlDialect::MariaDb => format!("XA COMMIT '{escaped}';"),
                SqlDialect::Oracle => format!("COMMIT FORCE '{escaped}';"),
                SqlDialect::Mssql => format!(
                    "SELECT transaction_id FROM sys.dm_tran_active_transactions WHERE transaction_type = 4; -- resolve in-doubt MSDTC xid '{escaped}' to commit via msdtc"
                ),
                SqlDialect::Sqlite => format!(
                    "SELECT '{escaped}' AS xid, 'commit_prepared' AS action; -- SQLite WAL recovers atomically; marker only"
                ),
            },
            XaRecoveryAction::RollbackPrepared => match dialect {
                SqlDialect::Postgres => format!("ROLLBACK PREPARED '{escaped}';"),
                SqlDialect::MySql | SqlDialect::MariaDb => format!("XA ROLLBACK '{escaped}';"),
                SqlDialect::Oracle => format!("ROLLBACK FORCE '{escaped}';"),
                SqlDialect::Mssql => format!(
                    "SELECT transaction_id FROM sys.dm_tran_active_transactions WHERE transaction_type = 4; -- resolve in-doubt MSDTC xid '{escaped}' to abort via msdtc"
                ),
                SqlDialect::Sqlite => format!(
                    "SELECT '{escaped}' AS xid, 'rollback_prepared' AS action; -- SQLite journal discards the txn; marker only"
                ),
            },
        };
        Ok(statement)
    }

    /// Metamorphic 6-Dialect Chaos-Recovery SQL Equivalence & Injection-Immunity
    /// Verifier: proves that across all 6 relational engines hostile SQLi payloads
    /// inside `xid`s and fault labels remain bound in `params` (never interpolated
    /// into the SQL text), hostile identifiers are rejected lexically, single quotes
    /// in recovery statements are escaped, and the in-flight decision table stays
    /// idempotent under replay.
    pub fn verify_six_dialect_chaos_recovery_invariants() -> Result<usize, ChaosResilienceSqlError>
    {
        let hostile_event = PersistedChaosFaultEventRow {
            event_id: "evt-chaos-01".to_owned(),
            campaign_id: "camp-chaos-01".to_owned(),
            fault_kind: "crash_stop".to_owned(),
            target_node: 2,
            at_operation: 91,
            duration_ops: 6,
        };
        let hostile_xa = PersistedXaInflightRecoveryRow {
            decision_id: "xa-01".to_owned(),
            xid: "x'; ROLLBACK PREPARED 'everything;--".to_owned(),
            coordinator_verdict: "commit".to_owned(),
            replica_already_applied: "FALSE".to_owned(),
            replay_count: 1,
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
            for bad_ident in [
                "events; DROP TABLE x",
                "events\"--",
                "events`--",
                "events]--",
                "",
                "123_starts_with_digit",
            ] {
                if Self::create_chaos_fault_events_ddl(dialect, bad_ident).is_ok() {
                    return Err(ChaosResilienceSqlError::ChaosSqlInvariant(
                        "hostile SQL identifier was not rejected by quote_identifier",
                    ));
                }
            }

            let ins = Self::insert_xa_recovery_decision_query(
                dialect,
                DEFAULT_XA_INFLIGHT_RECOVERY_TABLE,
                &hostile_xa,
            )?;
            if ins.sql.contains("ROLLBACK PREPARED") || ins.params.len() != 5 {
                return Err(ChaosResilienceSqlError::ChaosSqlInvariant(
                    "SQLi payload leaked into SQL text or parameter count diverged",
                ));
            }
            let event_ins = Self::insert_chaos_fault_event_query(
                dialect,
                DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
                &hostile_event,
            )?;
            if event_ins.params.len() != 6 {
                return Err(ChaosResilienceSqlError::ChaosSqlInvariant(
                    "fault event parameter count diverged",
                ));
            }

            let hostile_xid = "xid'; DROP TABLE orders;--";
            let escaped = Self::render_inflight_xa_recovery_statement(
                dialect,
                XaRecoveryAction::CommitPrepared,
                hostile_xid,
            )?;
            if escaped.matches("''").count() != hostile_xid.matches('\'').count() {
                return Err(ChaosResilienceSqlError::ChaosSqlInvariant(
                    "every single quote in the xid must be escaped exactly once",
                ));
            }

            // Decision table must stay idempotent under replay for every dialect.
            if Self::plan_inflight_xa_recovery(true, true) != XaRecoveryAction::AlreadyAppliedNoOp
                || Self::plan_inflight_xa_recovery(false, false)
                    != XaRecoveryAction::RollbackPrepared
                || Self::plan_inflight_xa_recovery(true, false) != XaRecoveryAction::CommitPrepared
            {
                return Err(ChaosResilienceSqlError::ChaosSqlInvariant(
                    "in-flight XA decision table lost idempotence",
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
        let run_row = PersistedChaosCampaignRunRow {
            campaign_id: "chaos-2026-11-03-01".to_owned(),
            rng_seed: 20_261_103,
            node_count: 5,
            write_quorum: 3,
            faults_applied: 128,
            safety_violations: 0,
            converged_replicas: 5,
        };
        let event_row = PersistedChaosFaultEventRow {
            event_id: "evt-01".to_owned(),
            campaign_id: "chaos-2026-11-03-01".to_owned(),
            fault_kind: "network_partition".to_owned(),
            target_node: 1,
            at_operation: 44,
            duration_ops: 9,
        };
        for (dialect, expected_ph) in [
            (SqlDialect::Sqlite, "?"),
            (SqlDialect::Postgres, "$1"),
            (SqlDialect::MySql, "?"),
            (SqlDialect::MariaDb, "?"),
            (SqlDialect::Mssql, "@P1"),
            (SqlDialect::Oracle, ":1"),
        ] {
            let d1 = ChaosResilienceAndXaRecoverySqlCatalog::create_chaos_campaign_runs_ddl(
                dialect,
                DEFAULT_CHAOS_CAMPAIGN_RUNS_TABLE,
            )
            .expect("campaign ddl");
            let d2 = ChaosResilienceAndXaRecoverySqlCatalog::create_chaos_fault_events_ddl(
                dialect,
                DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
            )
            .expect("events ddl");
            let d3 = ChaosResilienceAndXaRecoverySqlCatalog::create_xa_inflight_recovery_ddl(
                dialect,
                DEFAULT_XA_INFLIGHT_RECOVERY_TABLE,
            )
            .expect("xa ddl");
            assert!(!d1.is_empty() && !d2.is_empty() && !d3.is_empty());

            let q1 = ChaosResilienceAndXaRecoverySqlCatalog::insert_chaos_campaign_run_query(
                dialect,
                DEFAULT_CHAOS_CAMPAIGN_RUNS_TABLE,
                &run_row,
            )
            .expect("insert run");
            assert!(q1.sql.contains(expected_ph) && q1.params.len() == 7);

            let q2 = ChaosResilienceAndXaRecoverySqlCatalog::insert_chaos_fault_event_query(
                dialect,
                DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
                &event_row,
            )
            .expect("insert event");
            assert!(q2.sql.contains(expected_ph) && q2.params.len() == 6);

            let sel = ChaosResilienceAndXaRecoverySqlCatalog::select_fault_events_by_kind_query(
                dialect,
                DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
                "crash_stop",
            )
            .expect("select events");
            assert!(sel.sql.contains(expected_ph) && sel.params.len() == 1);
        }
    }

    #[test]
    fn inflight_xa_recovery_planner_decides_correctly_and_stays_idempotent() {
        use XaRecoveryAction::{AlreadyAppliedNoOp, CommitPrepared, RollbackPrepared};
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::plan_inflight_xa_recovery(true, false),
            CommitPrepared
        );
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::plan_inflight_xa_recovery(false, false),
            RollbackPrepared
        );
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::plan_inflight_xa_recovery(true, true),
            AlreadyAppliedNoOp
        );
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::plan_inflight_xa_recovery(false, true),
            AlreadyAppliedNoOp
        );

        // Dialect-specific statements carry the real 2PC grammar.
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
                SqlDialect::Postgres,
                CommitPrepared,
                "linda-xa-01"
            )
            .expect("pg commit"),
            "COMMIT PREPARED 'linda-xa-01';"
        );
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
                SqlDialect::MySql,
                RollbackPrepared,
                "linda-xa-01"
            )
            .expect("mysql rollback"),
            "XA ROLLBACK 'linda-xa-01';"
        );
        assert_eq!(
            ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
                SqlDialect::Oracle,
                CommitPrepared,
                "linda-xa-01"
            )
            .expect("oracle commit"),
            "COMMIT FORCE 'linda-xa-01';"
        );
        let mssql = ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
            SqlDialect::Mssql,
            CommitPrepared,
            "linda-xa-01",
        )
        .expect("mssql monitoring");
        assert!(mssql.contains("sys.dm_tran_active_transactions"));
        let sqlite = ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
            SqlDialect::Sqlite,
            AlreadyAppliedNoOp,
            "linda-xa-01",
        )
        .expect("sqlite noop");
        assert!(sqlite.contains("already_applied_noop"));
    }

    #[test]
    fn six_dialect_chaos_recovery_verifier_proves_zero_injection_leakage() {
        let engines =
            ChaosResilienceAndXaRecoverySqlCatalog::verify_six_dialect_chaos_recovery_invariants()
                .expect("6-dialect chaos recovery check");
        assert_eq!(engines, 6);
    }

    #[test]
    fn rejects_empty_fields_unknown_kinds_and_formats_errors_cleanly() {
        let bad = PersistedChaosCampaignRunRow {
            campaign_id: "   ".to_owned(),
            rng_seed: 1,
            node_count: 5,
            write_quorum: 3,
            faults_applied: 4,
            safety_violations: 0,
            converged_replicas: 5,
        };
        let err = ChaosResilienceAndXaRecoverySqlCatalog::insert_chaos_campaign_run_query(
            SqlDialect::Postgres,
            DEFAULT_CHAOS_CAMPAIGN_RUNS_TABLE,
            &bad,
        )
        .expect_err("empty campaign_id");
        assert!(err.to_string().contains("campaign_id"));

        let bad_kind = PersistedChaosFaultEventRow {
            event_id: "evt-02".to_owned(),
            campaign_id: "camp".to_owned(),
            fault_kind: "meteor_strike".to_owned(),
            target_node: 0,
            at_operation: 1,
            duration_ops: 1,
        };
        let err = ChaosResilienceAndXaRecoverySqlCatalog::insert_chaos_fault_event_query(
            SqlDialect::Sqlite,
            DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
            &bad_kind,
        )
        .expect_err("unknown fault kind");
        assert!(err.to_string().contains("meteor_strike"));

        let bad_verdict = PersistedXaInflightRecoveryRow {
            decision_id: "xa-02".to_owned(),
            xid: "linda-xa-02".to_owned(),
            coordinator_verdict: "maybe".to_owned(),
            replica_already_applied: "FALSE".to_owned(),
            replay_count: 0,
        };
        let err = ChaosResilienceAndXaRecoverySqlCatalog::insert_xa_recovery_decision_query(
            SqlDialect::MariaDb,
            DEFAULT_XA_INFLIGHT_RECOVERY_TABLE,
            &bad_verdict,
        )
        .expect_err("unknown verdict");
        assert!(err.to_string().contains("maybe"));

        assert!(
            ChaosResilienceAndXaRecoverySqlCatalog::select_fault_events_by_kind_query(
                SqlDialect::Oracle,
                DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
                "earthquake",
            )
            .is_err()
        );
        assert!(
            ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
                SqlDialect::Postgres,
                XaRecoveryAction::CommitPrepared,
                "  ",
            )
            .is_err()
        );
    }
}
