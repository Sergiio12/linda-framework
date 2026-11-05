//! 6-engine SQL:2003 / SQL:2011 analytical window functions catalog
//! (`OVER (PARTITION BY ... ORDER BY ... ROWS BETWEEN ...)` in `linda_starter_data::analytics_window_sql`).
//!
//! Generates injection-safe, dialect-quoted analytical queries across SQLite (3.25+),
//! PostgreSQL, MySQL (8.0+), MariaDB (10.2+), Microsoft SQL Server (MSSQL), and Oracle Database:
//! - Per-tenant ranking (`ROW_NUMBER()`, `DENSE_RANK()`) and running cumulative totals.
//! - Time-series `LAG(..., 1, 0)` delta analysis and bounded sliding moving averages.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// Maximum sliding-window `ROWS BETWEEN <N> PRECEDING AND CURRENT ROW` span (`365` buckets).
pub const MAX_ANALYTICS_WINDOW_PRECEDING: u16 = 365;

/// 6-engine SQL catalog for operational BI, rankings, cumulative sums, and moving averages.
pub struct WindowAnalyticsSqlCatalog;

impl WindowAnalyticsSqlCatalog {
    /// Generates a per-tenant `ROW_NUMBER()`, `DENSE_RANK()`, and running cumulative `SUM()`
    /// analytical query, filtered to the top `top_n` rows per tenant (`1..=1_000`).
    pub fn tenant_rank_and_running_total_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_column: &str,
        entity_column: &str,
        metric_column: &str,
        tenant_id: &str,
        top_n: u32,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_tenant = dialect.quote_identifier(tenant_column)?;
        let q_entity = dialect.quote_identifier(entity_column)?;
        let q_metric = dialect.quote_identifier(metric_column)?;
        let q_rn = dialect.quote_identifier("row_num")?;
        let q_dr = dialect.quote_identifier("dense_rk")?;
        let q_cum = dialect.quote_identifier("running_total")?;

        let bounded_top = i64::from(top_n.clamp(1, 1_000));
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let sql = format!(
            "SELECT * FROM (\
             SELECT {q_tenant}, {q_entity}, {q_metric}, \
             ROW_NUMBER() OVER (PARTITION BY {q_tenant} ORDER BY {q_metric} DESC, {q_entity} ASC) AS {q_rn}, \
             DENSE_RANK() OVER (PARTITION BY {q_tenant} ORDER BY {q_metric} DESC) AS {q_dr}, \
             SUM({q_metric}) OVER (PARTITION BY {q_tenant} ORDER BY {q_metric} DESC, {q_entity} ASC \
             ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) AS {q_cum} \
             FROM {q_table} WHERE {q_tenant} = {p1}\
             ) ranked_q WHERE {q_rn} <= {p2} ORDER BY {q_rn} ASC"
        );

        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::from(tenant_id), SqlValue::Int64(bounded_top)],
        })
    }

    /// Generates a time-series `LAG(metric, 1, 0)` period-over-period delta and
    /// `AVG(metric) OVER (... ROWS BETWEEN N PRECEDING AND CURRENT ROW)` sliding window query.
    pub fn moving_average_and_lag_delta_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_column: &str,
        bucket_time_column: &str,
        metric_column: &str,
        tenant_id: &str,
        preceding_rows: u16,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_tenant = dialect.quote_identifier(tenant_column)?;
        let q_time = dialect.quote_identifier(bucket_time_column)?;
        let q_metric = dialect.quote_identifier(metric_column)?;
        let q_prev = dialect.quote_identifier("prev_value")?;
        let q_mov = dialect.quote_identifier("moving_avg")?;

        let span = preceding_rows.clamp(1, MAX_ANALYTICS_WINDOW_PRECEDING);
        let p1 = dialect.placeholder(1);

        let sql = format!(
            "SELECT {q_tenant}, {q_time}, {q_metric}, \
             LAG({q_metric}, 1, 0) OVER (PARTITION BY {q_tenant} ORDER BY {q_time} ASC) AS {q_prev}, \
             AVG({q_metric}) OVER (PARTITION BY {q_tenant} ORDER BY {q_time} ASC \
             ROWS BETWEEN {span} PRECEDING AND CURRENT ROW) AS {q_mov} \
             FROM {q_table} WHERE {q_tenant} = {p1} ORDER BY {q_time} ASC"
        );

        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![SqlValue::from(tenant_id)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_window_ranking_running_total_and_moving_average_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ranked = WindowAnalyticsSqlCatalog::tenant_rank_and_running_total_sql(
                dialect,
                "tenant_invoices",
                "tenant_id",
                "customer_id",
                "amount_cents",
                "acme",
                10,
            )
            .expect("valid ranked sql");
            assert_eq!(ranked.params.len(), 2);
            assert!(ranked.sql.contains("ROW_NUMBER() OVER (PARTITION BY"));
            assert!(ranked.sql.contains("DENSE_RANK() OVER"));
            assert!(ranked
                .sql
                .contains("ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW"));

            let series = WindowAnalyticsSqlCatalog::moving_average_and_lag_delta_sql(
                dialect,
                "daily_revenue",
                "tenant_id",
                "day_epoch",
                "revenue_cents",
                "acme",
                7,
            )
            .expect("valid moving avg sql");
            assert_eq!(series.params.len(), 1);
            assert!(series.sql.contains("LAG("));
            assert!(series
                .sql
                .contains("ROWS BETWEEN 7 PRECEDING AND CURRENT ROW"));
        }
        assert!(WindowAnalyticsSqlCatalog::moving_average_and_lag_delta_sql(
            SqlDialect::Oracle,
            "bad\"tbl",
            "tenant_id",
            "ts",
            "val",
            "acme",
            7,
        )
        .is_err());
    }
}
