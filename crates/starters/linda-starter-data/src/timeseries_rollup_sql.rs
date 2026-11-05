//! Append-optimized 6-engine time-series storage, BRIN/clustered indexes, parameterized
//! micro-batch `INSERT` coalescing, and hourly downsampled rollup SQL catalog
//! (`linda_starter_data::timeseries_rollup_sql`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, SqlValue};

/// Default raw time-series samples table name.
pub const DEFAULT_TIMESERIES_POINTS_TABLE: &str = "linda_timeseries_points";
/// Default hourly downsampled rollup table name.
pub const DEFAULT_TIMESERIES_ROLLUP_TABLE: &str = "linda_timeseries_hourly_rollup";
/// Maximum number of samples coalesced in a single parameterized bulk `INSERT`.
pub const MAX_BULK_INSERT_POINTS: usize = 1_000;

/// Single time-series sample in a micro-batched bulk write (`sample_value` in scaled integer units).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSeriesPointDraft {
    pub tenant_id: String,
    pub metric_name: String,
    pub recorded_at_secs: i64,
    pub sample_value: i64,
}

/// 6-engine append-only time-series & hourly rollup SQL catalog.
#[derive(Debug, Clone)]
pub struct TimeSeriesRollupSqlCatalog {
    dialect: SqlDialect,
    points_table: String,
    rollup_table: String,
}

impl TimeSeriesRollupSqlCatalog {
    #[must_use]
    pub fn new(dialect: SqlDialect) -> Self {
        Self {
            dialect,
            points_table: DEFAULT_TIMESERIES_POINTS_TABLE.to_owned(),
            rollup_table: DEFAULT_TIMESERIES_ROLLUP_TABLE.to_owned(),
        }
    }

    pub fn with_tables(
        dialect: SqlDialect,
        points_table: impl Into<String>,
        rollup_table: impl Into<String>,
    ) -> Result<Self, DialectError> {
        let pts = points_table.into();
        let roll = rollup_table.into();
        dialect.validate_identifier(&pts)?;
        dialect.validate_identifier(&roll)?;
        Ok(Self {
            dialect,
            points_table: pts,
            rollup_table: roll,
        })
    }

    /// Generates dialect-native append-optimized raw points + hourly rollup DDL statements
    /// (PostgreSQL `USING BRIN`, SQLite `WITHOUT ROWID`, MySQL/MariaDB clustered InnoDB,
    /// MSSQL clustered index, Oracle `NUMBER(19)`).
    #[must_use]
    pub fn create_points_and_rollup_ddl(&self) -> Vec<String> {
        let pts = self
            .dialect
            .quote_identifier(&self.points_table)
            .unwrap_or_else(|_| self.points_table.clone());
        let roll = self
            .dialect
            .quote_identifier(&self.rollup_table)
            .unwrap_or_else(|_| self.rollup_table.clone());
        let idx_name = format!("idx_{}_ts", self.points_table);
        let q_idx = self
            .dialect
            .quote_identifier(&idx_name)
            .unwrap_or_else(|_| idx_name.clone());

        match self.dialect {
            SqlDialect::Postgres => vec![
                format!(
                    "CREATE TABLE IF NOT EXISTS {pts} (\
                        \"point_id\" BIGSERIAL PRIMARY KEY, \
                        \"tenant_id\" VARCHAR(64) NOT NULL, \
                        \"metric_name\" VARCHAR(128) NOT NULL, \
                        \"recorded_at_secs\" BIGINT NOT NULL, \
                        \"sample_value\" BIGINT NOT NULL\
                    )"
                ),
                format!(
                    "CREATE INDEX IF NOT EXISTS {q_idx} ON {pts} USING BRIN (\"recorded_at_secs\")"
                ),
                format!(
                    "CREATE TABLE IF NOT EXISTS {roll} (\
                        \"tenant_id\" VARCHAR(64) NOT NULL, \
                        \"metric_name\" VARCHAR(128) NOT NULL, \
                        \"bucket_hour_secs\" BIGINT NOT NULL, \
                        \"sample_count\" BIGINT NOT NULL, \
                        \"sum_value\" BIGINT NOT NULL, \
                        \"min_value\" BIGINT NOT NULL, \
                        \"max_value\" BIGINT NOT NULL, \
                        PRIMARY KEY (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\")\
                    )"
                ),
            ],
            SqlDialect::Sqlite => vec![
                format!(
                    "CREATE TABLE IF NOT EXISTS {pts} (\
                        \"point_id\" INTEGER PRIMARY KEY AUTOINCREMENT, \
                        \"tenant_id\" TEXT NOT NULL, \
                        \"metric_name\" TEXT NOT NULL, \
                        \"recorded_at_secs\" INTEGER NOT NULL, \
                        \"sample_value\" INTEGER NOT NULL\
                    )"
                ),
                format!(
                    "CREATE INDEX IF NOT EXISTS {q_idx} ON {pts} (\"tenant_id\", \"metric_name\", \"recorded_at_secs\")"
                ),
                format!(
                    "CREATE TABLE IF NOT EXISTS {roll} (\
                        \"tenant_id\" TEXT NOT NULL, \
                        \"metric_name\" TEXT NOT NULL, \
                        \"bucket_hour_secs\" INTEGER NOT NULL, \
                        \"sample_count\" INTEGER NOT NULL, \
                        \"sum_value\" INTEGER NOT NULL, \
                        \"min_value\" INTEGER NOT NULL, \
                        \"max_value\" INTEGER NOT NULL, \
                        PRIMARY KEY (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\")\
                    ) WITHOUT ROWID"
                ),
            ],
            SqlDialect::MySql | SqlDialect::MariaDb => vec![
                format!(
                    "CREATE TABLE IF NOT EXISTS {pts} (\
                        `point_id` BIGINT NOT NULL AUTO_INCREMENT, \
                        `tenant_id` VARCHAR(64) NOT NULL, \
                        `metric_name` VARCHAR(128) NOT NULL, \
                        `recorded_at_secs` BIGINT NOT NULL, \
                        `sample_value` BIGINT NOT NULL, \
                        PRIMARY KEY (`tenant_id`, `metric_name`, `recorded_at_secs`, `point_id`), \
                        KEY `idx_point_id` (`point_id`)\
                    ) ENGINE=InnoDB"
                ),
                format!(
                    "CREATE TABLE IF NOT EXISTS {roll} (\
                        `tenant_id` VARCHAR(64) NOT NULL, \
                        `metric_name` VARCHAR(128) NOT NULL, \
                        `bucket_hour_secs` BIGINT NOT NULL, \
                        `sample_count` BIGINT NOT NULL, \
                        `sum_value` BIGINT NOT NULL, \
                        `min_value` BIGINT NOT NULL, \
                        `max_value` BIGINT NOT NULL, \
                        PRIMARY KEY (`tenant_id`, `metric_name`, `bucket_hour_secs`)\
                    ) ENGINE=InnoDB"
                ),
            ],
            SqlDialect::Mssql => vec![
                format!(
                    "IF OBJECT_ID(N'{raw_pts}', N'U') IS NULL CREATE TABLE {pts} (\
                        [point_id] BIGINT IDENTITY(1,1) NOT NULL, \
                        [tenant_id] NVARCHAR(64) NOT NULL, \
                        [metric_name] NVARCHAR(128) NOT NULL, \
                        [recorded_at_secs] BIGINT NOT NULL, \
                        [sample_value] BIGINT NOT NULL, \
                        CONSTRAINT [pk_{raw_pts}] PRIMARY KEY CLUSTERED ([tenant_id], [metric_name], [recorded_at_secs], [point_id])\
                    )",
                    raw_pts = self.points_table
                ),
                format!(
                    "IF OBJECT_ID(N'{raw_roll}', N'U') IS NULL CREATE TABLE {roll} (\
                        [tenant_id] NVARCHAR(64) NOT NULL, \
                        [metric_name] NVARCHAR(128) NOT NULL, \
                        [bucket_hour_secs] BIGINT NOT NULL, \
                        [sample_count] BIGINT NOT NULL, \
                        [sum_value] BIGINT NOT NULL, \
                        [min_value] BIGINT NOT NULL, \
                        [max_value] BIGINT NOT NULL, \
                        CONSTRAINT [pk_{raw_roll}] PRIMARY KEY CLUSTERED ([tenant_id], [metric_name], [bucket_hour_secs])\
                    )",
                    raw_roll = self.rollup_table
                ),
            ],
            SqlDialect::Oracle => vec![
                format!(
                    "CREATE TABLE {pts} (\
                        \"point_id\" NUMBER(19) GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, \
                        \"tenant_id\" VARCHAR2(64) NOT NULL, \
                        \"metric_name\" VARCHAR2(128) NOT NULL, \
                        \"recorded_at_secs\" NUMBER(19) NOT NULL, \
                        \"sample_value\" NUMBER(19) NOT NULL\
                    )"
                ),
                format!(
                    "CREATE TABLE {roll} (\
                        \"tenant_id\" VARCHAR2(64) NOT NULL, \
                        \"metric_name\" VARCHAR2(128) NOT NULL, \
                        \"bucket_hour_secs\" NUMBER(19) NOT NULL, \
                        \"sample_count\" NUMBER(19) NOT NULL, \
                        \"sum_value\" NUMBER(19) NOT NULL, \
                        \"min_value\" NUMBER(19) NOT NULL, \
                        \"max_value\" NUMBER(19) NOT NULL, \
                        PRIMARY KEY (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\")\
                    )"
                ),
            ],
        }
    }

    /// Builds a single parameterized multi-row micro-batch `INSERT` statement across all 6 dialects.
    pub fn build_microbatch_insert(
        &self,
        points: &[TimeSeriesPointDraft],
    ) -> Result<(String, Vec<SqlValue>), DialectError> {
        if points.is_empty() || points.len() > MAX_BULK_INSERT_POINTS {
            return Err(DialectError::InvalidIdentifier {
                dialect: self.dialect.as_str(),
                identifier: format!("batch_len={}", points.len()),
                reason: "microbatch point count must be in 1..=1000",
            });
        }
        let pts = self.dialect.quote_identifier(&self.points_table)?;
        let c_tenant = self.dialect.quote_identifier("tenant_id")?;
        let c_metric = self.dialect.quote_identifier("metric_name")?;
        let c_ts = self.dialect.quote_identifier("recorded_at_secs")?;
        let c_val = self.dialect.quote_identifier("sample_value")?;

        let mut params = Vec::with_capacity(points.len() * 4);
        if self.dialect == SqlDialect::Oracle {
            let mut sql = String::from("INSERT ALL ");
            for pt in points {
                if pt.tenant_id.trim().is_empty() || pt.metric_name.trim().is_empty() {
                    return Err(DialectError::InvalidIdentifier {
                        dialect: self.dialect.as_str(),
                        identifier: String::new(),
                        reason: "tenant_id and metric_name must be non-empty",
                    });
                }
                params.push(SqlValue::Text(pt.tenant_id.clone()));
                let p1 = self.dialect.placeholder(params.len());
                params.push(SqlValue::Text(pt.metric_name.clone()));
                let p2 = self.dialect.placeholder(params.len());
                params.push(SqlValue::Int64(pt.recorded_at_secs));
                let p3 = self.dialect.placeholder(params.len());
                params.push(SqlValue::Int64(pt.sample_value));
                let p4 = self.dialect.placeholder(params.len());
                sql.push_str(&format!(
                    "INTO {pts} ({c_tenant}, {c_metric}, {c_ts}, {c_val}) VALUES ({p1}, {p2}, {p3}, {p4}) "
                ));
            }
            sql.push_str("SELECT 1 FROM DUAL");
            return Ok((sql, params));
        }

        let mut row_tuples = Vec::with_capacity(points.len());
        for pt in points {
            if pt.tenant_id.trim().is_empty() || pt.metric_name.trim().is_empty() {
                return Err(DialectError::InvalidIdentifier {
                    dialect: self.dialect.as_str(),
                    identifier: String::new(),
                    reason: "tenant_id and metric_name must be non-empty",
                });
            }
            params.push(SqlValue::Text(pt.tenant_id.clone()));
            let p1 = self.dialect.placeholder(params.len());
            params.push(SqlValue::Text(pt.metric_name.clone()));
            let p2 = self.dialect.placeholder(params.len());
            params.push(SqlValue::Int64(pt.recorded_at_secs));
            let p3 = self.dialect.placeholder(params.len());
            params.push(SqlValue::Int64(pt.sample_value));
            let p4 = self.dialect.placeholder(params.len());
            row_tuples.push(format!("({p1}, {p2}, {p3}, {p4})"));
        }
        let sql = format!(
            "INSERT INTO {pts} ({c_tenant}, {c_metric}, {c_ts}, {c_val}) VALUES {}",
            row_tuples.join(", ")
        );
        Ok((sql, params))
    }

    /// Builds a parameterized range query over the hourly rollup table ordered by `bucket_hour_secs ASC`.
    pub fn select_hourly_rollup_window(
        &self,
        tenant_id: &str,
        metric_name: &str,
        from_hour_secs: i64,
        to_hour_secs: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let roll = self.dialect.quote_identifier(&self.rollup_table)?;
        let c_tenant = self.dialect.quote_identifier("tenant_id")?;
        let c_metric = self.dialect.quote_identifier("metric_name")?;
        let c_bucket = self.dialect.quote_identifier("bucket_hour_secs")?;
        let c_cnt = self.dialect.quote_identifier("sample_count")?;
        let c_sum = self.dialect.quote_identifier("sum_value")?;
        let c_min = self.dialect.quote_identifier("min_value")?;
        let c_max = self.dialect.quote_identifier("max_value")?;

        let p1 = self.dialect.placeholder(1);
        let p2 = self.dialect.placeholder(2);
        let p3 = self.dialect.placeholder(3);
        let p4 = self.dialect.placeholder(4);
        let sql = format!(
            "SELECT {c_bucket}, {c_cnt}, {c_sum}, {c_min}, {c_max} \
             FROM {roll} \
             WHERE {c_tenant} = {p1} AND {c_metric} = {p2} AND {c_bucket} >= {p3} AND {c_bucket} <= {p4} \
             ORDER BY {c_bucket} ASC"
        );
        Ok(BuiltQuery {
            dialect: self.dialect,
            sql,
            params: vec![
                SqlValue::Text(tenant_id.to_owned()),
                SqlValue::Text(metric_name.to_owned()),
                SqlValue::Int64(from_hour_secs),
                SqlValue::Int64(to_hour_secs),
            ],
        })
    }

    /// Generates dialect-native idempotent server-side downsampling SQL (`COUNT`, `SUM`, `MIN`, `MAX`).
    #[must_use]
    pub fn downsample_into_hourly_rollup_sql(&self) -> String {
        let pts = self
            .dialect
            .quote_identifier(&self.points_table)
            .unwrap_or_else(|_| self.points_table.clone());
        let roll = self
            .dialect
            .quote_identifier(&self.rollup_table)
            .unwrap_or_else(|_| self.rollup_table.clone());
        match self.dialect {
            SqlDialect::Postgres | SqlDialect::Sqlite => format!(
                "INSERT INTO {roll} (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\", \"sample_count\", \"sum_value\", \"min_value\", \"max_value\") \
                 SELECT \"tenant_id\", \"metric_name\", (\"recorded_at_secs\" / 3600) * 3600 AS bucket_hr, COUNT(*), SUM(\"sample_value\"), MIN(\"sample_value\"), MAX(\"sample_value\") \
                 FROM {pts} GROUP BY \"tenant_id\", \"metric_name\", (\"recorded_at_secs\" / 3600) * 3600 \
                 ON CONFLICT (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\") DO UPDATE SET \
                 \"sample_count\" = EXCLUDED.\"sample_count\", \"sum_value\" = EXCLUDED.\"sum_value\", \
                 \"min_value\" = EXCLUDED.\"min_value\", \"max_value\" = EXCLUDED.\"max_value\""
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "INSERT INTO {roll} (`tenant_id`, `metric_name`, `bucket_hour_secs`, `sample_count`, `sum_value`, `min_value`, `max_value`) \
                 SELECT `tenant_id`, `metric_name`, (`recorded_at_secs` DIV 3600) * 3600 AS bucket_hr, COUNT(*), SUM(`sample_value`), MIN(`sample_value`), MAX(`sample_value`) \
                 FROM {pts} GROUP BY `tenant_id`, `metric_name`, (`recorded_at_secs` DIV 3600) * 3600 \
                 ON DUPLICATE KEY UPDATE `sample_count` = VALUES(`sample_count`), `sum_value` = VALUES(`sum_value`), \
                 `min_value` = VALUES(`min_value`), `max_value` = VALUES(`max_value`)"
            ),
            SqlDialect::Mssql => format!(
                "MERGE INTO {roll} AS target USING (\
                    SELECT [tenant_id], [metric_name], ([recorded_at_secs] / 3600) * 3600 AS [bucket_hour_secs], \
                    COUNT(*) AS [sample_count], SUM([sample_value]) AS [sum_value], MIN([sample_value]) AS [min_value], MAX([sample_value]) AS [max_value] \
                    FROM {pts} GROUP BY [tenant_id], [metric_name], ([recorded_at_secs] / 3600) * 3600\
                 ) AS src ON (target.[tenant_id] = src.[tenant_id] AND target.[metric_name] = src.[metric_name] AND target.[bucket_hour_secs] = src.[bucket_hour_secs]) \
                 WHEN MATCHED THEN UPDATE SET target.[sample_count] = src.[sample_count], target.[sum_value] = src.[sum_value], target.[min_value] = src.[min_value], target.[max_value] = src.[max_value] \
                 WHEN NOT MATCHED THEN INSERT ([tenant_id], [metric_name], [bucket_hour_secs], [sample_count], [sum_value], [min_value], [max_value]) \
                 VALUES (src.[tenant_id], src.[metric_name], src.[bucket_hour_secs], src.[sample_count], src.[sum_value], src.[min_value], src.[max_value]);"
            ),
            SqlDialect::Oracle => format!(
                "MERGE INTO {roll} target USING (\
                    SELECT \"tenant_id\", \"metric_name\", TRUNC(\"recorded_at_secs\" / 3600) * 3600 AS \"bucket_hour_secs\", \
                    COUNT(*) AS \"sample_count\", SUM(\"sample_value\") AS \"sum_value\", MIN(\"sample_value\") AS \"min_value\", MAX(\"sample_value\") AS \"max_value\" \
                    FROM {pts} GROUP BY \"tenant_id\", \"metric_name\", TRUNC(\"recorded_at_secs\" / 3600) * 3600\
                 ) src ON (target.\"tenant_id\" = src.\"tenant_id\" AND target.\"metric_name\" = src.\"metric_name\" AND target.\"bucket_hour_secs\" = src.\"bucket_hour_secs\") \
                 WHEN MATCHED THEN UPDATE SET target.\"sample_count\" = src.\"sample_count\", target.\"sum_value\" = src.\"sum_value\", target.\"min_value\" = src.\"min_value\", target.\"max_value\" = src.\"max_value\" \
                 WHEN NOT MATCHED THEN INSERT (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\", \"sample_count\", \"sum_value\", \"min_value\", \"max_value\") \
                 VALUES (src.\"tenant_id\", src.\"metric_name\", src.\"bucket_hour_secs\", src.\"sample_count\", src.\"sum_value\", src.\"min_value\", src.\"max_value\")"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_brin_without_rowid_and_clustered_timeseries_ddl_for_all_six_engines() {
        let dialects = [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ];
        for dialect in dialects {
            let cat = TimeSeriesRollupSqlCatalog::new(dialect);
            let stmts = cat.create_points_and_rollup_ddl();
            assert!(stmts.len() >= 2, "missing DDL statements for {dialect:?}");
            let joined = stmts.join("\n");
            assert!(joined.contains(DEFAULT_TIMESERIES_POINTS_TABLE));
            assert!(joined.contains(DEFAULT_TIMESERIES_ROLLUP_TABLE));
            if dialect == SqlDialect::Postgres {
                assert!(
                    joined.contains("USING BRIN"),
                    "Postgres must emit BRIN index for append-only time-series"
                );
            }
            if dialect == SqlDialect::Sqlite {
                assert!(joined.contains("WITHOUT ROWID"));
            }
            let rollup_sql = cat.downsample_into_hourly_rollup_sql();
            assert!(rollup_sql.contains("3600"));
        }
    }

    #[test]
    fn builds_parameterized_microbatch_insert_and_hourly_rollup_window_query() {
        let batch = vec![
            TimeSeriesPointDraft {
                tenant_id: "acme".to_owned(),
                metric_name: "http.latency_us".to_owned(),
                recorded_at_secs: 1_700_000_010,
                sample_value: 1_250,
            },
            TimeSeriesPointDraft {
                tenant_id: "acme".to_owned(),
                metric_name: "http.latency_us".to_owned(),
                recorded_at_secs: 1_700_000_015,
                sample_value: 980,
            },
        ];

        let pg = TimeSeriesRollupSqlCatalog::new(SqlDialect::Postgres);
        let (pg_sql, pg_params) = pg.build_microbatch_insert(&batch).expect("pg microbatch");
        assert!(pg_sql.contains("$1") && pg_sql.contains("$8"), "{pg_sql}");
        assert_eq!(pg_params.len(), 8);

        let ora = TimeSeriesRollupSqlCatalog::new(SqlDialect::Oracle);
        let (ora_sql, ora_params) = ora.build_microbatch_insert(&batch).expect("ora microbatch");
        assert!(
            ora_sql.contains("INSERT ALL") && ora_sql.contains(":8"),
            "{ora_sql}"
        );
        assert_eq!(ora_params.len(), 8);

        let window = pg
            .select_hourly_rollup_window("acme", "http.latency_us", 1_700_000_000, 1_700_036_000)
            .expect("rollup window");
        assert!(window.sql.contains("bucket_hour_secs"));
        assert_eq!(window.params.len(), 4);
    }

    #[test]
    fn rejects_empty_microbatch_and_sql_injection_table_names() {
        assert!(TimeSeriesRollupSqlCatalog::with_tables(
            SqlDialect::Postgres,
            "pts; DROP TABLE x;--",
            DEFAULT_TIMESERIES_ROLLUP_TABLE
        )
        .is_err());
        let cat = TimeSeriesRollupSqlCatalog::new(SqlDialect::Sqlite);
        assert!(cat.build_microbatch_insert(&[]).is_err());
    }
}
