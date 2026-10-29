//! 6-Engine Chandy-Lamport Consistent Distributed Global Snapshot & Stream Barrier SQL Catalog.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing Chandy-Lamport consistent global snapshot cuts & digests.
pub const DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE: &str = "linda_distributed_snapshots";

/// Persistent Chandy-Lamport consistent global snapshot cut record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalSnapshotCutRecord {
    pub cut_id: String,
    pub stream_topology: String,
    pub epoch: i64,
    pub operator_id: String,
    pub in_flight_count: i64,
    pub cut_digest_sha256_hex: String,
    pub state_blob_uri: String,
    pub completed_at_secs: i64,
}

/// Multi-engine SQL catalog for Chandy-Lamport distributed consistent snapshot cuts.
pub struct DistributedSnapshotSqlCatalog;

impl DistributedSnapshotSqlCatalog {
    pub fn create_distributed_snapshots_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_topology_epoch"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    cut_id TEXT PRIMARY KEY NOT NULL,\n\
                    stream_topology TEXT NOT NULL,\n\
                    epoch INTEGER NOT NULL,\n\
                    operator_id TEXT NOT NULL,\n\
                    in_flight_count INTEGER NOT NULL,\n\
                    cut_digest_sha256_hex TEXT NOT NULL,\n\
                    state_blob_uri TEXT NOT NULL,\n\
                    completed_at_secs INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (stream_topology, epoch DESC);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    cut_id VARCHAR(160) PRIMARY KEY,\n\
                    stream_topology VARCHAR(128) NOT NULL,\n\
                    epoch BIGINT NOT NULL,\n\
                    operator_id VARCHAR(96) NOT NULL,\n\
                    in_flight_count BIGINT NOT NULL,\n\
                    cut_digest_sha256_hex CHAR(64) NOT NULL,\n\
                    state_blob_uri VARCHAR(512) NOT NULL,\n\
                    completed_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (stream_topology, epoch DESC);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    cut_id VARCHAR(160) PRIMARY KEY,\n\
                    stream_topology VARCHAR(128) NOT NULL,\n\
                    epoch BIGINT NOT NULL,\n\
                    operator_id VARCHAR(96) NOT NULL,\n\
                    in_flight_count BIGINT NOT NULL,\n\
                    cut_digest_sha256_hex CHAR(64) NOT NULL,\n\
                    state_blob_uri VARCHAR(512) NOT NULL,\n\
                    completed_at_secs BIGINT NOT NULL,\n\
                    INDEX {idx_name} (stream_topology, epoch DESC)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                     CREATE TABLE {quoted_table} (\n\
                         cut_id NVARCHAR(160) NOT NULL PRIMARY KEY,\n\
                         stream_topology NVARCHAR(128) NOT NULL,\n\
                         epoch BIGINT NOT NULL,\n\
                         operator_id NVARCHAR(96) NOT NULL,\n\
                         in_flight_count BIGINT NOT NULL,\n\
                         cut_digest_sha256_hex CHAR(64) NOT NULL,\n\
                         state_blob_uri NVARCHAR(512) NOT NULL,\n\
                         completed_at_secs BIGINT NOT NULL\n\
                     );\n\
                     CREATE INDEX {idx_name} ON {quoted_table} (stream_topology, epoch DESC);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {quoted_table} (\n\
                    cut_id VARCHAR2(160) PRIMARY KEY,\n\
                    stream_topology VARCHAR2(128) NOT NULL,\n\
                    epoch NUMBER(19) NOT NULL,\n\
                    operator_id VARCHAR2(96) NOT NULL,\n\
                    in_flight_count NUMBER(19) NOT NULL,\n\
                    cut_digest_sha256_hex CHAR(64) NOT NULL,\n\
                    state_blob_uri VARCHAR2(512) NOT NULL,\n\
                    completed_at_secs NUMBER(19) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    pub fn upsert_snapshot_cut_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &GlobalSnapshotCutRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "cut_id", &record.cut_id)?;
        validate_non_empty(dialect, "stream_topology", &record.stream_topology)?;
        validate_non_empty(dialect, "operator_id", &record.operator_id)?;
        validate_non_empty(dialect, "state_blob_uri", &record.state_blob_uri)?;
        if record.epoch <= 0 || record.in_flight_count < 0 {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "epoch".to_owned(),
                reason: "epoch must be >= 1 and in_flight_count >= 0",
            }));
        }
        if record.cut_digest_sha256_hex.len() != 64
            || !record
                .cut_digest_sha256_hex
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "cut_digest_sha256_hex".to_owned(),
                reason: "cut_digest_sha256_hex must be exactly 64 hex characters",
            }));
        }

        QueryBuilder::upsert(dialect, table_name, "cut_id")
            .value("cut_id", record.cut_id.clone())
            .value("stream_topology", record.stream_topology.clone())
            .value("epoch", record.epoch)
            .value("operator_id", record.operator_id.clone())
            .value("in_flight_count", record.in_flight_count)
            .value(
                "cut_digest_sha256_hex",
                record.cut_digest_sha256_hex.clone(),
            )
            .value("state_blob_uri", record.state_blob_uri.clone())
            .value("completed_at_secs", record.completed_at_secs)
            .build()
    }

    pub fn select_latest_completed_cuts_query(
        dialect: SqlDialect,
        table_name: &str,
        stream_topology: &str,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_non_empty(dialect, "stream_topology", stream_topology)?;
        if !(1..=1_000).contains(&limit) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "limit".to_owned(),
                reason: "limit must be in 1..=1000",
            }));
        }
        let quoted_table = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        let tail = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => {
                format!("OFFSET 0 ROWS FETCH NEXT {limit} ROWS ONLY")
            }
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("LIMIT {limit}")
            }
        };
        let sql = format!(
            "SELECT cut_id, stream_topology, epoch, operator_id, in_flight_count, \
             cut_digest_sha256_hex, state_blob_uri, completed_at_secs \
             FROM {quoted_table} WHERE stream_topology = {p1} \
             ORDER BY epoch DESC, operator_id ASC {tail}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(stream_topology.trim().to_owned())],
        })
    }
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
            reason: "value must be non-empty",
        }));
    }
    Ok(())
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
    fn creates_distributed_snapshots_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = DistributedSnapshotSqlCatalog::create_distributed_snapshots_ddl(
                dialect,
                DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
            )
            .expect("valid distributed snapshots ddl");
            assert!(
                ddl.contains("linda_distributed_snapshots"),
                "{dialect:?}: {ddl}"
            );
            assert!(ddl.contains("cut_digest_sha256_hex"), "{dialect:?}: {ddl}");
        }
        assert!(
            DistributedSnapshotSqlCatalog::create_distributed_snapshots_ddl(
                SqlDialect::Postgres,
                "bad;DROP TABLE x"
            )
            .is_err()
        );
    }

    #[test]
    fn builds_parameterized_snapshot_cut_upsert_and_validates_sha256_digest() {
        let rec = GlobalSnapshotCutRecord {
            cut_id: "payments:epoch-42:op-0".to_owned(),
            stream_topology: "payments-pipeline".to_owned(),
            epoch: 42,
            operator_id: "op-0".to_owned(),
            in_flight_count: 3,
            cut_digest_sha256_hex: "a".repeat(64),
            state_blob_uri: "s3://checkpoints/payments/42/op-0.snap".to_owned(),
            completed_at_secs: 1_760_000_000,
        };
        for dialect in ALL_DIALECTS {
            let q = DistributedSnapshotSqlCatalog::upsert_snapshot_cut_query(
                dialect,
                DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
                &rec,
            )
            .expect("upsert snapshot cut");
            assert_eq!(q.params.len(), 8);
        }
        let mut bad = rec;
        bad.cut_digest_sha256_hex = "short".to_owned();
        assert!(DistributedSnapshotSqlCatalog::upsert_snapshot_cut_query(
            SqlDialect::Sqlite,
            DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
            &bad,
        )
        .is_err());
    }

    #[test]
    fn selects_latest_completed_cuts_ordered_by_epoch_desc_across_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = DistributedSnapshotSqlCatalog::select_latest_completed_cuts_query(
                dialect,
                DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
                "payments-pipeline",
                16,
            )
            .expect("select latest completed cuts");
            assert!(q.sql.contains("ORDER BY"), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 1);
        }
        assert!(
            DistributedSnapshotSqlCatalog::select_latest_completed_cuts_query(
                SqlDialect::Oracle,
                DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
                "",
                16,
            )
            .is_err()
        );
    }
}
