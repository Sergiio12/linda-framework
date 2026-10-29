//! 6-engine hybrid relational + JSON document path query catalog
//! (`linda_starter_data::json_doc_sql`).
//!
//! Translates validated dotted JSON attribute paths (`"customer.tier"`, `"metadata.region"`)
//! into native, injection-safe SQL expressions across all 6 engines:
//! - **SQLite**: `json_extract("doc", '$.customer.tier')`
//! - **PostgreSQL**: `"doc"#>>'{customer,tier}'` (plus `GIN` index DDL)
//! - **MySQL / MariaDB**: `JSON_UNQUOTE(JSON_EXTRACT(`doc`, '$.customer.tier'))`
//! - **Microsoft SQL Server (MSSQL)**: `JSON_VALUE([doc], N'$.customer.tier')`
//! - **Oracle Database 19c / 23ai**: `JSON_VALUE("doc", '$.customer.tier')`

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// Maximum depth of dotted JSON path segments (`8` levels).
pub const MAX_JSON_PATH_SEGMENTS: usize = 8;

/// 6-engine SQL catalog for hybrid JSON document indexing and scalar extraction queries.
pub struct JsonDocumentSqlCatalog;

impl JsonDocumentSqlCatalog {
    /// Returns the idiomatic JSON column DDL type (with `IS JSON` check where required) per engine.
    #[must_use]
    pub const fn json_column_type_sql(dialect: SqlDialect) -> &'static str {
        match dialect {
            SqlDialect::Sqlite => "TEXT NOT NULL CHECK (json_valid(\"payload_json\"))",
            SqlDialect::Postgres => "JSONB NOT NULL",
            SqlDialect::MySql => "JSON NOT NULL",
            SqlDialect::MariaDb => "LONGTEXT NOT NULL CHECK (JSON_VALID(`payload_json`))",
            SqlDialect::Mssql => "NVARCHAR(MAX) NOT NULL CHECK (ISJSON([payload_json]) = 1)",
            SqlDialect::Oracle => "CLOB NOT NULL CHECK (\"payload_json\" IS JSON)",
        }
    }

    /// Renders a dialect-native scalar text extraction expression for `dotted_json_path`
    /// on `json_column`, validating every path segment against `[A-Za-z0-9_-]`.
    pub fn scalar_json_extract_expr(
        dialect: SqlDialect,
        json_column: &str,
        dotted_json_path: &str,
    ) -> Result<String, DialectError> {
        let q_col = dialect.quote_identifier(json_column)?;
        let segments = validate_json_path(dialect, dotted_json_path)?;
        let dollar_path = format!("$.{}", segments.join("."));

        let expr = match dialect {
            SqlDialect::Sqlite => format!("json_extract({q_col}, '{dollar_path}')"),
            SqlDialect::Postgres => {
                if let [single] = segments.as_slice() {
                    format!("{q_col}->>'{single}'")
                } else {
                    format!("{q_col}#>>'{{{}}}'", segments.join(","))
                }
            }
            SqlDialect::MySql | SqlDialect::MariaDb => {
                format!("JSON_UNQUOTE(JSON_EXTRACT({q_col}, '{dollar_path}'))")
            }
            SqlDialect::Mssql => format!("JSON_VALUE({q_col}, N'{dollar_path}')"),
            SqlDialect::Oracle => format!("JSON_VALUE({q_col}, '{dollar_path}')"),
        };
        Ok(expr)
    }

    /// Builds a parameterized `SELECT` filtering `table_name` by `tenant_id` and
    /// a scalar JSON attribute equality predicate across all 6 SQL engines.
    pub fn select_by_json_field_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_column: &str,
        json_column: &str,
        dotted_json_path: &str,
        tenant_id: &str,
        expected_value: &str,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_tenant = dialect.quote_identifier(tenant_column)?;
        let json_expr = Self::scalar_json_extract_expr(dialect, json_column, dotted_json_path)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        Ok(BuiltQuery {
            dialect,
            sql: format!("SELECT * FROM {q_table} WHERE {q_tenant} = {p1} AND {json_expr} = {p2}"),
            params: vec![SqlValue::from(tenant_id), SqlValue::from(expected_value)],
        })
    }
}

fn validate_json_path(dialect: SqlDialect, dotted: &str) -> Result<Vec<&str>, DialectError> {
    let trimmed = dotted.trim();
    if trimmed.is_empty() {
        return Err(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: String::new(),
            reason: "JSON path must not be empty",
        });
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() > MAX_JSON_PATH_SEGMENTS {
        return Err(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: trimmed.to_owned(),
            reason: "JSON path exceeds maximum segment depth",
        });
    }
    for seg in &parts {
        if seg.is_empty()
            || seg.len() > 64
            || !seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: trimmed.to_owned(),
                reason: "JSON path segment must match [A-Za-z0-9_-]{1,64}",
            });
        }
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_native_json_path_queries_across_six_engines_and_blocks_path_injection() {
        let pg = JsonDocumentSqlCatalog::select_by_json_field_sql(
            SqlDialect::Postgres,
            "customer_profiles",
            "tenant_id",
            "payload_json",
            "preferences.currency",
            "acme",
            "EUR",
        )
        .unwrap();
        assert!(pg.sql.contains("#>>'{preferences,currency}'"), "{}", pg.sql);
        assert_eq!(pg.params.len(), 2);

        let mssql = JsonDocumentSqlCatalog::select_by_json_field_sql(
            SqlDialect::Mssql,
            "customer_profiles",
            "tenant_id",
            "payload_json",
            "tier",
            "acme",
            "gold",
        )
        .unwrap();
        assert!(
            mssql.sql.contains("JSON_VALUE([payload_json], N'$.tier')"),
            "{}",
            mssql.sql
        );

        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            assert!(!JsonDocumentSqlCatalog::json_column_type_sql(dialect).is_empty());
            let q = JsonDocumentSqlCatalog::select_by_json_field_sql(
                dialect,
                "events",
                "tenant_id",
                "payload_json",
                "meta.region",
                "acme",
                "eu-west",
            )
            .expect("valid json query");
            assert_eq!(q.params.len(), 2);
        }

        // Reject JSONPath / SQL injection attempts:
        assert!(JsonDocumentSqlCatalog::scalar_json_extract_expr(
            SqlDialect::MySql,
            "payload_json",
            "tier') OR 1=1--",
        )
        .is_err());
    }
}
