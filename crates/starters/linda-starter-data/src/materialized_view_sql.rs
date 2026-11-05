//! 6-engine CQRS Materialized View Refresh & Incremental Projection Watermark SQL Catalog
//! (`linda_starter_data::materialized_view_sql`).
//!
//! Enables read-heavy CQRS projections across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server, and Oracle Database:
//! - Engine-native materialized/indexed view refresh statements (`REFRESH MATERIALIZED VIEW CONCURRENTLY`,
//!   `DBMS_MVIEW.REFRESH`, `ONLINE = ON` index maintenance, summary-table optimization).
//! - Durable projection watermark checkpoints (`linda_projection_watermarks`) tracking `last_event_seq`.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing durable CQRS read-model projection watermarks.
pub const DEFAULT_PROJECTION_WATERMARKS_TABLE: &str = "linda_projection_watermarks";

/// Refresh concurrency strategy for materialized read-model projections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshConcurrencyMode {
    /// Non-blocking refresh allowing concurrent readers (`CONCURRENTLY` / atomic online refresh).
    ConcurrentNonBlocking,
    /// Full atomic rebuild when no unique index is present or complete recomputation is needed.
    FullAtomicRebuild,
}

/// Durable watermark checkpoint for an asynchronous CQRS read-model projection worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionWatermarkRecord {
    pub projection_name: String,
    pub source_stream: String,
    pub last_event_seq: i64,
    pub lag_events: i64,
    pub updated_at_millis: i64,
}

/// 6-engine SQL catalog for CQRS materialized views and incremental projection watermarks.
pub struct MaterializedViewSqlCatalog;

impl MaterializedViewSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for CQRS projection watermarks across all 6 engines.
    pub fn create_watermarks_table_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"projection_name\" TEXT PRIMARY KEY NOT NULL, \
                 \"source_stream\" TEXT NOT NULL, \
                 \"last_event_seq\" INTEGER NOT NULL DEFAULT 0, \
                 \"lag_events\" INTEGER NOT NULL DEFAULT 0, \
                 \"updated_at_millis\" INTEGER NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"projection_name\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"source_stream\" VARCHAR(128) NOT NULL, \
                 \"last_event_seq\" BIGINT NOT NULL DEFAULT 0, \
                 \"lag_events\" BIGINT NOT NULL DEFAULT 0, \
                 \"updated_at_millis\" BIGINT NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `projection_name` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `source_stream` VARCHAR(128) NOT NULL, \
                 `last_event_seq` BIGINT NOT NULL DEFAULT 0, \
                 `lag_events` BIGINT NOT NULL DEFAULT 0, \
                 `updated_at_millis` BIGINT NOT NULL) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL \
                 CREATE TABLE {q_table} (\
                 [projection_name] NVARCHAR(128) PRIMARY KEY NOT NULL, \
                 [source_stream] NVARCHAR(128) NOT NULL, \
                 [last_event_seq] BIGINT NOT NULL DEFAULT 0, \
                 [lag_events] BIGINT NOT NULL DEFAULT 0, \
                 [updated_at_millis] BIGINT NOT NULL)"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN EXECUTE IMMEDIATE 'CREATE TABLE {q_table} (\
                 \"projection_name\" VARCHAR2(128) PRIMARY KEY NOT NULL, \
                 \"source_stream\" VARCHAR2(128) NOT NULL, \
                 \"last_event_seq\" NUMBER(19) DEFAULT 0 NOT NULL, \
                 \"lag_events\" NUMBER(19) DEFAULT 0 NOT NULL, \
                 \"updated_at_millis\" NUMBER(19) NOT NULL)'; \
                 EXCEPTION WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; END;"
            ),
        };
        Ok(ddl)
    }

    /// Generates dialect-native materialized/summary view refresh SQL.
    pub fn refresh_materialized_view_sql(
        dialect: SqlDialect,
        view_name: &str,
        mode: RefreshConcurrencyMode,
    ) -> Result<String, DialectError> {
        let q_view = dialect.quote_identifier(view_name)?;
        let sql = match (dialect, mode) {
            (SqlDialect::Postgres, RefreshConcurrencyMode::ConcurrentNonBlocking) => {
                format!("REFRESH MATERIALIZED VIEW CONCURRENTLY {q_view}")
            }
            (SqlDialect::Postgres, RefreshConcurrencyMode::FullAtomicRebuild) => {
                format!("REFRESH MATERIALIZED VIEW {q_view}")
            }
            (SqlDialect::Oracle, RefreshConcurrencyMode::ConcurrentNonBlocking) => {
                format!(
                    "BEGIN DBMS_MVIEW.REFRESH('{view_name}', method => 'F', atomic_refresh => FALSE); END;"
                )
            }
            (SqlDialect::Oracle, RefreshConcurrencyMode::FullAtomicRebuild) => {
                format!(
                    "BEGIN DBMS_MVIEW.REFRESH('{view_name}', method => 'C', atomic_refresh => TRUE); END;"
                )
            }
            (SqlDialect::Mssql, RefreshConcurrencyMode::ConcurrentNonBlocking) => {
                format!("ALTER INDEX ALL ON {q_view} REBUILD WITH (ONLINE = ON)")
            }
            (SqlDialect::Mssql, RefreshConcurrencyMode::FullAtomicRebuild) => {
                format!("ALTER INDEX ALL ON {q_view} REBUILD WITH (ONLINE = OFF)")
            }
            (
                SqlDialect::MySql | SqlDialect::MariaDb,
                RefreshConcurrencyMode::ConcurrentNonBlocking,
            ) => format!("ANALYZE LOCAL TABLE {q_view}"),
            (
                SqlDialect::MySql | SqlDialect::MariaDb,
                RefreshConcurrencyMode::FullAtomicRebuild,
            ) => format!("OPTIMIZE LOCAL TABLE {q_view}"),
            (SqlDialect::Sqlite, RefreshConcurrencyMode::ConcurrentNonBlocking) => {
                format!("ANALYZE {q_view}")
            }
            (SqlDialect::Sqlite, RefreshConcurrencyMode::FullAtomicRebuild) => {
                format!("REINDEX {q_view}")
            }
        };
        Ok(sql)
    }

    /// Builds an idempotent 6-engine `UPSERT` advancing a CQRS projection's `last_event_seq`.
    pub fn advance_projection_watermark_query(
        dialect: SqlDialect,
        table_name: &str,
        record: &ProjectionWatermarkRecord,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "projection_name")
            .value("projection_name", record.projection_name.clone())
            .value("source_stream", record.source_stream.clone())
            .value("last_event_seq", SqlValue::Int64(record.last_event_seq))
            .value("lag_events", SqlValue::Int64(record.lag_events))
            .value(
                "updated_at_millis",
                SqlValue::Int64(record.updated_at_millis),
            )
            .build()
    }

    /// Builds a parameterized query selecting projections whose lag exceeds `min_lag_events`.
    pub fn select_lagging_projections_query(
        dialect: SqlDialect,
        table_name: &str,
        min_lag_events: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_name = dialect.quote_identifier("projection_name")?;
        let q_stream = dialect.quote_identifier("source_stream")?;
        let q_seq = dialect.quote_identifier("last_event_seq")?;
        let q_lag = dialect.quote_identifier("lag_events")?;
        let q_updated = dialect.quote_identifier("updated_at_millis")?;
        let p1 = dialect.placeholder(1);
        let sql = format!(
            "SELECT {q_name}, {q_stream}, {q_seq}, {q_lag}, {q_updated} \
             FROM {q_table} WHERE {q_lag} >= {p1} ORDER BY {q_lag} DESC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::Int64(min_lag_events)],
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
    fn generates_create_watermarks_ddl_across_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let ddl = MaterializedViewSqlCatalog::create_watermarks_table_ddl(
                dialect,
                DEFAULT_PROJECTION_WATERMARKS_TABLE,
            )
            .expect("valid ddl");
            assert!(ddl.contains("projection_name"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("last_event_seq"), "{dialect:?}: {ddl}");
        }
        assert!(MaterializedViewSqlCatalog::create_watermarks_table_ddl(
            SqlDialect::Postgres,
            "bad;view"
        )
        .is_err());
    }

    #[test]
    fn renders_engine_specific_concurrent_and_full_materialized_view_refresh_sql() {
        let pg_conc = MaterializedViewSqlCatalog::refresh_materialized_view_sql(
            SqlDialect::Postgres,
            "mv_tenant_daily_revenue",
            RefreshConcurrencyMode::ConcurrentNonBlocking,
        )
        .unwrap();
        assert_eq!(
            pg_conc,
            "REFRESH MATERIALIZED VIEW CONCURRENTLY \"mv_tenant_daily_revenue\""
        );

        let ora = MaterializedViewSqlCatalog::refresh_materialized_view_sql(
            SqlDialect::Oracle,
            "mv_tenant_daily_revenue",
            RefreshConcurrencyMode::ConcurrentNonBlocking,
        )
        .unwrap();
        assert!(ora.contains("DBMS_MVIEW.REFRESH"));

        let mssql = MaterializedViewSqlCatalog::refresh_materialized_view_sql(
            SqlDialect::Mssql,
            "mv_tenant_daily_revenue",
            RefreshConcurrencyMode::ConcurrentNonBlocking,
        )
        .unwrap();
        assert!(mssql.contains("ONLINE = ON"));
    }

    #[test]
    fn builds_idempotent_watermark_upsert_and_lag_inspection_across_six_dialects() {
        let rec = ProjectionWatermarkRecord {
            projection_name: "order_summary_v2".to_owned(),
            source_stream: "orders.events".to_owned(),
            last_event_seq: 48_920,
            lag_events: 12,
            updated_at_millis: 1_793_000_000_000,
        };
        for dialect in ALL_DIALECTS {
            let upsert = MaterializedViewSqlCatalog::advance_projection_watermark_query(
                dialect,
                DEFAULT_PROJECTION_WATERMARKS_TABLE,
                &rec,
            )
            .expect("valid upsert");
            assert!(!upsert.sql.is_empty());
            assert_eq!(upsert.params.len(), 5);

            let lagging = MaterializedViewSqlCatalog::select_lagging_projections_query(
                dialect,
                DEFAULT_PROJECTION_WATERMARKS_TABLE,
                100,
            )
            .expect("valid lag select");
            assert!(lagging.sql.contains("lag_events"));
            assert_eq!(lagging.params, vec![SqlValue::Int64(100)]);
        }
    }
}
