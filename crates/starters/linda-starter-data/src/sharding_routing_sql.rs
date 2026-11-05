//! Multi-engine horizontal sharding topology, native declarative hash-partitioning DDL,
//! and causal Read-Your-Writes Primary/Replica routing across all 6 SQL engines
//! (`linda_starter_data::sharding_routing_sql`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default shard topology directory table name.
pub const DEFAULT_SHARD_MAP_TABLE: &str = "linda_shard_map";
/// Maximum declarative hash partitions per table (`1..=256`).
pub const MAX_HASH_PARTITIONS: u16 = 256;

/// Selected execution target for a database operation in a Primary + Read-Replica cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplicaTarget {
    /// Route to the writable primary node (mutations, transactions, or causal lag fallback).
    Primary,
    /// Route to a healthy read-only replica slot (`0..replica_count`).
    ReadReplica(usize),
}

/// Causal Read-Your-Writes & bounded-staleness replica routing policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadWriteReplicaPolicy {
    pub replica_count: usize,
    pub max_staleness_ms: u64,
}

impl ReadWriteReplicaPolicy {
    #[must_use]
    pub const fn new(replica_count: usize, max_staleness_ms: u64) -> Self {
        Self {
            replica_count,
            max_staleness_ms,
        }
    }

    /// Selects [`ReplicaTarget::Primary`] or [`ReplicaTarget::ReadReplica`] while preserving
    /// causal Read-Your-Writes consistency (`client_min_hlc_wall_ms <= replica_applied_hlc_wall_ms`)
    /// and bounded replication lag (`replica_lag_ms <= max_staleness_ms`).
    #[must_use]
    pub fn select_target(
        &self,
        is_mutation_or_tx: bool,
        routing_seed: u64,
        replica_lag_ms: u64,
        client_min_hlc_wall_ms: Option<u64>,
        replica_applied_hlc_wall_ms: u64,
    ) -> ReplicaTarget {
        if is_mutation_or_tx || self.replica_count == 0 || replica_lag_ms > self.max_staleness_ms {
            return ReplicaTarget::Primary;
        }
        if let Some(min_hlc) = client_min_hlc_wall_ms {
            if replica_applied_hlc_wall_ms < min_hlc {
                return ReplicaTarget::Primary;
            }
        }
        ReplicaTarget::ReadReplica((routing_seed as usize) % self.replica_count)
    }
}

/// 6-engine horizontal shard map & declarative hash-partitioning SQL catalog.
#[derive(Debug, Clone)]
pub struct ShardRoutingSqlCatalog {
    dialect: SqlDialect,
    table_name: String,
}

impl ShardRoutingSqlCatalog {
    #[must_use]
    pub fn new(dialect: SqlDialect) -> Self {
        Self {
            dialect,
            table_name: DEFAULT_SHARD_MAP_TABLE.to_owned(),
        }
    }

    pub fn with_table(
        dialect: SqlDialect,
        table_name: impl Into<String>,
    ) -> Result<Self, DialectError> {
        let name = table_name.into();
        let _ = dialect.quote_identifier(&name)?;
        Ok(Self {
            dialect,
            table_name: name,
        })
    }

    /// Generates `linda_shard_map` DDL storing token ranges, availability zones, and primary/replica aliases.
    pub fn create_shard_map_ddl(&self) -> Result<String, DialectError> {
        let q = self.dialect.quote_identifier(&self.table_name)?;
        let ddl = match self.dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 \"shard_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"hash_start\" INTEGER NOT NULL, \
                 \"hash_end\" INTEGER NOT NULL, \
                 \"zone_id\" TEXT NOT NULL, \
                 \"primary_alias\" TEXT NOT NULL, \
                 \"replica_alias\" TEXT NOT NULL, \
                 \"status\" TEXT NOT NULL, \
                 \"updated_at_ms\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 \"shard_id\" VARCHAR(64) PRIMARY KEY NOT NULL, \
                 \"hash_start\" BIGINT NOT NULL, \
                 \"hash_end\" BIGINT NOT NULL, \
                 \"zone_id\" VARCHAR(64) NOT NULL, \
                 \"primary_alias\" VARCHAR(128) NOT NULL, \
                 \"replica_alias\" VARCHAR(128) NOT NULL, \
                 \"status\" VARCHAR(32) NOT NULL, \
                 \"updated_at_ms\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 `shard_id` VARCHAR(64) PRIMARY KEY NOT NULL, \
                 `hash_start` BIGINT NOT NULL, \
                 `hash_end` BIGINT NOT NULL, \
                 `zone_id` VARCHAR(64) NOT NULL, \
                 `primary_alias` VARCHAR(128) NOT NULL, \
                 `replica_alias` VARCHAR(128) NOT NULL, \
                 `status` VARCHAR(32) NOT NULL, \
                 `updated_at_ms` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{raw}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q} (\
                 [shard_id] NVARCHAR(64) NOT NULL PRIMARY KEY, \
                 [hash_start] BIGINT NOT NULL, \
                 [hash_end] BIGINT NOT NULL, \
                 [zone_id] NVARCHAR(64) NOT NULL, \
                 [primary_alias] NVARCHAR(128) NOT NULL, \
                 [replica_alias] NVARCHAR(128) NOT NULL, \
                 [status] NVARCHAR(32) NOT NULL, \
                 [updated_at_ms] BIGINT NOT NULL);",
                raw = self.table_name
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 \"shard_id\" VARCHAR2(64 CHAR) PRIMARY KEY NOT NULL, \
                 \"hash_start\" NUMBER(19) NOT NULL, \
                 \"hash_end\" NUMBER(19) NOT NULL, \
                 \"zone_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"primary_alias\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"replica_alias\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"status\" VARCHAR2(32 CHAR) NOT NULL, \
                 \"updated_at_ms\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Generates native declarative hash-partitioned tenant table DDL across all 6 SQL engines.
    pub fn create_hash_partitioned_tenant_table_ddl(
        &self,
        entity_table: &str,
        partitions: u16,
    ) -> Result<String, DialectError> {
        if partitions == 0 || partitions > MAX_HASH_PARTITIONS {
            return Err(DialectError::InvalidIdentifier {
                dialect: self.dialect.as_str(),
                identifier: partitions.to_string(),
                reason: "partitions must be in 1..=256",
            });
        }
        let q = self.dialect.quote_identifier(entity_table)?;
        let ddl = match self.dialect {
            SqlDialect::Postgres => {
                let mut buf = format!(
                    "CREATE TABLE IF NOT EXISTS {q} (\
                     \"tenant_id\" VARCHAR(64) NOT NULL, \
                     \"entity_id\" VARCHAR(64) NOT NULL, \
                     \"payload_json\" JSONB NOT NULL, \
                     PRIMARY KEY (\"tenant_id\", \"entity_id\")\
                     ) PARTITION BY HASH (\"tenant_id\");"
                );
                for rem in 0..partitions {
                    let child = self
                        .dialect
                        .quote_identifier(&format!("{entity_table}_p{rem:03}"))?;
                    buf.push_str(&format!(
                        "\nCREATE TABLE IF NOT EXISTS {child} PARTITION OF {q} \
                         FOR VALUES WITH (MODULUS {partitions}, REMAINDER {rem});"
                    ));
                }
                buf
            }
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 `tenant_id` VARCHAR(64) NOT NULL, \
                 `entity_id` VARCHAR(64) NOT NULL, \
                 `payload_json` JSON NOT NULL, \
                 PRIMARY KEY (`tenant_id`, `entity_id`)\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 \
                 PARTITION BY KEY(`tenant_id`) PARTITIONS {partitions};"
            ),
            SqlDialect::Mssql => {
                let mut bounds = Vec::new();
                for idx in 1..partitions {
                    bounds.push(idx.to_string());
                }
                let boundary_csv = bounds.join(", ");
                let groups = vec!["[PRIMARY]"; usize::from(partitions)].join(", ");
                format!(
                    "CREATE PARTITION FUNCTION [pf_{entity_table}_slot](INT) AS RANGE LEFT FOR VALUES ({boundary_csv});\n\
                     CREATE PARTITION SCHEME [ps_{entity_table}_slot] AS PARTITION [pf_{entity_table}_slot] TO ({groups});\n\
                     CREATE TABLE [dbo].{q} (\
                     [shard_slot] INT NOT NULL, \
                     [tenant_id] NVARCHAR(64) NOT NULL, \
                     [entity_id] NVARCHAR(64) NOT NULL, \
                     [payload_json] NVARCHAR(MAX) NOT NULL, \
                     CONSTRAINT [PK_{entity_table}] PRIMARY KEY CLUSTERED ([shard_slot], [tenant_id], [entity_id])\
                     ) ON [ps_{entity_table}_slot]([shard_slot]);"
                )
            }
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"entity_id\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"payload_json\" CLOB NOT NULL, \
                 PRIMARY KEY (\"tenant_id\", \"entity_id\")\
                 ) PARTITION BY HASH (\"tenant_id\") PARTITIONS {partitions};"
            ),
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q} (\
                 \"shard_bucket\" INTEGER NOT NULL CHECK (\"shard_bucket\" >= 0 AND \"shard_bucket\" < {partitions}), \
                 \"tenant_id\" TEXT NOT NULL, \
                 \"entity_id\" TEXT NOT NULL, \
                 \"payload_json\" TEXT NOT NULL, \
                 PRIMARY KEY (\"shard_bucket\", \"tenant_id\", \"entity_id\")\
                 ) WITHOUT ROWID;"
            ),
        };
        Ok(ddl)
    }

    /// Upserts a shard range assignment into `linda_shard_map`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_shard_range_query(
        &self,
        shard_id: &str,
        hash_start: i64,
        hash_end: i64,
        zone_id: &str,
        primary_alias: &str,
        replica_alias: &str,
        status: &str,
        updated_at_ms: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(self.dialect, &self.table_name, "shard_id")
            .value("shard_id", shard_id)
            .value("hash_start", SqlValue::Int64(hash_start))
            .value("hash_end", SqlValue::Int64(hash_end))
            .value("zone_id", zone_id)
            .value("primary_alias", primary_alias)
            .value("replica_alias", replica_alias)
            .value("status", status)
            .value("updated_at_ms", SqlValue::Int64(updated_at_ms))
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_shard_map_and_native_hash_partitioned_ddl_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let cat = ShardRoutingSqlCatalog::new(dialect);
            let map_ddl = cat.create_shard_map_ddl().expect("shard map DDL");
            assert!(
                map_ddl.contains("linda_shard_map"),
                "{dialect:?}: {map_ddl}"
            );

            let part_ddl = cat
                .create_hash_partitioned_tenant_table_ddl("tenant_events", 4)
                .expect("hash partitioned DDL");
            match dialect {
                SqlDialect::Postgres => assert!(part_ddl.contains("PARTITION BY HASH")),
                SqlDialect::MySql | SqlDialect::MariaDb => {
                    assert!(part_ddl.contains("PARTITION BY KEY"))
                }
                SqlDialect::Mssql => assert!(part_ddl.contains("CREATE PARTITION FUNCTION")),
                SqlDialect::Oracle => assert!(part_ddl.contains("PARTITION BY HASH")),
                SqlDialect::Sqlite => assert!(part_ddl.contains("shard_bucket")),
            }

            let upsert = cat
                .upsert_shard_range_query(
                    "shard-00",
                    0,
                    4_095,
                    "eu-west-1a",
                    "pg-primary-00",
                    "pg-replica-00",
                    "ACTIVE",
                    1_760_000_000_000,
                )
                .expect("upsert shard range");
            assert_eq!(upsert.params.len(), 8);
            assert!(cat
                .create_hash_partitioned_tenant_table_ddl("tenant_events", 0)
                .is_err());
        }
    }

    #[test]
    fn causal_read_write_replica_policy_enforces_read_your_writes_and_staleness_budget() {
        let policy = ReadWriteReplicaPolicy::new(3, 250);

        // Mutations ALWAYS route to Primary
        assert_eq!(
            policy.select_target(true, 99, 5, None, 1_000),
            ReplicaTarget::Primary
        );
        // Fresh read within 250ms lag & satisfied causal HLC -> routes to ReadReplica(100 % 3 == 1)
        assert_eq!(
            policy.select_target(false, 100, 40, Some(1_000), 1_005),
            ReplicaTarget::ReadReplica(1)
        );
        // Replica has not yet replayed client's last write HLC (`1_005 < 1_020`) -> fallback to Primary!
        assert_eq!(
            policy.select_target(false, 100, 10, Some(1_020), 1_005),
            ReplicaTarget::Primary
        );
        // Replica lag (`400ms > 250ms` budget) -> fallback to Primary!
        assert_eq!(
            policy.select_target(false, 100, 400, None, 1_005),
            ReplicaTarget::Primary
        );
    }
}
