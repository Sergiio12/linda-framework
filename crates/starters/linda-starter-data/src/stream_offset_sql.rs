//! 6-engine Event-Stream Partition Consumer Offset, Epoch Fencing & Lag Telemetry SQL Catalog
//! (`linda_starter_data::stream_offset_sql`).
//!
//! Provides durable Kafka / Pulsar / NATS JetStream / CDC consumer-group partition offset
//! checkpoints with monotonic epoch fencing and consumer lag analytics across SQLite,
//! PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and Oracle Database.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing durable consumer-group partition offset checkpoints.
pub const DEFAULT_STREAM_OFFSETS_TABLE: &str = "linda_stream_consumer_offsets";

/// Validated consumer-group partition offset checkpoint with rebalance `leader_epoch` fencing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamPartitionCheckpoint {
    pub consumer_group: String,
    pub stream_topic: String,
    pub partition_id: i32,
    pub committed_offset: i64,
    pub leader_epoch: i64,
    pub owner_instance: String,
}

impl StreamPartitionCheckpoint {
    #[must_use]
    pub fn partition_key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.consumer_group.trim(),
            self.stream_topic.trim(),
            self.partition_id
        )
    }
}

/// 6-engine SQL catalog for consumer-group partition offsets, monotonic CAS fencing & lag queries.
pub struct StreamConsumerOffsetSqlCatalog;

impl StreamConsumerOffsetSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for partition offset checkpoints across all 6 engines.
    pub fn create_offsets_table_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"consumer_group\" TEXT NOT NULL, \
                 \"stream_topic\" TEXT NOT NULL, \
                 \"partition_id\" INTEGER NOT NULL, \
                 \"committed_offset\" INTEGER NOT NULL, \
                 \"leader_epoch\" INTEGER NOT NULL, \
                 \"owner_instance\" TEXT NOT NULL, \
                 \"updated_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_key\" VARCHAR(256) PRIMARY KEY NOT NULL, \
                 \"consumer_group\" VARCHAR(128) NOT NULL, \
                 \"stream_topic\" VARCHAR(128) NOT NULL, \
                 \"partition_id\" INTEGER NOT NULL, \
                 \"committed_offset\" BIGINT NOT NULL, \
                 \"leader_epoch\" BIGINT NOT NULL, \
                 \"owner_instance\" VARCHAR(128) NOT NULL, \
                 \"updated_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `partition_key` VARCHAR(255) PRIMARY KEY NOT NULL, \
                 `consumer_group` VARCHAR(128) NOT NULL, \
                 `stream_topic` VARCHAR(128) NOT NULL, \
                 `partition_id` INT NOT NULL, \
                 `committed_offset` BIGINT NOT NULL, \
                 `leader_epoch` BIGINT NOT NULL, \
                 `owner_instance` VARCHAR(128) NOT NULL, \
                 `updated_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [partition_key] NVARCHAR(256) NOT NULL PRIMARY KEY, \
                 [consumer_group] NVARCHAR(128) NOT NULL, \
                 [stream_topic] NVARCHAR(128) NOT NULL, \
                 [partition_id] INT NOT NULL, \
                 [committed_offset] BIGINT NOT NULL, \
                 [leader_epoch] BIGINT NOT NULL, \
                 [owner_instance] NVARCHAR(128) NOT NULL, \
                 [updated_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"partition_key\" VARCHAR2(256 CHAR) PRIMARY KEY NOT NULL, \
                 \"consumer_group\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"stream_topic\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"partition_id\" NUMBER(10) NOT NULL, \
                 \"committed_offset\" NUMBER(19) NOT NULL, \
                 \"leader_epoch\" NUMBER(19) NOT NULL, \
                 \"owner_instance\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"updated_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Dialect-native `UPSERT` (`ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE INTO`) seeding or updating a partition checkpoint.
    pub fn upsert_partition_checkpoint_sql(
        dialect: SqlDialect,
        table_name: &str,
        checkpoint: &StreamPartitionCheckpoint,
        updated_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "partition_key")
            .value("partition_key", checkpoint.partition_key())
            .value("consumer_group", checkpoint.consumer_group.clone())
            .value("stream_topic", checkpoint.stream_topic.clone())
            .value(
                "partition_id",
                SqlValue::Int64(i64::from(checkpoint.partition_id)),
            )
            .value(
                "committed_offset",
                SqlValue::Int64(checkpoint.committed_offset),
            )
            .value("leader_epoch", SqlValue::Int64(checkpoint.leader_epoch))
            .value("owner_instance", checkpoint.owner_instance.clone())
            .value("updated_at_millis", SqlValue::Int64(updated_at_millis))
            .build()
    }

    /// Monotonic epoch-fenced Compare-And-Swap (`CAS`) `UPDATE` preventing zombie consumers
    /// from rolling back committed partition offsets after a consumer-group rebalance.
    pub fn monotonic_fenced_advance_sql(
        dialect: SqlDialect,
        table_name: &str,
        checkpoint: &StreamPartitionCheckpoint,
        updated_at_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_pkey = dialect.quote_identifier("partition_key")?;
        let q_offset = dialect.quote_identifier("committed_offset")?;
        let q_epoch = dialect.quote_identifier("leader_epoch")?;
        let q_owner = dialect.quote_identifier("owner_instance")?;
        let q_updated = dialect.quote_identifier("updated_at_millis")?;

        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let p5 = dialect.placeholder(5);
        let p6 = dialect.placeholder(6);
        let p7 = dialect.placeholder(7);
        let p8 = dialect.placeholder(8);

        let sql = format!(
            "UPDATE {q_table} SET {q_offset} = {p1}, {q_epoch} = {p2}, {q_owner} = {p3}, {q_updated} = {p4} \
             WHERE {q_pkey} = {p5} AND ({q_epoch} < {p6} OR ({q_epoch} = {p7} AND {q_offset} < {p8}))"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Int64(checkpoint.committed_offset),
                SqlValue::Int64(checkpoint.leader_epoch),
                SqlValue::Text(checkpoint.owner_instance.clone()),
                SqlValue::Int64(updated_at_millis),
                SqlValue::Text(checkpoint.partition_key()),
                SqlValue::Int64(checkpoint.leader_epoch),
                SqlValue::Int64(checkpoint.leader_epoch),
                SqlValue::Int64(checkpoint.committed_offset),
            ],
        })
    }

    /// Joins durable consumer-group partition offsets with broker partition high-watermarks
    /// to compute per-partition lag (`high_watermark_offset - committed_offset AS partition_lag`)
    /// for CNCF KEDA autoscaling & SLO alerting.
    pub fn select_consumer_group_lag_sql(
        dialect: SqlDialect,
        offsets_table: &str,
        high_watermark_table: &str,
        consumer_group: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_off = dialect.quote_identifier(offsets_table)?;
        let q_wm = dialect.quote_identifier(high_watermark_table)?;
        let q_topic = dialect.quote_identifier("stream_topic")?;
        let q_part = dialect.quote_identifier("partition_id")?;
        let q_committed = dialect.quote_identifier("committed_offset")?;
        let q_hwm = dialect.quote_identifier("high_watermark_offset")?;
        let q_group = dialect.quote_identifier("consumer_group")?;
        let q_lag = dialect.quote_identifier("partition_lag")?;
        let p1 = dialect.placeholder(1);

        let sql = format!(
            "SELECT o.{q_topic}, o.{q_part}, o.{q_committed}, w.{q_hwm}, \
             (w.{q_hwm} - o.{q_committed}) AS {q_lag} \
             FROM {q_off} o JOIN {q_wm} w \
             ON o.{q_topic} = w.{q_topic} AND o.{q_part} = w.{q_part} \
             WHERE o.{q_group} = {p1} ORDER BY {q_lag} DESC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(consumer_group.trim().to_owned())],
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
    fn creates_stream_offsets_ddl_across_all_six_engines_and_rejects_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = StreamConsumerOffsetSqlCatalog::create_offsets_table_ddl(
                dialect,
                DEFAULT_STREAM_OFFSETS_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("consumer_group"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("committed_offset"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("leader_epoch"), "{dialect:?}: {ddl}");
        }
        assert!(StreamConsumerOffsetSqlCatalog::create_offsets_table_ddl(
            SqlDialect::Postgres,
            "bad; DROP TABLE offsets"
        )
        .is_err());
    }

    #[test]
    fn builds_upsert_and_monotonic_fenced_cas_advance_queries_across_all_dialects() {
        let cp = StreamPartitionCheckpoint {
            consumer_group: "billing-projector-v2".to_owned(),
            stream_topic: "orders.events".to_owned(),
            partition_id: 7,
            committed_offset: 120_500,
            leader_epoch: 14,
            owner_instance: "pod-mad-03".to_owned(),
        };
        for dialect in ALL_DIALECTS {
            let up = StreamConsumerOffsetSqlCatalog::upsert_partition_checkpoint_sql(
                dialect,
                DEFAULT_STREAM_OFFSETS_TABLE,
                &cp,
                1_700_000_000_000,
            )
            .expect("upsert");
            assert!(!up.sql.is_empty());

            let cas = StreamConsumerOffsetSqlCatalog::monotonic_fenced_advance_sql(
                dialect,
                DEFAULT_STREAM_OFFSETS_TABLE,
                &cp,
                1_700_000_000_100,
            )
            .expect("fenced cas");
            assert!(cas.sql.contains("UPDATE"));
            assert!(cas.sql.contains("committed_offset"));
            assert!(cas.sql.contains("leader_epoch"));
            assert_eq!(cas.params.len(), 8);
        }
    }

    #[test]
    fn builds_consumer_group_lag_join_query_for_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = StreamConsumerOffsetSqlCatalog::select_consumer_group_lag_sql(
                dialect,
                DEFAULT_STREAM_OFFSETS_TABLE,
                "linda_stream_partition_watermarks",
                "analytics-sink",
            )
            .expect("lag query");
            assert!(q.sql.contains("JOIN"));
            assert!(q.sql.contains("partition_lag"));
            assert_eq!(q.params, vec![SqlValue::Text("analytics-sink".to_owned())]);
        }
    }
}
