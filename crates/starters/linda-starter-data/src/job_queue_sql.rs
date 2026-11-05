//! 6-engine SQL DDL and non-blocking worker claim (`SKIP LOCKED` / `READPAST`)
//! query catalog for durable background job queues (`linda_starter_data::job_queue_sql`).
//!
//! Pairs directly with [`linda_core::job_queue::JobQueuePort`], generating
//! injection-safe DDL and parameterized statements across `SQLite`, `PostgreSQL`,
//! `MySQL`, `MariaDB`, `MSSQL`, and `Oracle`:
//! - **PostgreSQL / MySQL 8+ / MariaDB 10.6+ / Oracle 19c+**: `FOR UPDATE SKIP LOCKED`
//!   so concurrent worker pods claim distinct high-priority jobs with zero lock waits.
//! - **Microsoft SQL Server (Windows 10 LocalDB / SQL Server 2019+)**:
//!   `WITH (UPDLOCK, READPAST, ROWLOCK)` table hints on `SELECT TOP (1)`.
//! - **SQLite**: deterministic `LIMIT 1` candidate selection designed to run inside
//!   a `BEGIN IMMEDIATE` WAL write transaction.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing durable background jobs and Dead-Letter Queue entries.
pub const DEFAULT_JOB_QUEUE_TABLE: &str = "linda_job_queue";

/// Multi-engine SQL catalog for durable priority job queues and DLQ management.
pub struct JobQueueSqlCatalog;

impl JobQueueSqlCatalog {
    /// Generates dialect-native `CREATE TABLE` DDL for `table_name` across all 6 engines.
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" TEXT PRIMARY KEY NOT NULL, \
                 \"queue_name\" TEXT NOT NULL, \
                 \"job_type\" TEXT NOT NULL, \
                 \"payload_json\" TEXT NOT NULL, \
                 \"priority\" INTEGER NOT NULL DEFAULT 10, \
                 \"state\" TEXT NOT NULL DEFAULT 'QUEUED', \
                 \"attempts\" INTEGER NOT NULL DEFAULT 0, \
                 \"max_attempts\" INTEGER NOT NULL DEFAULT 5, \
                 \"available_at_millis\" INTEGER NOT NULL, \
                 \"lease_owner\" TEXT, \
                 \"lease_expires_at_millis\" INTEGER, \
                 \"tenant_id\" TEXT, \
                 \"correlation_id\" TEXT NOT NULL, \
                 \"last_error\" TEXT)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"queue_name\" VARCHAR(128) NOT NULL, \
                 \"job_type\" VARCHAR(128) NOT NULL, \
                 \"payload_json\" JSONB NOT NULL, \
                 \"priority\" INTEGER NOT NULL DEFAULT 10, \
                 \"state\" VARCHAR(32) NOT NULL DEFAULT 'QUEUED', \
                 \"attempts\" INTEGER NOT NULL DEFAULT 0, \
                 \"max_attempts\" INTEGER NOT NULL DEFAULT 5, \
                 \"available_at_millis\" BIGINT NOT NULL, \
                 \"lease_owner\" VARCHAR(128), \
                 \"lease_expires_at_millis\" BIGINT, \
                 \"tenant_id\" VARCHAR(64), \
                 \"correlation_id\" VARCHAR(128) NOT NULL, \
                 \"last_error\" TEXT)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `id` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `queue_name` VARCHAR(128) NOT NULL, \
                 `job_type` VARCHAR(128) NOT NULL, \
                 `payload_json` JSON NOT NULL, \
                 `priority` INT NOT NULL DEFAULT 10, \
                 `state` VARCHAR(32) NOT NULL DEFAULT 'QUEUED', \
                 `attempts` INT NOT NULL DEFAULT 0, \
                 `max_attempts` INT NOT NULL DEFAULT 5, \
                 `available_at_millis` BIGINT NOT NULL, \
                 `lease_owner` VARCHAR(128), \
                 `lease_expires_at_millis` BIGINT, \
                 `tenant_id` VARCHAR(64), \
                 `correlation_id` VARCHAR(128) NOT NULL, \
                 `last_error` TEXT) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE {q_table} (\
                 [id] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [queue_name] NVARCHAR(128) NOT NULL, \
                 [job_type] NVARCHAR(128) NOT NULL, \
                 [payload_json] NVARCHAR(MAX) NOT NULL, \
                 [priority] INT NOT NULL DEFAULT 10, \
                 [state] NVARCHAR(32) NOT NULL DEFAULT N'QUEUED', \
                 [attempts] INT NOT NULL DEFAULT 0, \
                 [max_attempts] INT NOT NULL DEFAULT 5, \
                 [available_at_millis] BIGINT NOT NULL, \
                 [lease_owner] NVARCHAR(128) NULL, \
                 [lease_expires_at_millis] BIGINT NULL, \
                 [tenant_id] NVARCHAR(64) NULL, \
                 [correlation_id] NVARCHAR(128) NOT NULL, \
                 [last_error] NVARCHAR(MAX) NULL)"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q_table} (\
                 \"id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"queue_name\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"job_type\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"payload_json\" CLOB NOT NULL, \
                 \"priority\" NUMBER(10) DEFAULT 10 NOT NULL, \
                 \"state\" VARCHAR2(32 CHAR) DEFAULT 'QUEUED' NOT NULL, \
                 \"attempts\" NUMBER(10) DEFAULT 0 NOT NULL, \
                 \"max_attempts\" NUMBER(10) DEFAULT 5 NOT NULL, \
                 \"available_at_millis\" NUMBER(19) NOT NULL, \
                 \"lease_owner\" VARCHAR2(128 CHAR), \
                 \"lease_expires_at_millis\" NUMBER(19), \
                 \"tenant_id\" VARCHAR2(64 CHAR), \
                 \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"last_error\" CLOB)"
            ),
        };
        Ok(ddl)
    }

    /// Generates composite worker-poll index DDL (`queue_name`, `state`, `priority DESC`, `available_at_millis ASC`).
    pub fn create_ready_index_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_idx = dialect.quote_identifier(&format!("idx_{table_name}_ready"))?;
        let q_queue = dialect.quote_identifier("queue_name")?;
        let q_state = dialect.quote_identifier("state")?;
        let q_prio = dialect.quote_identifier("priority")?;
        let q_avail = dialect.quote_identifier("available_at_millis")?;

        let sql = match dialect {
            SqlDialect::Sqlite | SqlDialect::Postgres => format!(
                "CREATE INDEX IF NOT EXISTS {q_idx} ON {q_table} ({q_queue}, {q_state}, {q_prio} DESC, {q_avail} ASC)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb | SqlDialect::Mssql | SqlDialect::Oracle => format!(
                "CREATE INDEX {q_idx} ON {q_table} ({q_queue}, {q_state}, {q_prio} DESC, {q_avail} ASC)"
            ),
        };
        Ok(sql)
    }

    /// Builds a parameterized `INSERT` enqueueing a background job.
    #[allow(clippy::too_many_arguments)]
    pub fn build_enqueue(
        dialect: SqlDialect,
        table_name: &str,
        id: &str,
        queue_name: &str,
        job_type: &str,
        payload_json: &str,
        priority: i32,
        max_attempts: i32,
        available_at_millis: i64,
        tenant_id: Option<&str>,
        correlation_id: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let tenant_val = match tenant_id {
            Some(t) => SqlValue::from(t),
            None => SqlValue::Null,
        };
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "id",
                "queue_name",
                "job_type",
                "payload_json",
                "priority",
                "state",
                "attempts",
                "max_attempts",
                "available_at_millis",
                "tenant_id",
                "correlation_id",
            ])
            .row([
                SqlValue::from(id),
                SqlValue::from(queue_name),
                SqlValue::from(job_type),
                SqlValue::from(payload_json),
                SqlValue::Int64(i64::from(priority)),
                SqlValue::from("QUEUED"),
                SqlValue::Int64(0),
                SqlValue::Int64(i64::from(max_attempts)),
                SqlValue::Int64(available_at_millis),
                tenant_val,
                SqlValue::from(correlation_id),
            ])
            .build()
    }

    /// Builds a non-blocking worker claim query selecting the highest-priority ready
    /// job (or expired lease) using dialect-native concurrency hints (`SKIP LOCKED` / `READPAST`).
    pub fn build_claim_ready_select(
        dialect: SqlDialect,
        table_name: &str,
        queue_name: &str,
        now_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier("id")?;
        let q_queue = dialect.quote_identifier("queue_name")?;
        let q_state = dialect.quote_identifier("state")?;
        let q_prio = dialect.quote_identifier("priority")?;
        let q_avail = dialect.quote_identifier("available_at_millis")?;
        let q_lease_exp = dialect.quote_identifier("lease_expires_at_millis")?;

        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);

        let predicate = format!(
            "{q_queue} = {p1} AND (\
             ({q_state} IN ('QUEUED', 'RETRY_SCHEDULED') AND {q_avail} <= {p2}) \
             OR ({q_state} = 'LEASED' AND {q_lease_exp} <= {p3}))"
        );
        let order = format!("ORDER BY {q_prio} DESC, {q_avail} ASC, {q_id} ASC");

        let sql = match dialect {
            SqlDialect::Sqlite => format!(
                "SELECT * FROM {q_table} WHERE {predicate} {order} LIMIT 1"
            ),
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "SELECT * FROM {q_table} WHERE {predicate} {order} LIMIT 1 FOR UPDATE SKIP LOCKED"
            ),
            SqlDialect::Mssql => format!(
                "SELECT TOP (1) * FROM {q_table} WITH (UPDLOCK, READPAST, ROWLOCK) WHERE {predicate} {order}"
            ),
            SqlDialect::Oracle => format!(
                "SELECT * FROM {q_table} WHERE {predicate} {order} FETCH FIRST 1 ROWS ONLY FOR UPDATE SKIP LOCKED"
            ),
        };

        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::from(queue_name),
                SqlValue::Int64(now_millis),
                SqlValue::Int64(now_millis),
            ],
        })
    }

    /// Builds a parameterized `UPDATE` marking a leased job as `SUCCEEDED`.
    pub fn build_complete(
        dialect: SqlDialect,
        table_name: &str,
        job_id: &str,
        worker_id: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::update(dialect, table_name)
            .set("state", "SUCCEEDED")
            .set("lease_owner", SqlValue::Null)
            .set("lease_expires_at_millis", SqlValue::Null)
            .where_eq("id", job_id)
            .where_eq("lease_owner", worker_id)
            .build()
    }

    /// Builds a parameterized `UPDATE` quarantining a failed job into `DEAD_LETTERED`.
    pub fn build_dead_letter(
        dialect: SqlDialect,
        table_name: &str,
        job_id: &str,
        last_error: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::update(dialect, table_name)
            .set("state", "DEAD_LETTERED")
            .set("lease_owner", SqlValue::Null)
            .set("lease_expires_at_millis", SqlValue::Null)
            .set("last_error", last_error)
            .where_eq("id", job_id)
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_queue_sql_catalog_covers_six_engines_with_skip_locked_and_readpast() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = JobQueueSqlCatalog::create_table_ddl(dialect, DEFAULT_JOB_QUEUE_TABLE)
                .expect("table ddl");
            let idx = JobQueueSqlCatalog::create_ready_index_ddl(dialect, DEFAULT_JOB_QUEUE_TABLE)
                .expect("index ddl");
            assert!(ddl.contains("PRIMARY KEY"));
            assert!(idx.contains("DESC"));

            let enq = JobQueueSqlCatalog::build_enqueue(
                dialect,
                DEFAULT_JOB_QUEUE_TABLE,
                "job-1",
                "emails",
                "send_invoice",
                r#"{"inv":42}"#,
                20,
                5,
                1_760_000_000_000,
                Some("tenant-es"),
                "corr-1",
            )
            .expect("enqueue");
            assert_eq!(enq.params.len(), 11);

            let claim = JobQueueSqlCatalog::build_claim_ready_select(
                dialect,
                DEFAULT_JOB_QUEUE_TABLE,
                "emails",
                1_760_000_005_000,
            )
            .expect("claim");
            assert_eq!(claim.params.len(), 3);
            match dialect {
                SqlDialect::Mssql => {
                    assert!(claim.sql.contains("WITH (UPDLOCK, READPAST, ROWLOCK)"))
                }
                SqlDialect::Sqlite => assert!(claim.sql.ends_with("LIMIT 1")),
                _ => assert!(claim.sql.contains("FOR UPDATE SKIP LOCKED")),
            }

            let done = JobQueueSqlCatalog::build_complete(
                dialect,
                DEFAULT_JOB_QUEUE_TABLE,
                "job-1",
                "worker-1",
            )
            .expect("complete");
            assert_eq!(done.params.len(), 5);

            let dlq = JobQueueSqlCatalog::build_dead_letter(
                dialect,
                DEFAULT_JOB_QUEUE_TABLE,
                "job-1",
                "SMTP timeout",
            )
            .expect("dlq");
            assert_eq!(dlq.params.len(), 5);
        }
    }
}
