//! 6-engine Zero-Bloat Time-Range Partition Lifecycle & Instant Retention Drop SQL Catalog
//! (`linda_starter_data::partition_retention_sql`).
//!
//! Replaces WAL-heavy `DELETE FROM ... WHERE created_at < ?` purges on billion-row tables
//! with instant metadata-only partition detachment/dropping across SQLite, PostgreSQL,
//! MySQL, MariaDB, Microsoft SQL Server, and Oracle Database, backed by a durable
//! `linda_partition_lifecycle` catalog table.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table tracking active, detached, and dropped time-range partitions.
pub const DEFAULT_PARTITION_LEDGER_TABLE: &str = "linda_partition_lifecycle";

/// Inclusive-start / exclusive-end Unix-epoch bounds for a time-range partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionBoundsSpec {
    pub parent_table: String,
    pub partition_name: String,
    pub range_start_epoch_ms: i64,
    pub range_end_epoch_ms: i64,
    pub state: String,
}

/// 6-engine SQL catalog for zero-bloat time-range partition attachment and retention drops.
pub struct RangePartitionRetentionSqlCatalog;

impl RangePartitionRetentionSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for the partition lifecycle metadata ledger.
    pub fn create_partition_ledger_ddl(
        dialect: SqlDialect,
        ledger_table: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(ledger_table)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_name\" TEXT PRIMARY KEY NOT NULL, \
                 \"parent_table\" TEXT NOT NULL, \
                 \"range_start_epoch_ms\" INTEGER NOT NULL, \
                 \"range_end_epoch_ms\" INTEGER NOT NULL, \
                 \"state\" TEXT NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_name\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"parent_table\" VARCHAR(128) NOT NULL, \
                 \"range_start_epoch_ms\" BIGINT NOT NULL, \
                 \"range_end_epoch_ms\" BIGINT NOT NULL, \
                 \"state\" VARCHAR(32) NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `partition_name` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `parent_table` VARCHAR(128) NOT NULL, \
                 `range_start_epoch_ms` BIGINT NOT NULL, \
                 `range_end_epoch_ms` BIGINT NOT NULL, \
                 `state` VARCHAR(32) NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{ledger_table}', N'U') IS NULL \
                 CREATE TABLE {q_table} (\
                 [partition_name] NVARCHAR(128) PRIMARY KEY NOT NULL, \
                 [parent_table] NVARCHAR(128) NOT NULL, \
                 [range_start_epoch_ms] BIGINT NOT NULL, \
                 [range_end_epoch_ms] BIGINT NOT NULL, \
                 [state] NVARCHAR(32) NOT NULL)"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN EXECUTE IMMEDIATE 'CREATE TABLE {q_table} (\
                 \"partition_name\" VARCHAR2(128) PRIMARY KEY NOT NULL, \
                 \"parent_table\" VARCHAR2(128) NOT NULL, \
                 \"range_start_epoch_ms\" NUMBER(19) NOT NULL, \
                 \"range_end_epoch_ms\" NUMBER(19) NOT NULL, \
                 \"state\" VARCHAR2(32) NOT NULL)'; \
                 EXCEPTION WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; END;"
            ),
        };
        Ok(ddl)
    }

    /// Generates dialect-native DDL to attach/create a new time-range partition `[start_ms, end_ms)`.
    pub fn attach_time_partition_ddl(
        dialect: SqlDialect,
        spec: &PartitionBoundsSpec,
    ) -> Result<String, DialectError> {
        if spec.range_end_epoch_ms <= spec.range_start_epoch_ms {
            return Err(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: spec.partition_name.clone(),
                reason: "range_end_epoch_ms must be strictly greater than range_start_epoch_ms",
            });
        }
        let q_parent = dialect.quote_identifier(&spec.parent_table)?;
        let q_part = dialect.quote_identifier(&spec.partition_name)?;
        let start = spec.range_start_epoch_ms;
        let end = spec.range_end_epoch_ms;
        let ddl = match dialect {
            SqlDialect::Postgres => {
                format!(
                    "CREATE TABLE IF NOT EXISTS {q_part} PARTITION OF {q_parent} FOR VALUES FROM ({start}) TO ({end})"
                )
            }
            SqlDialect::MySql | SqlDialect::MariaDb => {
                format!(
                    "ALTER TABLE {q_parent} ADD PARTITION (PARTITION {q_part} VALUES LESS THAN ({end}))"
                )
            }
            SqlDialect::Mssql => {
                let q_pf = dialect.quote_identifier(&format!("pf_{}", spec.parent_table))?;
                format!("ALTER PARTITION FUNCTION {q_pf}() SPLIT RANGE ({end})")
            }
            SqlDialect::Oracle => {
                format!("ALTER TABLE {q_parent} ADD PARTITION {q_part} VALUES LESS THAN ({end})")
            }
            SqlDialect::Sqlite => {
                format!(
                    "CREATE TABLE IF NOT EXISTS {q_part} AS SELECT * FROM {q_parent} WHERE 1 = 0"
                )
            }
        };
        Ok(ddl)
    }

    /// Generates dialect-native zero-bloat retention DDL (`DETACH CONCURRENTLY` / `DROP PARTITION` / `SWITCH`).
    pub fn drop_expired_partition_ddl(
        dialect: SqlDialect,
        parent_table: &str,
        partition_name: &str,
    ) -> Result<String, DialectError> {
        let q_parent = dialect.quote_identifier(parent_table)?;
        let q_part = dialect.quote_identifier(partition_name)?;
        let ddl = match dialect {
            SqlDialect::Postgres => {
                format!(
                    "ALTER TABLE {q_parent} DETACH PARTITION {q_part} CONCURRENTLY; DROP TABLE IF EXISTS {q_part}"
                )
            }
            SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("ALTER TABLE {q_parent} DROP PARTITION {q_part}")
            }
            SqlDialect::Mssql => {
                format!(
                    "ALTER TABLE {q_parent} SWITCH PARTITION 1 TO {q_part}; DROP TABLE {q_part}"
                )
            }
            SqlDialect::Oracle => {
                format!("ALTER TABLE {q_parent} DROP PARTITION {q_part} UPDATE GLOBAL INDEXES")
            }
            SqlDialect::Sqlite => format!("DROP TABLE IF EXISTS {q_part}"),
        };
        Ok(ddl)
    }

    /// Builds a 6-engine `UPSERT` registering or transitioning a partition in `linda_partition_lifecycle`.
    pub fn register_partition_metadata_query(
        dialect: SqlDialect,
        ledger_table: &str,
        spec: &PartitionBoundsSpec,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, ledger_table, "partition_name")
            .value("partition_name", spec.partition_name.clone())
            .value("parent_table", spec.parent_table.clone())
            .value(
                "range_start_epoch_ms",
                SqlValue::Int64(spec.range_start_epoch_ms),
            )
            .value(
                "range_end_epoch_ms",
                SqlValue::Int64(spec.range_end_epoch_ms),
            )
            .value("state", spec.state.clone())
            .build()
    }

    /// Builds a parameterized query selecting active partitions whose `range_end_epoch_ms <= cutoff_epoch_ms`.
    pub fn select_expired_partitions_query(
        dialect: SqlDialect,
        ledger_table: &str,
        cutoff_epoch_ms: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let q_table = dialect.quote_identifier(ledger_table)?;
        let q_part = dialect.quote_identifier("partition_name")?;
        let q_parent = dialect.quote_identifier("parent_table")?;
        let q_start = dialect.quote_identifier("range_start_epoch_ms")?;
        let q_end = dialect.quote_identifier("range_end_epoch_ms")?;
        let q_state = dialect.quote_identifier("state")?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let sql = format!(
            "SELECT {q_part}, {q_parent}, {q_start}, {q_end}, {q_state} \
             FROM {q_table} WHERE {q_state} = {p1} AND {q_end} <= {p2} ORDER BY {q_end} ASC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text("ACTIVE".to_owned()),
                SqlValue::Int64(cutoff_epoch_ms),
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
    fn generates_partition_ledger_ddl_across_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let ddl = RangePartitionRetentionSqlCatalog::create_partition_ledger_ddl(
                dialect,
                DEFAULT_PARTITION_LEDGER_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("partition_name"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("range_end_epoch_ms"), "{dialect:?}: {ddl}");
        }
        assert!(
            RangePartitionRetentionSqlCatalog::create_partition_ledger_ddl(
                SqlDialect::Postgres,
                "bad;name"
            )
            .is_err()
        );
    }

    #[test]
    fn renders_engine_native_time_partition_attach_and_zero_bloat_drop_ddl() {
        let spec = PartitionBoundsSpec {
            parent_table: "audit_events".to_owned(),
            partition_name: "audit_events_p202610".to_owned(),
            range_start_epoch_ms: 1_790_812_800_000,
            range_end_epoch_ms: 1_793_491_200_000,
            state: "ACTIVE".to_owned(),
        };
        let pg_attach = RangePartitionRetentionSqlCatalog::attach_time_partition_ddl(
            SqlDialect::Postgres,
            &spec,
        )
        .unwrap();
        assert!(pg_attach.contains("PARTITION OF \"audit_events\" FOR VALUES FROM"));

        let pg_drop = RangePartitionRetentionSqlCatalog::drop_expired_partition_ddl(
            SqlDialect::Postgres,
            "audit_events",
            "audit_events_p202610",
        )
        .unwrap();
        assert!(pg_drop.contains("DETACH PARTITION \"audit_events_p202610\" CONCURRENTLY"));

        let ora_drop = RangePartitionRetentionSqlCatalog::drop_expired_partition_ddl(
            SqlDialect::Oracle,
            "audit_events",
            "audit_events_p202610",
        )
        .unwrap();
        assert!(ora_drop.contains("UPDATE GLOBAL INDEXES"));
    }

    #[test]
    fn builds_partition_metadata_upsert_and_expired_cutoff_scan_across_six_dialects() {
        let spec = PartitionBoundsSpec {
            parent_table: "orders_history".to_owned(),
            partition_name: "orders_history_p202609".to_owned(),
            range_start_epoch_ms: 1_788_220_800_000,
            range_end_epoch_ms: 1_790_812_800_000,
            state: "ACTIVE".to_owned(),
        };
        for dialect in ALL_DIALECTS {
            let upsert = RangePartitionRetentionSqlCatalog::register_partition_metadata_query(
                dialect,
                DEFAULT_PARTITION_LEDGER_TABLE,
                &spec,
            )
            .expect("valid upsert");
            assert_eq!(upsert.params.len(), 5);

            let expired = RangePartitionRetentionSqlCatalog::select_expired_partitions_query(
                dialect,
                DEFAULT_PARTITION_LEDGER_TABLE,
                1_791_000_000_000,
            )
            .expect("valid cutoff scan");
            assert!(expired.sql.contains("range_end_epoch_ms"));
            assert_eq!(expired.params.len(), 2);
            assert_eq!(expired.params[0], SqlValue::Text("ACTIVE".to_owned()));
        }
    }
}
