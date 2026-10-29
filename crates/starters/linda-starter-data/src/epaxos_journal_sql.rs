//! 6-Engine Moraru-Andersen-Kaminsky `EPaxos` Leaderless Instance Log & Dependency Graph SQL Catalog.
//!
//! Persists egalitarian consensus command-instance slots `(replica_id, instance_seq)`, monotonic
//! sequence numbers `seq`, and causal dependency edges `deps_csv` across SQLite, PostgreSQL,
//! MySQL, MariaDB, SQL Server (`T-SQL`), and Oracle (`PL/SQL`) for crash recovery and Tarjan SCC replay.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing `EPaxos` leaderless command slots, sequences, and dependency graphs.
pub const DEFAULT_EPAXOS_INSTANCES_TABLE: &str = "linda_epaxos_instances";

/// Persistent `EPaxos` command-instance slot across replicas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpaxosCommandSlotRecord {
    pub slot_key: String,
    pub replica_id: i64,
    pub instance_seq: i64,
    pub ballot_epoch: i64,
    pub committed_seq: i64,
    pub deps_csv: String,
    pub status: String,
    pub command_payload_hex: String,
}

/// Multi-engine SQL catalog for `EPaxos` leaderless consensus recovery and Tarjan SCC replay.
pub struct EpaxosInstanceSqlCatalog;

impl EpaxosInstanceSqlCatalog {
    /// Generates idempotent 6-engine DDL for `linda_epaxos_instances`.
    pub fn create_epaxos_instances_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"slot_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"replica_id\" INTEGER NOT NULL, \
                 \"instance_seq\" INTEGER NOT NULL, \
                 \"ballot_epoch\" INTEGER NOT NULL, \
                 \"committed_seq\" INTEGER NOT NULL, \
                 \"deps_csv\" TEXT NOT NULL, \
                 \"status\" TEXT NOT NULL, \
                 \"command_payload_hex\" TEXT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_status_seq\" \
                 ON {q_table} (\"status\", \"committed_seq\", \"replica_id\", \"instance_seq\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"slot_key\" VARCHAR(96) PRIMARY KEY NOT NULL, \
                 \"replica_id\" BIGINT NOT NULL, \
                 \"instance_seq\" BIGINT NOT NULL, \
                 \"ballot_epoch\" BIGINT NOT NULL, \
                 \"committed_seq\" BIGINT NOT NULL, \
                 \"deps_csv\" TEXT NOT NULL, \
                 \"status\" VARCHAR(24) NOT NULL, \
                 \"command_payload_hex\" TEXT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_status_seq\" \
                 ON {q_table} (\"status\", \"committed_seq\", \"replica_id\", \"instance_seq\") \
                 INCLUDE (\"deps_csv\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `slot_key` VARCHAR(96) PRIMARY KEY NOT NULL, \
                 `replica_id` BIGINT NOT NULL, \
                 `instance_seq` BIGINT NOT NULL, \
                 `ballot_epoch` BIGINT NOT NULL, \
                 `committed_seq` BIGINT NOT NULL, \
                 `deps_csv` TEXT NOT NULL, \
                 `status` VARCHAR(24) NOT NULL, \
                 `command_payload_hex` MEDIUMTEXT NOT NULL, \
                 INDEX `idx_{table_name}_status_seq` (`status`, `committed_seq`, `replica_id`, `instance_seq`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [slot_key] NVARCHAR(96) NOT NULL PRIMARY KEY, \
                 [replica_id] BIGINT NOT NULL, \
                 [instance_seq] BIGINT NOT NULL, \
                 [ballot_epoch] BIGINT NOT NULL, \
                 [committed_seq] BIGINT NOT NULL, \
                 [deps_csv] NVARCHAR(MAX) NOT NULL, \
                 [status] NVARCHAR(24) NOT NULL, \
                 [command_payload_hex] NVARCHAR(MAX) NOT NULL, \
                 INDEX [idx_{table_name}_status_seq] NONCLUSTERED ([status], [committed_seq], [replica_id], [instance_seq]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"slot_key\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL, \
                 \"replica_id\" NUMBER(10) NOT NULL, \
                 \"instance_seq\" NUMBER(19) NOT NULL, \
                 \"ballot_epoch\" NUMBER(19) NOT NULL, \
                 \"committed_seq\" NUMBER(19) NOT NULL, \
                 \"deps_csv\" CLOB NOT NULL, \
                 \"status\" VARCHAR2(24 CHAR) NOT NULL, \
                 \"command_payload_hex\" CLOB NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` persisting an `EPaxos` command-instance slot.
    pub fn upsert_instance_slot_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &EpaxosCommandSlotRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let valid_status = matches!(
            record.status.as_str(),
            "PREACCEPTED" | "ACCEPTED" | "COMMITTED" | "EXECUTED"
        );
        if record.slot_key.trim().is_empty()
            || record.replica_id < 0
            || record.instance_seq <= 0
            || record.ballot_epoch < 0
            || record.committed_seq < 0
            || !valid_status
            || record.command_payload_hex.trim().is_empty()
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: record.slot_key.clone(),
                reason: "slot_key non-empty, replica_id >= 0, instance_seq > 0, valid EPaxos status, and non-empty payload hex",
            }));
        }
        QueryBuilder::upsert(dialect, table_name, "slot_key")
            .value("slot_key", record.slot_key.clone())
            .value("replica_id", record.replica_id)
            .value("instance_seq", record.instance_seq)
            .value("ballot_epoch", record.ballot_epoch)
            .value("committed_seq", record.committed_seq)
            .value("deps_csv", record.deps_csv.clone())
            .value("status", record.status.clone())
            .value("command_payload_hex", record.command_payload_hex.clone())
            .build()
    }

    /// Selects `COMMITTED` (not yet `EXECUTED`) `EPaxos` slots ordered deterministically for Tarjan SCC replay.
    pub fn select_committed_unexecuted_slots_query(
        dialect: SqlDialect,
        table_name: &str,
        batch_limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if batch_limit == 0 || batch_limit > 10_000 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: batch_limit.to_string(),
                reason: "batch_limit must be in 1..=10000",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let c_slot = dialect.quote_identifier("slot_key")?;
        let c_rep = dialect.quote_identifier("replica_id")?;
        let c_inst = dialect.quote_identifier("instance_seq")?;
        let c_seq = dialect.quote_identifier("committed_seq")?;
        let c_deps = dialect.quote_identifier("deps_csv")?;
        let c_payload = dialect.quote_identifier("command_payload_hex")?;
        let c_status = dialect.quote_identifier("status")?;
        let p1 = dialect.placeholder(1);
        let tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {batch_limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {batch_limit}")
            }
        };
        let sql = format!(
            "SELECT {c_slot}, {c_rep}, {c_inst}, {c_seq}, {c_deps}, {c_payload} \
             FROM {q_table} WHERE {c_status} = {p1} \
             ORDER BY {c_seq} ASC, {c_rep} ASC, {c_inst} ASC {tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text("COMMITTED".to_owned())],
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
    fn creates_epaxos_instances_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = EpaxosInstanceSqlCatalog::create_epaxos_instances_ddl(
                dialect,
                DEFAULT_EPAXOS_INSTANCES_TABLE,
            )
            .expect("valid epaxos instances ddl");
            assert!(ddl.contains("linda_epaxos_instances"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("committed_seq"), "{dialect:?}: {ddl}");
        }
        assert!(EpaxosInstanceSqlCatalog::create_epaxos_instances_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_epaxos_slot_upsert_and_validates_status_enum() {
        let rec = EpaxosCommandSlotRecord {
            slot_key: "r0:i42".to_owned(),
            replica_id: 0,
            instance_seq: 42,
            ballot_epoch: 1,
            committed_seq: 7,
            deps_csv: "r1:i9,r2:i4".to_owned(),
            status: "COMMITTED".to_owned(),
            command_payload_hex: "deadbeef".to_owned(),
        };
        for dialect in ALL_DIALECTS {
            let q = EpaxosInstanceSqlCatalog::upsert_instance_slot_query(
                dialect,
                DEFAULT_EPAXOS_INSTANCES_TABLE,
                &rec,
            )
            .expect("upsert epaxos slot");
            assert_eq!(q.params.len(), 8);
        }
        let mut bad = rec;
        bad.status = "BOGUS".to_owned();
        assert!(EpaxosInstanceSqlCatalog::upsert_instance_slot_query(
            SqlDialect::Sqlite,
            DEFAULT_EPAXOS_INSTANCES_TABLE,
            &bad,
        )
        .is_err());
    }

    #[test]
    fn selects_committed_unexecuted_epaxos_slots_ordered_for_tarjan_scc_replay() {
        for dialect in ALL_DIALECTS {
            let q = EpaxosInstanceSqlCatalog::select_committed_unexecuted_slots_query(
                dialect,
                DEFAULT_EPAXOS_INSTANCES_TABLE,
                128,
            )
            .expect("select committed unexecuted slots");
            assert!(q.sql.contains("ORDER BY"), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 1);
        }
        assert!(
            EpaxosInstanceSqlCatalog::select_committed_unexecuted_slots_query(
                SqlDialect::Oracle,
                DEFAULT_EPAXOS_INSTANCES_TABLE,
                0,
            )
            .is_err()
        );
    }
}
