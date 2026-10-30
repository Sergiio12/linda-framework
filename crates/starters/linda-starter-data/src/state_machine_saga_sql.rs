//! 6-Engine Optimistic-CAS Guarded State Machine Persistence Catalog (`linda_state_machine_instances`).
//!
//! Surpasses Java `Spring StateMachine` JPA/Hibernate persistence with a single-table,
//! lock-free optimistic-concurrency (`state_version` CAS) SQL catalog across SQLite,
//! PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and Oracle Database.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing Guarded State Machine instances and rolling FNV-1a/SHA-256 digests.
pub const DEFAULT_STATE_MACHINE_INSTANCES_TABLE: &str = "linda_state_machine_instances";

const MIN_DIGEST_HEX_LEN: usize = 16;
const MAX_DIGEST_HEX_LEN: usize = 64;
const MAX_STALLED_SWEEP_LIMIT: usize = 1_000;

/// Persistent record for a state machine instance at a specific optimistic version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateMachineInstanceRecord {
    pub machine_id: String,
    pub machine_def: String,
    pub current_state: String,
    pub state_version: i64,
    pub is_terminal: bool,
    pub chain_digest_hex: String,
    pub context_json: String,
    pub deadline_epoch_secs: i64,
    pub updated_at_secs: i64,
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
            reason: "state machine persistence field must not be empty",
        }));
    }
    Ok(())
}

fn validate_digest_hex(dialect: SqlDialect, hex_digest: &str) -> Result<(), QueryBuildError> {
    let valid = (MIN_DIGEST_HEX_LEN..=MAX_DIGEST_HEX_LEN).contains(&hex_digest.len())
        && hex_digest.chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: "chain_digest_hex".to_owned(),
            reason: "chain_digest_hex must be 16..=64 ASCII hexadecimal characters",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for optimistic-CAS state machine persistence.
pub struct StateMachineInstanceSqlCatalog;

impl StateMachineInstanceSqlCatalog {
    /// Emits idempotent table + stalled-deadline covering index DDL across all 6 SQL engines.
    pub fn create_state_machine_instances_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_stalled"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                 machine_id TEXT PRIMARY KEY,\n\
                 machine_def TEXT NOT NULL,\n\
                 current_state TEXT NOT NULL,\n\
                 state_version INTEGER NOT NULL CHECK (state_version >= 0),\n\
                 is_terminal INTEGER NOT NULL CHECK (is_terminal IN (0, 1)),\n\
                 chain_digest_hex TEXT NOT NULL,\n\
                 context_json TEXT NOT NULL,\n\
                 deadline_epoch_secs INTEGER NOT NULL,\n\
                 updated_at_secs INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (machine_def, is_terminal, deadline_epoch_secs);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                 machine_id VARCHAR(191) PRIMARY KEY,\n\
                 machine_def VARCHAR(128) NOT NULL,\n\
                 current_state VARCHAR(128) NOT NULL,\n\
                 state_version BIGINT NOT NULL CHECK (state_version >= 0),\n\
                 is_terminal SMALLINT NOT NULL CHECK (is_terminal IN (0, 1)),\n\
                 chain_digest_hex VARCHAR(64) NOT NULL,\n\
                 context_json TEXT NOT NULL,\n\
                 deadline_epoch_secs BIGINT NOT NULL,\n\
                 updated_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (machine_def, is_terminal, deadline_epoch_secs) INCLUDE (\"current_state\", \"state_version\");"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                 machine_id VARCHAR(191) PRIMARY KEY,\n\
                 machine_def VARCHAR(128) NOT NULL,\n\
                 current_state VARCHAR(128) NOT NULL,\n\
                 state_version BIGINT NOT NULL,\n\
                 is_terminal TINYINT NOT NULL,\n\
                 chain_digest_hex VARCHAR(64) NOT NULL,\n\
                 context_json LONGTEXT NOT NULL,\n\
                 deadline_epoch_secs BIGINT NOT NULL,\n\
                 updated_at_secs BIGINT NOT NULL,\n\
                 INDEX {idx_name} (machine_def, is_terminal, deadline_epoch_secs)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {quoted_table} (\n\
                 machine_id NVARCHAR(191) NOT NULL PRIMARY KEY,\n\
                 machine_def NVARCHAR(128) NOT NULL,\n\
                 current_state NVARCHAR(128) NOT NULL,\n\
                 state_version BIGINT NOT NULL CHECK (state_version >= 0),\n\
                 is_terminal TINYINT NOT NULL CHECK (is_terminal IN (0, 1)),\n\
                 chain_digest_hex NVARCHAR(64) NOT NULL,\n\
                 context_json NVARCHAR(MAX) NOT NULL,\n\
                 deadline_epoch_secs BIGINT NOT NULL,\n\
                 updated_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx_name} ON {quoted_table} (machine_def, is_terminal, deadline_epoch_secs) INCLUDE (current_state, state_version);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {quoted_table} (\n\
                 machine_id VARCHAR2(191) PRIMARY KEY,\n\
                 machine_def VARCHAR2(128) NOT NULL,\n\
                 current_state VARCHAR2(128) NOT NULL,\n\
                 state_version NUMBER(19) NOT NULL CHECK (state_version >= 0),\n\
                 is_terminal NUMBER(1) NOT NULL CHECK (is_terminal IN (0, 1)),\n\
                 chain_digest_hex VARCHAR2(64) NOT NULL,\n\
                 context_json CLOB NOT NULL,\n\
                 deadline_epoch_secs NUMBER(19) NOT NULL,\n\
                 updated_at_secs NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx_name} ON {quoted_table} (machine_def, is_terminal, deadline_epoch_secs);"
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized initial state-machine instance INSERT across all 6 SQL engines.
    pub fn insert_initial_instance_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &StateMachineInstanceRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "machine_id", &record.machine_id)?;
        validate_non_empty(dialect, "machine_def", &record.machine_def)?;
        validate_non_empty(dialect, "current_state", &record.current_state)?;
        validate_digest_hex(dialect, &record.chain_digest_hex)?;

        QueryBuilder::insert(dialect, table_name)
            .columns([
                "machine_id",
                "machine_def",
                "current_state",
                "state_version",
                "is_terminal",
                "chain_digest_hex",
                "context_json",
                "deadline_epoch_secs",
                "updated_at_secs",
            ])
            .row([
                SqlValue::Text(record.machine_id.clone()),
                SqlValue::Text(record.machine_def.clone()),
                SqlValue::Text(record.current_state.clone()),
                SqlValue::Int64(record.state_version),
                SqlValue::Int64(i64::from(record.is_terminal)),
                SqlValue::Text(record.chain_digest_hex.clone()),
                SqlValue::Text(record.context_json.clone()),
                SqlValue::Int64(record.deadline_epoch_secs),
                SqlValue::Int64(record.updated_at_secs),
            ])
            .build()
    }

    /// Builds an atomic Compare-And-Swap (`WHERE machine_id = ? AND state_version = ?`)
    /// state transition UPDATE preventing concurrent lost transitions across cluster nodes.
    #[allow(clippy::too_many_arguments)]
    pub fn cas_transition_state_query(
        dialect: SqlDialect,
        table_name: &str,
        machine_id: &str,
        expected_version: i64,
        next_state: &str,
        is_terminal: bool,
        next_digest_hex: &str,
        next_context_json: &str,
        next_deadline_secs: i64,
        updated_at_secs: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "machine_id", machine_id)?;
        validate_non_empty(dialect, "next_state", next_state)?;
        validate_digest_hex(dialect, next_digest_hex)?;
        if expected_version < 0 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "expected_version".to_owned(),
                reason: "expected_version must be >= 0",
            }));
        }

        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);
        let p6 = dialect.placeholder(6);
        let p7 = dialect.placeholder(7);
        let p8 = dialect.placeholder(8);
        let p9 = dialect.placeholder(9);

        let sql = format!(
            "UPDATE {quoted_table} SET \
             current_state = {p1}, \
             state_version = {p2}, \
             is_terminal = {p3}, \
             chain_digest_hex = {p4}, \
             context_json = {p5}, \
             deadline_epoch_secs = {p6}, \
             updated_at_secs = {p7} \
             WHERE machine_id = {p8} AND state_version = {p9}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(next_state.to_owned()),
                SqlValue::Int64(expected_version.saturating_add(1)),
                SqlValue::Int64(i64::from(is_terminal)),
                SqlValue::Text(next_digest_hex.to_owned()),
                SqlValue::Text(next_context_json.to_owned()),
                SqlValue::Int64(next_deadline_secs),
                SqlValue::Int64(updated_at_secs),
                SqlValue::Text(machine_id.to_owned()),
                SqlValue::Int64(expected_version),
            ],
        })
    }

    /// Selects non-terminal state machine instances whose deadline has elapsed (`deadline_epoch_secs <= now`).
    pub fn select_stalled_instances_for_timeout_query(
        dialect: SqlDialect,
        table_name: &str,
        machine_def: &str,
        now_epoch_secs: i64,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "machine_def", machine_def)?;
        if !(1..=MAX_STALLED_SWEEP_LIMIT).contains(&limit) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "limit".to_owned(),
                reason: "stalled state machine query limit must be in 1..=1000",
            }));
        }
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let page_clause = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };
        let sql = format!(
            "SELECT machine_id, machine_def, current_state, state_version, chain_digest_hex, context_json, deadline_epoch_secs \
             FROM {quoted_table} WHERE machine_def = {p1} AND is_terminal = 0 AND deadline_epoch_secs <= {p2} \
             ORDER BY deadline_epoch_secs ASC {page_clause}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(machine_def.to_owned()),
                SqlValue::Int64(now_epoch_secs),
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
    fn generates_state_machine_instances_ddl_across_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let ddl = StateMachineInstanceSqlCatalog::create_state_machine_instances_ddl(
                dialect,
                DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
            )
            .expect("valid DDL across 6 SQL engines");
            assert!(ddl.contains("machine_id"));
            assert!(ddl.contains("state_version"));
            assert!(ddl.contains("chain_digest_hex"));

            assert!(
                StateMachineInstanceSqlCatalog::create_state_machine_instances_ddl(
                    dialect,
                    "bad; DROP TABLE users;--"
                )
                .is_err()
            );
        }
    }

    #[test]
    fn builds_parameterized_initial_insert_and_optimistic_cas_transition_queries() {
        let rec = StateMachineInstanceRecord {
            machine_id: "ord-1001".into(),
            machine_def: "order_fulfillment_v1".into(),
            current_state: "PENDING_PAYMENT".into(),
            state_version: 0,
            is_terminal: false,
            chain_digest_hex: "cbf29ce484222325".into(),
            context_json: r#"{"total_cents":4500}"#.into(),
            deadline_epoch_secs: 1_760_003_600,
            updated_at_secs: 1_760_000_000,
        };
        for dialect in ALL_DIALECTS {
            let ins = StateMachineInstanceSqlCatalog::insert_initial_instance_query(
                dialect,
                DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
                &rec,
            )
            .expect("initial insert query");
            assert_eq!(ins.params.len(), 9);
            if dialect == SqlDialect::Mssql {
                assert!(ins.sql.contains("@P1"));
            }

            let cas = StateMachineInstanceSqlCatalog::cas_transition_state_query(
                dialect,
                DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
                "ord-1001",
                0,
                "PAID",
                false,
                "9f86d081884c7d65",
                r#"{"total_cents":4500,"paid":true}"#,
                1_760_007_200,
                1_760_000_050,
            )
            .expect("optimistic CAS transition query");
            assert!(cas.sql.contains("WHERE machine_id ="));
            assert!(cas.sql.contains("AND state_version ="));
            assert_eq!(cas.params[1], SqlValue::Int64(1));
            assert_eq!(cas.params[8], SqlValue::Int64(0));
        }
    }

    #[test]
    fn selects_stalled_non_terminal_instances_for_deadline_timeout_sweeps() {
        for dialect in ALL_DIALECTS {
            let q = StateMachineInstanceSqlCatalog::select_stalled_instances_for_timeout_query(
                dialect,
                DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
                "order_fulfillment_v1",
                1_760_010_000,
                50,
            )
            .expect("stalled sweep query");
            assert!(q.sql.contains("is_terminal = 0"));
            assert!(q.sql.contains("ORDER BY deadline_epoch_secs ASC"));
            assert_eq!(q.params.len(), 2);
        }
        assert!(
            StateMachineInstanceSqlCatalog::select_stalled_instances_for_timeout_query(
                SqlDialect::Postgres,
                DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
                "order_fulfillment_v1",
                1_760_010_000,
                0,
            )
            .is_err()
        );
    }
}
