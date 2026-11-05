//! 6-engine Zero-Downtime Expand/Contract Online Schema Migration & Keyset Backfill SQL Catalog
//! (`linda_starter_data::online_migration_sql`).
//!
//! Enables online schema evolution on 100M+ row tables across SQLite, PostgreSQL,
//! MySQL, MariaDB, Microsoft SQL Server, and Oracle Database without long table locks:
//! - Session lock-wait guards (`lock_timeout`, `innodb_lock_wait_timeout`, `SET LOCK_TIMEOUT`, `ddl_lock_timeout`).
//! - Bounded keyset chunk selection (`WHERE pk > ? AND target_col IS NULL ORDER BY pk ASC`).
//! - Durable checkpoint table (`linda_schema_backfills`) for resumable chunked backfills.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing durable online schema backfill checkpoints.
pub const DEFAULT_BACKFILL_PROGRESS_TABLE: &str = "linda_schema_backfills";

/// Durable checkpoint record for a chunked online column/index backfill job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackfillProgressRecord {
    pub migration_key: String,
    pub target_table: String,
    pub last_cursor_pk: i64,
    pub rows_migrated: i64,
    pub status: String,
}

/// 6-engine SQL catalog for zero-downtime lock-timeout guards, keyset backfill chunks & checkpoints.
pub struct OnlineMigrationSqlCatalog;

impl OnlineMigrationSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for resumable online backfill checkpoints.
    pub fn create_backfill_table_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"migration_key\" TEXT PRIMARY KEY NOT NULL, \
                 \"target_table\" TEXT NOT NULL, \
                 \"last_cursor_pk\" INTEGER NOT NULL DEFAULT 0, \
                 \"rows_migrated\" INTEGER NOT NULL DEFAULT 0, \
                 \"status\" TEXT NOT NULL, \
                 \"updated_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"migration_key\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"target_table\" VARCHAR(128) NOT NULL, \
                 \"last_cursor_pk\" BIGINT NOT NULL DEFAULT 0, \
                 \"rows_migrated\" BIGINT NOT NULL DEFAULT 0, \
                 \"status\" VARCHAR(32) NOT NULL, \
                 \"updated_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `migration_key` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `target_table` VARCHAR(128) NOT NULL, \
                 `last_cursor_pk` BIGINT NOT NULL DEFAULT 0, \
                 `rows_migrated` BIGINT NOT NULL DEFAULT 0, \
                 `status` VARCHAR(32) NOT NULL, \
                 `updated_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [migration_key] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [target_table] NVARCHAR(128) NOT NULL, \
                 [last_cursor_pk] BIGINT NOT NULL DEFAULT 0, \
                 [rows_migrated] BIGINT NOT NULL DEFAULT 0, \
                 [status] NVARCHAR(32) NOT NULL, \
                 [updated_at_millis] BIGINT NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"migration_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"target_table\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"last_cursor_pk\" NUMBER(19) DEFAULT 0 NOT NULL, \
                 \"rows_migrated\" NUMBER(19) DEFAULT 0 NOT NULL, \
                 \"status\" VARCHAR2(32 CHAR) NOT NULL, \
                 \"updated_at_millis\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Renders a session-scoped DDL/DML lock-wait timeout guard (`50ms..=60_000ms`) so
    /// online migrations abort fast rather than queuing catastrophic metadata lock convoys.
    pub fn session_lock_timeout_sql(
        dialect: SqlDialect,
        timeout_ms: u32,
    ) -> Result<String, DialectError> {
        if !(50..=60_000).contains(&timeout_ms) {
            return Err(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: timeout_ms.to_string(),
                reason: "lock timeout_ms must be between 50 and 60000",
            });
        }
        let secs = timeout_ms.div_ceil(1_000);
        let sql = match dialect {
            SqlDialect::Postgres => format!("SET LOCAL lock_timeout = '{timeout_ms}ms'"),
            SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("SET SESSION innodb_lock_wait_timeout = {secs}")
            }
            SqlDialect::Mssql => format!("SET LOCK_TIMEOUT {timeout_ms}"),
            SqlDialect::Oracle => format!("ALTER SESSION SET ddl_lock_timeout = {secs}"),
            SqlDialect::Sqlite => format!("PRAGMA busy_timeout = {timeout_ms}"),
        };
        Ok(sql)
    }

    /// Selects the next bounded keyset batch (`1..=10_000` rows) where the expanded column is still `NULL`.
    pub fn select_keyset_backfill_batch_sql(
        dialect: SqlDialect,
        target_table: &str,
        pk_column: &str,
        nullable_new_column: &str,
        last_cursor_pk: i64,
        batch_size: u32,
    ) -> Result<BuiltQuery, DialectError> {
        if !(1..=10_000).contains(&batch_size) {
            return Err(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: batch_size.to_string(),
                reason: "backfill batch_size must be between 1 and 10000",
            });
        }
        let q_table = dialect.quote_identifier(target_table)?;
        let q_pk = dialect.quote_identifier(pk_column)?;
        let q_col = dialect.quote_identifier(nullable_new_column)?;
        let p1 = dialect.placeholder(1);

        let sql = match dialect {
            SqlDialect::Mssql => format!(
                "SELECT TOP ({batch_size}) {q_pk} FROM {q_table} \
                 WHERE {q_pk} > {p1} AND {q_col} IS NULL ORDER BY {q_pk} ASC"
            ),
            SqlDialect::Oracle => format!(
                "SELECT {q_pk} FROM {q_table} \
                 WHERE {q_pk} > {p1} AND {q_col} IS NULL \
                 ORDER BY {q_pk} ASC FETCH FIRST {batch_size} ROWS ONLY"
            ),
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!(
                    "SELECT {q_pk} FROM {q_table} \
                     WHERE {q_pk} > {p1} AND {q_col} IS NULL \
                     ORDER BY {q_pk} ASC LIMIT {batch_size}"
                )
            }
        };

        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(last_cursor_pk)],
        })
    }

    /// Dialect-native `UPSERT` persisting the latest resumable backfill cursor checkpoint.
    pub fn upsert_backfill_checkpoint_sql(
        dialect: SqlDialect,
        checkpoint_table: &str,
        record: &BackfillProgressRecord,
        updated_at_millis: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, checkpoint_table, "migration_key")
            .value("migration_key", record.migration_key.clone())
            .value("target_table", record.target_table.clone())
            .value("last_cursor_pk", SqlValue::Int64(record.last_cursor_pk))
            .value("rows_migrated", SqlValue::Int64(record.rows_migrated))
            .value("status", record.status.clone())
            .value("updated_at_millis", SqlValue::Int64(updated_at_millis))
            .build()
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
    fn creates_backfill_checkpoint_ddl_across_all_six_engines_and_rejects_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = OnlineMigrationSqlCatalog::create_backfill_table_ddl(
                dialect,
                DEFAULT_BACKFILL_PROGRESS_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("migration_key"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("last_cursor_pk"), "{dialect:?}: {ddl}");
        }
        assert!(OnlineMigrationSqlCatalog::create_backfill_table_ddl(
            SqlDialect::Postgres,
            "bad; DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn renders_non_blocking_session_lock_timeout_guards_for_all_six_engines() {
        assert_eq!(
            OnlineMigrationSqlCatalog::session_lock_timeout_sql(SqlDialect::Postgres, 2_000)
                .unwrap(),
            "SET LOCAL lock_timeout = '2000ms'"
        );
        assert_eq!(
            OnlineMigrationSqlCatalog::session_lock_timeout_sql(SqlDialect::Mssql, 2_000).unwrap(),
            "SET LOCK_TIMEOUT 2000"
        );
        for dialect in ALL_DIALECTS {
            assert!(
                !OnlineMigrationSqlCatalog::session_lock_timeout_sql(dialect, 1_500)
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(OnlineMigrationSqlCatalog::session_lock_timeout_sql(SqlDialect::MySql, 0).is_err());
    }

    #[test]
    fn builds_keyset_backfill_batch_and_checkpoint_upsert_across_all_six_dialects() {
        let rec = BackfillProgressRecord {
            migration_key: "20261029_orders_currency_v2".to_owned(),
            target_table: "orders".to_owned(),
            last_cursor_pk: 50_000,
            rows_migrated: 50_000,
            status: "IN_PROGRESS".to_owned(),
        };
        for dialect in ALL_DIALECTS {
            let batch = OnlineMigrationSqlCatalog::select_keyset_backfill_batch_sql(
                dialect,
                "orders",
                "order_id",
                "currency_v2",
                50_000,
                1_000,
            )
            .expect("keyset batch");
            assert!(batch.sql.contains("IS NULL"), "{dialect:?}: {}", batch.sql);
            assert_eq!(batch.params, vec![SqlValue::Int64(50_000)]);

            let up = OnlineMigrationSqlCatalog::upsert_backfill_checkpoint_sql(
                dialect,
                DEFAULT_BACKFILL_PROGRESS_TABLE,
                &rec,
                1_760_000_000_000,
            )
            .expect("checkpoint upsert");
            assert!(!up.sql.is_empty());
        }
    }
}
