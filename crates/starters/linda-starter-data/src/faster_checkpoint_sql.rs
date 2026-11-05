//! 6-Engine `FASTER` Concurrent Prefix Recovery (`CPR`) Fuzzy Checkpoint SQL Catalog.
//!
//! Persists SIGMOD 2018 `FASTER` HybridLog + HashIndex fuzzy checkpoint tokens (`cpr_token_uuid`,
//! `epoch_id`, `head_address`, `readonly_address`, `tail_address`, `cpr_phase`, `snapshot_uri`)
//! across SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and Oracle Database.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing `FASTER` CPR fuzzy checkpoint metadata & recovery tokens.
pub const DEFAULT_FASTER_CHECKPOINTS_TABLE: &str = "linda_faster_checkpoints";

/// Persistent `FASTER` CPR fuzzy checkpoint record across all 6 relational engines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FasterCheckpointTokenRecord {
    pub cpr_token_uuid: String,
    pub namespace: String,
    pub epoch_id: i64,
    pub head_address: i64,
    pub readonly_address: i64,
    pub tail_address: i64,
    pub cpr_phase: String,
    pub snapshot_uri: String,
    pub completed_at_secs: i64,
}

fn validate_non_empty(
    dialect: SqlDialect,
    field: &'static str,
    val: &str,
) -> Result<(), QueryBuildError> {
    if val.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "FASTER CPR field must not be empty",
        }));
    }
    Ok(())
}

fn validate_cpr_phase(dialect: SqlDialect, phase: &str) -> Result<(), QueryBuildError> {
    if !matches!(phase, "PREPARE" | "IN_PROGRESS" | "COMMITTED" | "ABORTED") {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: "cpr_phase".to_owned(),
            reason: "FASTER cpr_phase must be PREPARE, IN_PROGRESS, COMMITTED, or ABORTED",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for `FASTER` CPR fuzzy checkpoints (`PREPARE` -> `IN_PROGRESS` -> `COMMITTED`).
pub struct FasterCheckpointSqlCatalog;

impl FasterCheckpointSqlCatalog {
    pub fn create_faster_checkpoints_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_ns_epoch"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    cpr_token_uuid TEXT PRIMARY KEY NOT NULL,\n\
                    namespace TEXT NOT NULL,\n\
                    epoch_id INTEGER NOT NULL,\n\
                    head_address INTEGER NOT NULL,\n\
                    readonly_address INTEGER NOT NULL,\n\
                    tail_address INTEGER NOT NULL,\n\
                    cpr_phase TEXT NOT NULL,\n\
                    snapshot_uri TEXT NOT NULL,\n\
                    completed_at_secs INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (namespace, cpr_phase, epoch_id DESC);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    cpr_token_uuid VARCHAR(64) PRIMARY KEY,\n\
                    namespace VARCHAR(128) NOT NULL,\n\
                    epoch_id BIGINT NOT NULL,\n\
                    head_address BIGINT NOT NULL,\n\
                    readonly_address BIGINT NOT NULL,\n\
                    tail_address BIGINT NOT NULL,\n\
                    cpr_phase VARCHAR(24) NOT NULL,\n\
                    snapshot_uri VARCHAR(512) NOT NULL,\n\
                    completed_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (namespace, cpr_phase, epoch_id DESC);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    cpr_token_uuid VARCHAR(64) PRIMARY KEY,\n\
                    namespace VARCHAR(128) NOT NULL,\n\
                    epoch_id BIGINT NOT NULL,\n\
                    head_address BIGINT NOT NULL,\n\
                    readonly_address BIGINT NOT NULL,\n\
                    tail_address BIGINT NOT NULL,\n\
                    cpr_phase VARCHAR(24) NOT NULL,\n\
                    snapshot_uri VARCHAR(512) NOT NULL,\n\
                    completed_at_secs BIGINT NOT NULL,\n\
                    INDEX {idx_name} (namespace, cpr_phase, epoch_id DESC)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                     CREATE TABLE {quoted_table} (\n\
                         cpr_token_uuid NVARCHAR(64) NOT NULL PRIMARY KEY,\n\
                         namespace NVARCHAR(128) NOT NULL,\n\
                         epoch_id BIGINT NOT NULL,\n\
                         head_address BIGINT NOT NULL,\n\
                         readonly_address BIGINT NOT NULL,\n\
                         tail_address BIGINT NOT NULL,\n\
                         cpr_phase NVARCHAR(24) NOT NULL,\n\
                         snapshot_uri NVARCHAR(512) NOT NULL,\n\
                         completed_at_secs BIGINT NOT NULL\n\
                     );\n\
                     CREATE INDEX {idx_name} ON {quoted_table} (namespace, cpr_phase, epoch_id DESC);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {quoted_table} (\n\
                    cpr_token_uuid VARCHAR2(64) PRIMARY KEY,\n\
                    namespace VARCHAR2(128) NOT NULL,\n\
                    epoch_id NUMBER(19) NOT NULL,\n\
                    head_address NUMBER(19) NOT NULL,\n\
                    readonly_address NUMBER(19) NOT NULL,\n\
                    tail_address NUMBER(19) NOT NULL,\n\
                    cpr_phase VARCHAR2(24) NOT NULL,\n\
                    snapshot_uri VARCHAR2(512) NOT NULL,\n\
                    completed_at_secs NUMBER(19) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    pub fn insert_checkpoint_token_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &FasterCheckpointTokenRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "cpr_token_uuid", &record.cpr_token_uuid)?;
        validate_non_empty(dialect, "namespace", &record.namespace)?;
        validate_non_empty(dialect, "snapshot_uri", &record.snapshot_uri)?;
        validate_cpr_phase(dialect, &record.cpr_phase)?;
        if record.epoch_id < 1
            || record.head_address < 0
            || record.readonly_address < record.head_address
            || record.tail_address < record.readonly_address
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "faster_addresses".to_owned(),
                reason: "FASTER CPR requires epoch_id >= 1 and 0 <= head_address <= readonly_address <= tail_address",
            }));
        }

        QueryBuilder::upsert(dialect, table_name, "cpr_token_uuid")
            .value(
                "cpr_token_uuid",
                SqlValue::Text(record.cpr_token_uuid.clone()),
            )
            .value("namespace", SqlValue::Text(record.namespace.clone()))
            .value("epoch_id", SqlValue::Int64(record.epoch_id))
            .value("head_address", SqlValue::Int64(record.head_address))
            .value("readonly_address", SqlValue::Int64(record.readonly_address))
            .value("tail_address", SqlValue::Int64(record.tail_address))
            .value("cpr_phase", SqlValue::Text(record.cpr_phase.clone()))
            .value("snapshot_uri", SqlValue::Text(record.snapshot_uri.clone()))
            .value(
                "completed_at_secs",
                SqlValue::Int64(record.completed_at_secs),
            )
            .build()
    }

    pub fn transition_cpr_phase_query(
        dialect: SqlDialect,
        table_name: &str,
        cpr_token_uuid: &str,
        new_phase: &str,
        completed_at_secs: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "cpr_token_uuid", cpr_token_uuid)?;
        validate_cpr_phase(dialect, new_phase)?;
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let sql = format!(
            "UPDATE {quoted_table} SET cpr_phase = {p1}, completed_at_secs = {p2} WHERE cpr_token_uuid = {p3}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(new_phase.to_owned()),
                SqlValue::Int64(completed_at_secs),
                SqlValue::Text(cpr_token_uuid.to_owned()),
            ],
        })
    }

    pub fn select_latest_committed_checkpoints_query(
        dialect: SqlDialect,
        table_name: &str,
        namespace: &str,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "namespace", namespace)?;
        if !(1..=1_000).contains(&limit) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "limit".to_owned(),
                reason: "FASTER CPR checkpoint recovery limit must be in 1..=1000",
            }));
        }
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let page_clause = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };
        let sql = format!(
            "SELECT cpr_token_uuid, namespace, epoch_id, head_address, readonly_address, tail_address, cpr_phase, snapshot_uri, completed_at_secs \
             FROM {quoted_table} WHERE namespace = {p1} AND cpr_phase = 'COMMITTED' ORDER BY epoch_id DESC {page_clause}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(namespace.to_owned())],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_faster_cpr_checkpoints_ddl_across_all_six_sql_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = FasterCheckpointSqlCatalog::create_faster_checkpoints_ddl(
                dialect,
                DEFAULT_FASTER_CHECKPOINTS_TABLE,
            )
            .expect("valid FASTER CPR DDL");
            assert!(ddl.contains("cpr_token_uuid"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("readonly_address"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("cpr_phase"), "{dialect:?}: {ddl}");
        }
        assert!(FasterCheckpointSqlCatalog::create_faster_checkpoints_ddl(
            SqlDialect::Postgres,
            "bad;drop"
        )
        .is_err());
    }

    #[test]
    fn builds_insert_and_cpr_phase_transition_queries_and_enforces_address_monotonicity() {
        let rec = FasterCheckpointTokenRecord {
            cpr_token_uuid: "cpr-01967f00-0001".to_owned(),
            namespace: "orders-kv".to_owned(),
            epoch_id: 42,
            head_address: 4_096,
            readonly_address: 65_536,
            tail_address: 131_072,
            cpr_phase: "PREPARE".to_owned(),
            snapshot_uri: "smb3://nvme-tier/orders-kv/cpr-42.snap".to_owned(),
            completed_at_secs: 1_760_000_000,
        };
        let q = FasterCheckpointSqlCatalog::insert_checkpoint_token_query(
            SqlDialect::Postgres,
            DEFAULT_FASTER_CHECKPOINTS_TABLE,
            &rec,
        )
        .expect("valid CPR insert");
        assert!(q.sql.contains("$1") && q.sql.contains("$9"), "{}", q.sql);
        assert_eq!(q.params.len(), 9);

        let commit_q = FasterCheckpointSqlCatalog::transition_cpr_phase_query(
            SqlDialect::Mssql,
            DEFAULT_FASTER_CHECKPOINTS_TABLE,
            "cpr-01967f00-0001",
            "COMMITTED",
            1_760_000_005,
        )
        .expect("MSSQL CPR commit transition");
        assert!(
            commit_q.sql.contains("@P1") && commit_q.sql.contains("@P3"),
            "{}",
            commit_q.sql
        );

        let mut bad_monotonic = rec.clone();
        bad_monotonic.readonly_address = 200_000;
        assert!(FasterCheckpointSqlCatalog::insert_checkpoint_token_query(
            SqlDialect::Sqlite,
            DEFAULT_FASTER_CHECKPOINTS_TABLE,
            &bad_monotonic
        )
        .is_err());

        assert!(FasterCheckpointSqlCatalog::transition_cpr_phase_query(
            SqlDialect::Oracle,
            DEFAULT_FASTER_CHECKPOINTS_TABLE,
            "cpr-01967f00-0001",
            "INVALID_PHASE",
            100
        )
        .is_err());
    }

    #[test]
    fn builds_latest_committed_cpr_recovery_query_with_mssql_oracle_fetch_next_and_limit() {
        let pg = FasterCheckpointSqlCatalog::select_latest_committed_checkpoints_query(
            SqlDialect::Postgres,
            DEFAULT_FASTER_CHECKPOINTS_TABLE,
            "orders-kv",
            5,
        )
        .expect("pg cpr recovery");
        assert!(
            pg.sql.contains("ORDER BY epoch_id DESC LIMIT 5"),
            "{}",
            pg.sql
        );

        let ora = FasterCheckpointSqlCatalog::select_latest_committed_checkpoints_query(
            SqlDialect::Oracle,
            DEFAULT_FASTER_CHECKPOINTS_TABLE,
            "orders-kv",
            3,
        )
        .expect("oracle cpr recovery");
        assert!(
            ora.sql.contains("OFFSET 0 ROWS FETCH NEXT 3 ROWS ONLY"),
            "{}",
            ora.sql
        );
        assert!(ora.sql.contains(":1"), "{}", ora.sql);

        assert!(
            FasterCheckpointSqlCatalog::select_latest_committed_checkpoints_query(
                SqlDialect::MySql,
                DEFAULT_FASTER_CHECKPOINTS_TABLE,
                "orders-kv",
                0
            )
            .is_err()
        );
    }
}
