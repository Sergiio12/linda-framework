//! 6-Engine Lock-Free Chunk-Batch Cursor Checkpoint SQL Catalog (`linda_batch_step_executions`).
//!
//! Surpasses Java Spring Batch's deadlock-prone 6-table + 3-sequence metadata schema
//! (`BATCH_JOB_INSTANCE`, `BATCH_JOB_EXECUTION`, `BATCH_STEP_EXECUTION`, etc.) with a
//! single-table, optimistic-versioned, cursor-checkpointed catalog across SQLite,
//! PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and Oracle Database.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing chunk-oriented batch step cursor checkpoints.
pub const DEFAULT_BATCH_STEP_EXECUTIONS_TABLE: &str = "linda_batch_step_executions";

const SHA256_HEX_CHARS: usize = 64;
const MAX_RESUMABLE_STEP_LIMIT: usize = 1_000;

/// Persistent cursor checkpoint record for a partitioned chunk-batch step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchStepCheckpointRecord {
    pub execution_key: String,
    pub job_name: String,
    pub step_name: String,
    pub partition_key: String,
    pub read_offset: i64,
    pub write_count: i64,
    pub skip_count: i64,
    pub commit_count: i64,
    pub step_status: String,
    pub optimistic_version: i64,
    pub checkpoint_sha256: String,
    pub updated_at_secs: i64,
}

fn validate_required_field(
    dialect: SqlDialect,
    field: &'static str,
    value: &str,
) -> Result<(), QueryBuildError> {
    if value.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "batch checkpoint field must not be empty",
        }));
    }
    Ok(())
}

fn validate_step_status(dialect: SqlDialect, status: &str) -> Result<(), QueryBuildError> {
    if !matches!(status, "STARTED" | "COMPLETED" | "FAILED" | "QUARANTINED") {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: "step_status".to_owned(),
            reason: "step_status must be STARTED, COMPLETED, FAILED, or QUARANTINED",
        }));
    }
    Ok(())
}

fn validate_sha256_digest(dialect: SqlDialect, hex_digest: &str) -> Result<(), QueryBuildError> {
    let valid_hex =
        hex_digest.len() == SHA256_HEX_CHARS && hex_digest.chars().all(|c| c.is_ascii_hexdigit());
    if !valid_hex {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: "checkpoint_sha256".to_owned(),
            reason: "checkpoint_sha256 must be a 64-character hexadecimal SHA-256 digest",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for crash-resumable chunk-batch step checkpoints.
pub struct BatchCheckpointSqlCatalog;

impl BatchCheckpointSqlCatalog {
    pub fn create_batch_checkpoints_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let quoted_table = dialect.quote_identifier(table_name)?;
        let idx_name = dialect.quote_identifier(&format!("idx_{table_name}_job_resume"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    execution_key TEXT PRIMARY KEY NOT NULL,\n\
                    job_name TEXT NOT NULL,\n\
                    step_name TEXT NOT NULL,\n\
                    partition_key TEXT NOT NULL,\n\
                    read_offset INTEGER NOT NULL,\n\
                    write_count INTEGER NOT NULL,\n\
                    skip_count INTEGER NOT NULL,\n\
                    commit_count INTEGER NOT NULL,\n\
                    step_status TEXT NOT NULL,\n\
                    optimistic_version INTEGER NOT NULL,\n\
                    checkpoint_sha256 TEXT NOT NULL,\n\
                    updated_at_secs INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (job_name, step_status, partition_key ASC);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    execution_key VARCHAR(192) PRIMARY KEY,\n\
                    job_name VARCHAR(128) NOT NULL,\n\
                    step_name VARCHAR(128) NOT NULL,\n\
                    partition_key VARCHAR(64) NOT NULL,\n\
                    read_offset BIGINT NOT NULL,\n\
                    write_count BIGINT NOT NULL,\n\
                    skip_count BIGINT NOT NULL,\n\
                    commit_count BIGINT NOT NULL,\n\
                    step_status VARCHAR(24) NOT NULL,\n\
                    optimistic_version BIGINT NOT NULL,\n\
                    checkpoint_sha256 CHAR(64) NOT NULL,\n\
                    updated_at_secs BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_name} ON {quoted_table} (job_name, step_status, partition_key ASC);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} (\n\
                    execution_key VARCHAR(192) PRIMARY KEY,\n\
                    job_name VARCHAR(128) NOT NULL,\n\
                    step_name VARCHAR(128) NOT NULL,\n\
                    partition_key VARCHAR(64) NOT NULL,\n\
                    read_offset BIGINT NOT NULL,\n\
                    write_count BIGINT NOT NULL,\n\
                    skip_count BIGINT NOT NULL,\n\
                    commit_count BIGINT NOT NULL,\n\
                    step_status VARCHAR(24) NOT NULL,\n\
                    optimistic_version BIGINT NOT NULL,\n\
                    checkpoint_sha256 CHAR(64) NOT NULL,\n\
                    updated_at_secs BIGINT NOT NULL,\n\
                    INDEX {idx_name} (job_name, step_status, partition_key ASC)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                     CREATE TABLE {quoted_table} (\n\
                         execution_key NVARCHAR(192) NOT NULL PRIMARY KEY,\n\
                         job_name NVARCHAR(128) NOT NULL,\n\
                         step_name NVARCHAR(128) NOT NULL,\n\
                         partition_key NVARCHAR(64) NOT NULL,\n\
                         read_offset BIGINT NOT NULL,\n\
                         write_count BIGINT NOT NULL,\n\
                         skip_count BIGINT NOT NULL,\n\
                         commit_count BIGINT NOT NULL,\n\
                         step_status NVARCHAR(24) NOT NULL,\n\
                         optimistic_version BIGINT NOT NULL,\n\
                         checkpoint_sha256 NCHAR(64) NOT NULL,\n\
                         updated_at_secs BIGINT NOT NULL\n\
                     );\n\
                     CREATE INDEX {idx_name} ON {quoted_table} (job_name, step_status, partition_key ASC);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {quoted_table} (\n\
                    execution_key VARCHAR2(192) PRIMARY KEY,\n\
                    job_name VARCHAR2(128) NOT NULL,\n\
                    step_name VARCHAR2(128) NOT NULL,\n\
                    partition_key VARCHAR2(64) NOT NULL,\n\
                    read_offset NUMBER(19) NOT NULL,\n\
                    write_count NUMBER(19) NOT NULL,\n\
                    skip_count NUMBER(19) NOT NULL,\n\
                    commit_count NUMBER(19) NOT NULL,\n\
                    step_status VARCHAR2(24) NOT NULL,\n\
                    optimistic_version NUMBER(19) NOT NULL,\n\
                    checkpoint_sha256 CHAR(64) NOT NULL,\n\
                    updated_at_secs NUMBER(19) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    pub fn upsert_step_checkpoint_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &BatchStepCheckpointRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_required_field(dialect, "execution_key", &record.execution_key)?;
        validate_required_field(dialect, "job_name", &record.job_name)?;
        validate_required_field(dialect, "step_name", &record.step_name)?;
        validate_required_field(dialect, "partition_key", &record.partition_key)?;
        validate_step_status(dialect, &record.step_status)?;
        validate_sha256_digest(dialect, &record.checkpoint_sha256)?;
        if record.read_offset < 0
            || record.write_count < 0
            || record.skip_count < 0
            || record.commit_count < 0
            || record.optimistic_version < 1
        {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "batch_counters".to_owned(),
                reason: "batch counters must be >= 0 and optimistic_version >= 1",
            }));
        }

        QueryBuilder::upsert(dialect, table_name, "execution_key")
            .value(
                "execution_key",
                SqlValue::Text(record.execution_key.clone()),
            )
            .value("job_name", SqlValue::Text(record.job_name.clone()))
            .value("step_name", SqlValue::Text(record.step_name.clone()))
            .value(
                "partition_key",
                SqlValue::Text(record.partition_key.clone()),
            )
            .value("read_offset", SqlValue::Int64(record.read_offset))
            .value("write_count", SqlValue::Int64(record.write_count))
            .value("skip_count", SqlValue::Int64(record.skip_count))
            .value("commit_count", SqlValue::Int64(record.commit_count))
            .value("step_status", SqlValue::Text(record.step_status.clone()))
            .value(
                "optimistic_version",
                SqlValue::Int64(record.optimistic_version),
            )
            .value(
                "checkpoint_sha256",
                SqlValue::Text(record.checkpoint_sha256.clone()),
            )
            .value("updated_at_secs", SqlValue::Int64(record.updated_at_secs))
            .build()
    }

    pub fn select_resumable_steps_query(
        dialect: SqlDialect,
        table_name: &str,
        job_name: &str,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        validate_required_field(dialect, "job_name", job_name)?;
        if !(1..=MAX_RESUMABLE_STEP_LIMIT).contains(&limit) {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: "limit".to_owned(),
                reason: "resumable batch step query limit must be in 1..=1000",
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
            "SELECT execution_key, job_name, step_name, partition_key, read_offset, write_count, skip_count, commit_count, step_status, optimistic_version, checkpoint_sha256, updated_at_secs \
             FROM {quoted_table} WHERE job_name = {p1} AND step_status IN ('STARTED', 'FAILED') ORDER BY partition_key ASC {page_clause}"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Text(job_name.to_owned())],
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

    fn sample_record() -> BatchStepCheckpointRecord {
        BatchStepCheckpointRecord {
            execution_key: "nightly-settlement:settle-invoices:p-00".to_owned(),
            job_name: "nightly-settlement".to_owned(),
            step_name: "settle-invoices".to_owned(),
            partition_key: "p-00".to_owned(),
            read_offset: 2_048,
            write_count: 2_040,
            skip_count: 8,
            commit_count: 8,
            step_status: "STARTED".to_owned(),
            optimistic_version: 9,
            checkpoint_sha256: "a".repeat(64),
            updated_at_secs: 1_793_356_800,
        }
    }

    #[test]
    fn creates_batch_step_executions_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = BatchCheckpointSqlCatalog::create_batch_checkpoints_ddl(
                dialect,
                DEFAULT_BATCH_STEP_EXECUTIONS_TABLE,
            )
            .expect("valid DDL across 6 SQL engines");
            assert!(ddl.contains("execution_key"));
            assert!(ddl.contains("read_offset"));
            assert!(ddl.contains("optimistic_version"));
            assert!(ddl.contains("checkpoint_sha256"));

            assert!(BatchCheckpointSqlCatalog::create_batch_checkpoints_ddl(
                dialect,
                "linda_batch; DROP TABLE users;--"
            )
            .is_err());
        }
    }

    #[test]
    fn builds_parameterized_step_checkpoint_upsert_across_all_six_dialects() {
        let rec = sample_record();
        for dialect in ALL_DIALECTS {
            let built = BatchCheckpointSqlCatalog::upsert_step_checkpoint_query(
                dialect,
                DEFAULT_BATCH_STEP_EXECUTIONS_TABLE,
                &rec,
            )
            .expect("valid parameterized upsert");
            assert_eq!(built.dialect, dialect);
            assert!(!built.params.is_empty());
            if dialect == SqlDialect::Mssql {
                assert!(built.sql.contains("@P1"));
            }
        }

        let mut bad_sha = rec.clone();
        bad_sha.checkpoint_sha256 = "not-a-sha256".to_owned();
        assert!(BatchCheckpointSqlCatalog::upsert_step_checkpoint_query(
            SqlDialect::Postgres,
            DEFAULT_BATCH_STEP_EXECUTIONS_TABLE,
            &bad_sha,
        )
        .is_err());
    }

    #[test]
    fn selects_resumable_unfinished_partitions_ordered_by_partition_key_across_six_engines() {
        for dialect in ALL_DIALECTS {
            let q = BatchCheckpointSqlCatalog::select_resumable_steps_query(
                dialect,
                DEFAULT_BATCH_STEP_EXECUTIONS_TABLE,
                "nightly-settlement",
                50,
            )
            .expect("valid resumable partition query");
            assert!(q.sql.contains("ORDER BY partition_key ASC"));
            assert_eq!(
                q.params,
                vec![SqlValue::Text("nightly-settlement".to_owned())]
            );
        }
        assert!(BatchCheckpointSqlCatalog::select_resumable_steps_query(
            SqlDialect::Sqlite,
            DEFAULT_BATCH_STEP_EXECUTIONS_TABLE,
            "nightly-settlement",
            0,
        )
        .is_err());
    }
}
