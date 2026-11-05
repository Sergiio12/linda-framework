//! Multi-engine SQL catalog (#62) for **Chained `HotStuff` BFT Quorum Certificates & Equivocation Slash Proofs**,
//! **Zero-Trust `Seccomp-BPF` / `Landlock` / `WASI` Sandbox Violations**, and **Skewed `Zipf` Stampede & `Jepsen`
//! Chaos Linearizability Campaigns** across SQLite, PostgreSQL, MySQL, MariaDB, SQL Server (`@P1`), and Oracle (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};
use std::fmt;

/// Default table storing Chained HotStuff BFT quorum certificates and equivocation slash evidence.
pub const DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE: &str = "linda_bft_hotstuff_quorum_certs";
/// Default table storing blocked Seccomp-BPF, Landlock ABI v4, and WASI sandbox capability escapes.
pub const DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE: &str = "linda_sandbox_syscall_violations";
/// Default table storing Zipfian flash-crowd coalescing & Jepsen chaos linearizability campaigns.
pub const DEFAULT_ZIPF_CHAOS_JEPSEN_CAMPAIGNS_TABLE: &str = "linda_zipf_chaos_jepsen_campaigns";

/// Row persisted into `linda_bft_hotstuff_quorum_certs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedBftHotStuffQuorumRow {
    pub qc_id: String,
    pub view_number: i64,
    pub block_hash_hex: String,
    pub signer_count: i64,
    pub aggregate_qc_mac_hex: String,
    pub slashed_validator_id: i64,
}

/// Row persisted into `linda_sandbox_syscall_violations`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedSandboxViolationRow {
    pub violation_id: String,
    pub worker_alias: String,
    pub capability_kind: String,
    pub matched_rule: String,
    pub enforcement_action: String,
    pub target_resource: String,
}

/// Row persisted into `linda_zipf_chaos_jepsen_campaigns`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedZipfChaosCampaignRow {
    pub campaign_id: String,
    pub total_requests: i64,
    pub load_reduction_bps: i64,
    pub recommended_salted_shards: i64,
    pub injected_fault_count: i64,
    pub linearizability_verdict: String,
}

/// Typed SQL catalog error for BFT, zero-trust sandbox, and chaos linearizability tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BftSandboxChaosSqlError {
    Dialect(DialectError),
    Query(QueryBuildError),
    EmptyField(&'static str),
}

impl fmt::Display for BftSandboxChaosSqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dialect(e) => write!(f, "SQL dialect identifier error: {e}"),
            Self::Query(e) => write!(f, "SQL query builder error: {e}"),
            Self::EmptyField(field) => write!(f, "required field `{field}` must not be empty"),
        }
    }
}

impl std::error::Error for BftSandboxChaosSqlError {}

impl From<DialectError> for BftSandboxChaosSqlError {
    fn from(value: DialectError) -> Self {
        Self::Dialect(value)
    }
}

impl From<QueryBuildError> for BftSandboxChaosSqlError {
    fn from(value: QueryBuildError) -> Self {
        Self::Query(value)
    }
}

/// Six-dialect DDL and parameterized query catalog for HotStuff BFT, Sandbox, and Zipf/Jepsen audits.
#[derive(Debug, Clone, Copy, Default)]
pub struct BftQuorumSandboxAuditAndChaosLedgerSqlCatalog;

impl BftQuorumSandboxAuditAndChaosLedgerSqlCatalog {
    /// Generates idempotent DDL for `linda_bft_hotstuff_quorum_certs`.
    pub fn create_bft_hotstuff_quorum_certs_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, BftSandboxChaosSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"qc_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"view_number\" INTEGER NOT NULL, \
                    \"block_hash_hex\" TEXT NOT NULL, \
                    \"signer_count\" INTEGER NOT NULL, \
                    \"aggregate_qc_mac_hex\" TEXT NOT NULL, \
                    \"slashed_validator_id\" INTEGER NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"qc_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"view_number\" BIGINT NOT NULL, \
                    \"block_hash_hex\" VARCHAR(64) NOT NULL, \
                    \"signer_count\" BIGINT NOT NULL, \
                    \"aggregate_qc_mac_hex\" VARCHAR(64) NOT NULL, \
                    \"slashed_validator_id\" BIGINT NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `qc_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `view_number` BIGINT NOT NULL, \
                    `block_hash_hex` VARCHAR(64) NOT NULL, \
                    `signer_count` BIGINT NOT NULL, \
                    `aggregate_qc_mac_hex` VARCHAR(64) NOT NULL, \
                    `slashed_validator_id` BIGINT NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [qc_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [view_number] BIGINT NOT NULL, \
                    [block_hash_hex] NVARCHAR(64) NOT NULL, \
                    [signer_count] BIGINT NOT NULL, \
                    [aggregate_qc_mac_hex] NVARCHAR(64) NOT NULL, \
                    [slashed_validator_id] BIGINT NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"qc_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"view_number\" NUMBER(19) NOT NULL, \
                    \"block_hash_hex\" VARCHAR2(64 CHAR) NOT NULL, \
                    \"signer_count\" NUMBER(19) NOT NULL, \
                    \"aggregate_qc_mac_hex\" VARCHAR2(64 CHAR) NOT NULL, \
                    \"slashed_validator_id\" NUMBER(19) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_sandbox_syscall_violations`.
    pub fn create_sandbox_syscall_violations_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, BftSandboxChaosSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"violation_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"worker_alias\" TEXT NOT NULL, \
                    \"capability_kind\" TEXT NOT NULL, \
                    \"matched_rule\" TEXT NOT NULL, \
                    \"enforcement_action\" TEXT NOT NULL, \
                    \"target_resource\" TEXT NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"violation_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"worker_alias\" VARCHAR(96) NOT NULL, \
                    \"capability_kind\" VARCHAR(48) NOT NULL, \
                    \"matched_rule\" VARCHAR(64) NOT NULL, \
                    \"enforcement_action\" VARCHAR(32) NOT NULL, \
                    \"target_resource\" VARCHAR(256) NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `violation_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `worker_alias` VARCHAR(96) NOT NULL, \
                    `capability_kind` VARCHAR(48) NOT NULL, \
                    `matched_rule` VARCHAR(64) NOT NULL, \
                    `enforcement_action` VARCHAR(32) NOT NULL, \
                    `target_resource` VARCHAR(256) NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [violation_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [worker_alias] NVARCHAR(96) NOT NULL, \
                    [capability_kind] NVARCHAR(48) NOT NULL, \
                    [matched_rule] NVARCHAR(64) NOT NULL, \
                    [enforcement_action] NVARCHAR(32) NOT NULL, \
                    [target_resource] NVARCHAR(256) NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"violation_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"worker_alias\" VARCHAR2(96 CHAR) NOT NULL, \
                    \"capability_kind\" VARCHAR2(48 CHAR) NOT NULL, \
                    \"matched_rule\" VARCHAR2(64 CHAR) NOT NULL, \
                    \"enforcement_action\" VARCHAR2(32 CHAR) NOT NULL, \
                    \"target_resource\" VARCHAR2(256 CHAR) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Generates idempotent DDL for `linda_zipf_chaos_jepsen_campaigns`.
    pub fn create_zipf_chaos_jepsen_campaigns_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, BftSandboxChaosSqlError> {
        let q = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"campaign_id\" TEXT PRIMARY KEY NOT NULL, \
                    \"total_requests\" INTEGER NOT NULL, \
                    \"load_reduction_bps\" INTEGER NOT NULL, \
                    \"recommended_salted_shards\" INTEGER NOT NULL, \
                    \"injected_fault_count\" INTEGER NOT NULL, \
                    \"linearizability_verdict\" TEXT NOT NULL\
                );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    \"campaign_id\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                    \"total_requests\" BIGINT NOT NULL, \
                    \"load_reduction_bps\" BIGINT NOT NULL, \
                    \"recommended_salted_shards\" BIGINT NOT NULL, \
                    \"injected_fault_count\" BIGINT NOT NULL, \
                    \"linearizability_verdict\" VARCHAR(64) NOT NULL\
                );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                    `campaign_id` VARCHAR(96) PRIMARY KEY NOT NULL, \
                    `total_requests` BIGINT NOT NULL, \
                    `load_reduction_bps` BIGINT NOT NULL, \
                    `recommended_salted_shards` BIGINT NOT NULL, \
                    `injected_fault_count` BIGINT NOT NULL, \
                    `linearizability_verdict` VARCHAR(64) NOT NULL\
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                    [campaign_id] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                    [total_requests] BIGINT NOT NULL, \
                    [load_reduction_bps] BIGINT NOT NULL, \
                    [recommended_salted_shards] BIGINT NOT NULL, \
                    [injected_fault_count] BIGINT NOT NULL, \
                    [linearizability_verdict] NVARCHAR(64) NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q} (\
                    \"campaign_id\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                    \"total_requests\" NUMBER(19) NOT NULL, \
                    \"load_reduction_bps\" NUMBER(10) NOT NULL, \
                    \"recommended_salted_shards\" NUMBER(10) NOT NULL, \
                    \"injected_fault_count\" NUMBER(10) NOT NULL, \
                    \"linearizability_verdict\" VARCHAR2(64 CHAR) NOT NULL\
                )"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized INSERT for a HotStuff BFT Quorum Certificate record.
    pub fn insert_bft_quorum_cert_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedBftHotStuffQuorumRow,
    ) -> Result<BuiltQuery, BftSandboxChaosSqlError> {
        if row.qc_id.trim().is_empty() {
            return Err(BftSandboxChaosSqlError::EmptyField("qc_id"));
        }
        if row.block_hash_hex.trim().is_empty() {
            return Err(BftSandboxChaosSqlError::EmptyField("block_hash_hex"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "qc_id",
                "view_number",
                "block_hash_hex",
                "signer_count",
                "aggregate_qc_mac_hex",
                "slashed_validator_id",
            ])
            .row([
                SqlValue::Text(row.qc_id.clone()),
                SqlValue::Int64(row.view_number),
                SqlValue::Text(row.block_hash_hex.clone()),
                SqlValue::Int64(row.signer_count),
                SqlValue::Text(row.aggregate_qc_mac_hex.clone()),
                SqlValue::Int64(row.slashed_validator_id),
            ])
            .build()?)
    }

    /// Parameterized INSERT for a Seccomp-BPF / Landlock / WASI sandbox violation event.
    pub fn insert_sandbox_violation_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSandboxViolationRow,
    ) -> Result<BuiltQuery, BftSandboxChaosSqlError> {
        if row.violation_id.trim().is_empty() {
            return Err(BftSandboxChaosSqlError::EmptyField("violation_id"));
        }
        if row.worker_alias.trim().is_empty() {
            return Err(BftSandboxChaosSqlError::EmptyField("worker_alias"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "violation_id",
                "worker_alias",
                "capability_kind",
                "matched_rule",
                "enforcement_action",
                "target_resource",
            ])
            .row([
                SqlValue::Text(row.violation_id.clone()),
                SqlValue::Text(row.worker_alias.clone()),
                SqlValue::Text(row.capability_kind.clone()),
                SqlValue::Text(row.matched_rule.clone()),
                SqlValue::Text(row.enforcement_action.clone()),
                SqlValue::Text(row.target_resource.clone()),
            ])
            .build()?)
    }

    /// Parameterized INSERT for a Zipfian stampede + Jepsen chaos campaign run.
    pub fn insert_zipf_chaos_campaign_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedZipfChaosCampaignRow,
    ) -> Result<BuiltQuery, BftSandboxChaosSqlError> {
        if row.campaign_id.trim().is_empty() {
            return Err(BftSandboxChaosSqlError::EmptyField("campaign_id"));
        }
        Ok(QueryBuilder::insert(dialect, table_name)
            .columns([
                "campaign_id",
                "total_requests",
                "load_reduction_bps",
                "recommended_salted_shards",
                "injected_fault_count",
                "linearizability_verdict",
            ])
            .row([
                SqlValue::Text(row.campaign_id.clone()),
                SqlValue::Int64(row.total_requests),
                SqlValue::Int64(row.load_reduction_bps),
                SqlValue::Int64(row.recommended_salted_shards),
                SqlValue::Int64(row.injected_fault_count),
                SqlValue::Text(row.linearizability_verdict.clone()),
            ])
            .build()?)
    }

    /// Parameterized SELECT of sandbox violations filtered by enforcement action and worker alias.
    pub fn select_sandbox_violations_by_action_query(
        dialect: SqlDialect,
        table_name: &str,
        enforcement_action: &str,
        worker_alias: &str,
    ) -> Result<BuiltQuery, BftSandboxChaosSqlError> {
        if enforcement_action.trim().is_empty() {
            return Err(BftSandboxChaosSqlError::EmptyField("enforcement_action"));
        }
        let q = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT violation_id, worker_alias, capability_kind, matched_rule, enforcement_action, target_resource \
                 FROM {q} WHERE enforcement_action = {p1} AND worker_alias = {p2} ORDER BY violation_id DESC"
            ),
            params: vec![
                SqlValue::Text(enforcement_action.to_owned()),
                SqlValue::Text(worker_alias.to_owned()),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_idempotent_bft_sandbox_and_zipf_chaos_ddl_across_all_six_sql_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let bft_ddl = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::create_bft_hotstuff_quorum_certs_ddl(
                dialect,
                DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE,
            )
            .unwrap();
            let sb_ddl = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::create_sandbox_syscall_violations_ddl(
                dialect,
                DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
            )
            .unwrap();
            let ch_ddl = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::create_zipf_chaos_jepsen_campaigns_ddl(
                dialect,
                DEFAULT_ZIPF_CHAOS_JEPSEN_CAMPAIGNS_TABLE,
            )
            .unwrap();
            assert!(bft_ddl.contains(DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE));
            assert!(sb_ddl.contains(DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE));
            assert!(ch_ddl.contains(DEFAULT_ZIPF_CHAOS_JEPSEN_CAMPAIGNS_TABLE));
        }
    }

    #[test]
    fn parameterizes_bft_sandbox_and_chaos_queries_across_postgres_mssql_and_oracle() {
        let qc_row = PersistedBftHotStuffQuorumRow {
            qc_id: "qc-view-3'; DROP TABLE users; --".into(),
            view_number: 3,
            block_hash_hex: "ab".repeat(32),
            signer_count: 5,
            aggregate_qc_mac_hex: "cd".repeat(32),
            slashed_validator_id: -1,
        };
        let pg = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::insert_bft_quorum_cert_query(
            SqlDialect::Postgres,
            DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE,
            &qc_row,
        )
        .unwrap();
        assert!(pg.sql.contains("$1") && pg.sql.contains("$6"));
        assert!(!pg.sql.contains("DROP TABLE"));
        assert_eq!(pg.params.len(), 6);

        let sb_row = PersistedSandboxViolationRow {
            violation_id: "vio-001".into(),
            worker_alias: "wasi-tenant-a".into(),
            capability_kind: "Syscall".into(),
            matched_rule: "SECCOMP_RET_KILL_PROCESS_KERNEL_ESCAPE".into(),
            enforcement_action: "KillProcess".into(),
            target_resource: "ptrace".into(),
        };
        let mssql = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::insert_sandbox_violation_query(
            SqlDialect::Mssql,
            DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
            &sb_row,
        )
        .unwrap();
        assert!(mssql.sql.contains("@P1") && mssql.sql.contains("@P6"));

        let camp_row = PersistedZipfChaosCampaignRow {
            campaign_id: "camp-jepsen-1".into(),
            total_requests: 50_000,
            load_reduction_bps: 9_420,
            recommended_salted_shards: 8,
            injected_fault_count: 4,
            linearizability_verdict: "PASS_LINEARIZABLE".into(),
        };
        let ora = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::insert_zipf_chaos_campaign_query(
            SqlDialect::Oracle,
            DEFAULT_ZIPF_CHAOS_JEPSEN_CAMPAIGNS_TABLE,
            &camp_row,
        )
        .unwrap();
        assert!(ora.sql.contains(":1") && ora.sql.contains(":6"));

        let sel =
            BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::select_sandbox_violations_by_action_query(
                SqlDialect::Postgres,
                DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
                "KillProcess",
                "wasi-tenant-a",
            )
            .unwrap();
        assert!(sel.sql.contains("$1") && sel.sql.contains("$2"));
        assert_eq!(sel.params.len(), 2);
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_bft_sandbox_chaos_fields() {
        assert!(
            BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::create_bft_hotstuff_quorum_certs_ddl(
                SqlDialect::Postgres,
                "bad_table; DROP TABLE x;",
            )
            .is_err()
        );
        let empty_qc = PersistedBftHotStuffQuorumRow {
            qc_id: "   ".into(),
            view_number: 1,
            block_hash_hex: "aa".repeat(32),
            signer_count: 3,
            aggregate_qc_mac_hex: "bb".repeat(32),
            slashed_validator_id: -1,
        };
        assert!(
            BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::insert_bft_quorum_cert_query(
                SqlDialect::Sqlite,
                DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE,
                &empty_qc,
            )
            .is_err()
        );
        assert!(
            BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::select_sandbox_violations_by_action_query(
                SqlDialect::MySql,
                DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
                "",
                "worker-0",
            )
            .is_err()
        );
    }
}
