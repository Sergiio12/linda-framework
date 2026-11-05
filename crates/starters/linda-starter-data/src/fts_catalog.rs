//! 6-engine Full-Text Search (FTS) and encrypted PII blind-index lookup SQL catalog
//! (`linda_starter_data::fts_catalog`).
//!
//! Generates native full-text index DDL and parameterized ranked search queries for:
//! - **SQLite**: `FTS5` virtual table + `bm25(...)` ranking
//! - **PostgreSQL**: `GIN (to_tsvector('simple', ...))` + `websearch_to_tsquery` & `ts_rank_cd`
//! - **MySQL / MariaDB**: `FULLTEXT INDEX` + `MATCH(...) AGAINST (? IN NATURAL LANGUAGE MODE)`
//! - **Microsoft SQL Server**: `FULLTEXT INDEX` + `CONTAINS((...), @p1)`
//! - **Oracle Database**: `CTXSYS.CONTEXT` Oracle Text index + `CONTAINS(..., :1, 1) > 0`
//!
//! Also provides [`FullTextSearchCatalog::blind_index_lookup_sql`] pairing directly with
//! `linda_core::pii_redaction::BlindIndexHasher` for encrypted PII equality lookups.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// 6-engine SQL catalog for Full-Text Search and HMAC blind-index lookups.
pub struct FullTextSearchCatalog;

impl FullTextSearchCatalog {
    /// Generates dialect-native Full-Text Search index DDL over `text_columns` (`>= 1` column).
    pub fn create_fts_index_ddl(
        dialect: SqlDialect,
        table_name: &str,
        index_name: &str,
        text_columns: &[&str],
    ) -> Result<String, DialectError> {
        if text_columns.is_empty() {
            let _ = dialect.quote_identifier("")?;
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_index = dialect.quote_identifier(index_name)?;
        let mut quoted_cols = Vec::with_capacity(text_columns.len());
        for &col in text_columns {
            quoted_cols.push(dialect.quote_identifier(col)?);
        }

        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE VIRTUAL TABLE IF NOT EXISTS {q_index} USING fts5({}, content='{}')",
                quoted_cols.join(", "),
                table_name
            ),
            SqlDialect::Postgres => {
                let expr = quoted_cols
                    .iter()
                    .map(|c| format!("coalesce({c}, '')"))
                    .collect::<Vec<_>>()
                    .join(" || ' ' || ");
                format!(
                    "CREATE INDEX IF NOT EXISTS {q_index} ON {q_table} USING GIN (to_tsvector('simple', {expr}))"
                )
            }
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE FULLTEXT INDEX {q_index} ON {q_table} ({})",
                quoted_cols.join(", ")
            ),
            SqlDialect::Mssql => {
                let pk_name = dialect.quote_identifier(&format!("PK_{table_name}"))?;
                format!(
                    "CREATE FULLTEXT INDEX ON [dbo].{q_table} ({}) KEY INDEX {pk_name}",
                    quoted_cols.join(", ")
                )
            }
            SqlDialect::Oracle => format!(
                "CREATE INDEX {q_index} ON {q_table} ({}) INDEXTYPE IS CTXSYS.CONTEXT",
                quoted_cols[0]
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized ranked Full-Text Search query returning up to `limit` rows.
    pub fn ranked_search_sql(
        dialect: SqlDialect,
        table_name: &str,
        fts_index_or_table: &str,
        id_column: &str,
        text_columns: &[&str],
        search_term: &str,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if text_columns.is_empty() {
            return Err(QueryBuildError::EmptyColumns { operation: "FTS" });
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_fts = dialect.quote_identifier(fts_index_or_table)?;
        let q_id = dialect.quote_identifier(id_column)?;
        let mut quoted_cols = Vec::with_capacity(text_columns.len());
        for &col in text_columns {
            quoted_cols.push(dialect.quote_identifier(col)?);
        }
        let cap = i64::try_from(limit.clamp(1, 500)).unwrap_or(50);
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let sql = match dialect {
            SqlDialect::Sqlite => format!(
                "SELECT t.* FROM {q_table} t JOIN {q_fts} f ON f.rowid = t.{q_id} \
                 WHERE {q_fts} MATCH {p1} ORDER BY bm25({q_fts}) LIMIT {p2}"
            ),
            SqlDialect::Postgres => {
                let expr = quoted_cols
                    .iter()
                    .map(|c| format!("coalesce({c}, '')"))
                    .collect::<Vec<_>>()
                    .join(" || ' ' || ");
                format!(
                    "SELECT *, ts_rank_cd(to_tsvector('simple', {expr}), websearch_to_tsquery('simple', {p1})) AS fts_rank \
                     FROM {q_table} \
                     WHERE to_tsvector('simple', {expr}) @@ websearch_to_tsquery('simple', {p1}) \
                     ORDER BY fts_rank DESC LIMIT {p2}"
                )
            }
            SqlDialect::MySql | SqlDialect::MariaDb => {
                let cols = quoted_cols.join(", ");
                format!(
                    "SELECT * FROM {q_table} \
                     WHERE MATCH({cols}) AGAINST ({p1} IN NATURAL LANGUAGE MODE) \
                     LIMIT {p2}"
                )
            }
            SqlDialect::Mssql => {
                let cols = quoted_cols.join(", ");
                format!(
                    "SELECT * FROM {q_table} \
                     WHERE CONTAINS(({cols}), {p1}) \
                     ORDER BY {q_id} DESC OFFSET 0 ROWS FETCH NEXT {p2} ROWS ONLY"
                )
            }
            SqlDialect::Oracle => format!(
                "SELECT * FROM {q_table} \
                 WHERE CONTAINS({}, {p1}, 1) > 0 \
                 ORDER BY SCORE(1) DESC FETCH FIRST {p2} ROWS ONLY",
                quoted_cols[0]
            ),
        };

        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(search_term.trim().to_owned()),
                SqlValue::Int64(cap),
            ],
        })
    }

    /// Builds a parameterized blind-index lookup `SELECT * FROM <table> WHERE <col>_bidx IN (...)`
    /// supporting active + retiring HMAC keys from `BlindIndexHasher::candidate_blind_indexes`.
    pub fn blind_index_lookup_sql(
        dialect: SqlDialect,
        table_name: &str,
        blind_index_column: &str,
        candidate_tokens: &[String],
    ) -> Result<BuiltQuery, QueryBuildError> {
        if candidate_tokens.is_empty() {
            return Err(QueryBuildError::EmptyColumns {
                operation: "BLIND_INDEX_IN",
            });
        }
        QueryBuilder::select(dialect, table_name)
            .where_in(blind_index_column, candidate_tokens.iter().cloned())
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_fts_ddl_ranked_queries_and_blind_index_lookups_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = FullTextSearchCatalog::create_fts_index_ddl(
                dialect,
                "articles",
                "idx_articles_fts",
                &["title", "body"],
            )
            .expect("fts ddl");
            assert!(!ddl.is_empty());

            let search = FullTextSearchCatalog::ranked_search_sql(
                dialect,
                "articles",
                "idx_articles_fts",
                "id",
                &["title", "body"],
                "clean architecture rust",
                25,
            )
            .expect("ranked search");
            assert_eq!(search.params.len(), 2);
            assert!(search.sql.contains(&dialect.placeholder(1)));

            let bidx = FullTextSearchCatalog::blind_index_lookup_sql(
                dialect,
                "customers",
                "email_bidx",
                &[
                    "bidx_v2_0123456789abcdef0123456789abcdef".to_owned(),
                    "bidx_v1_fedcba9876543210fedcba9876543210".to_owned(),
                ],
            )
            .expect("blind index lookup");
            assert_eq!(bidx.params.len(), 2);
            assert!(bidx.sql.contains("IN ("));
        }

        // Reject SQL injection in table or column identifiers
        assert!(FullTextSearchCatalog::create_fts_index_ddl(
            SqlDialect::Sqlite,
            "articles'; DROP TABLE users;--",
            "idx_fts",
            &["title"],
        )
        .is_err());
    }
}
