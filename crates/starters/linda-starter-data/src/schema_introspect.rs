//! Cross-engine live schema, column metadata, and server version introspection
//! SQL catalog across all 6 engines (`linda_starter_data::schema_introspect`).
//!
//! Enables DBeaver companions, schema-drift auditors, and operational health
//! endpoints to inspect live catalog metadata across `SQLite`, `PostgreSQL`,
//! `MySQL`, `MariaDB`, `MSSQL`, and `Oracle` without coupling to an ORM.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// 6-engine SQL catalog for live database version, table, and column introspection.
pub struct SchemaIntrospectionCatalog;

impl SchemaIntrospectionCatalog {
    /// Returns a zero-parameter query yielding the database server version banner.
    #[must_use]
    pub fn server_version_query(dialect: SqlDialect) -> BuiltQuery {
        let sql = match dialect {
            SqlDialect::Sqlite => "SELECT sqlite_version() AS server_version".to_owned(),
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                "SELECT version() AS server_version".to_owned()
            }
            SqlDialect::Mssql => "SELECT @@VERSION AS server_version".to_owned(),
            SqlDialect::Oracle => {
                "SELECT banner AS server_version FROM v$version WHERE ROWNUM = 1".to_owned()
            }
        };
        BuiltQuery {
            dialect,
            sql,
            params: Vec::new(),
        }
    }

    /// Builds a parameterized query listing user base tables in `schema_or_owner`
    /// (ignored on SQLite, where `sqlite_master` holds the database's tables).
    pub fn list_tables_query(dialect: SqlDialect, schema_or_owner: &str) -> BuiltQuery {
        match dialect {
            SqlDialect::Sqlite => BuiltQuery {
                dialect,
                sql: "SELECT name AS table_name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name ASC".to_owned(),
                params: Vec::new(),
            },
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb | SqlDialect::Mssql => {
                let p1 = dialect.placeholder(1);
                BuiltQuery {
                    dialect,
                    sql: format!(
                        "SELECT table_name FROM information_schema.tables WHERE table_schema = {p1} AND table_type = 'BASE TABLE' ORDER BY table_name ASC"
                    ),
                    params: vec![SqlValue::from(schema_or_owner)],
                }
            }
            SqlDialect::Oracle => {
                let p1 = dialect.placeholder(1);
                BuiltQuery {
                    dialect,
                    sql: format!(
                        "SELECT table_name FROM all_tables WHERE owner = UPPER({p1}) ORDER BY table_name ASC"
                    ),
                    params: vec![SqlValue::from(schema_or_owner)],
                }
            }
        }
    }

    /// Builds a parameterized (or identifier-validated on SQLite `PRAGMA`) query
    /// returning ordered column metadata `(column_name, data_type)` for `table_name`.
    pub fn list_columns_query(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<BuiltQuery, DialectError> {
        // Validate identifier across all engines first to block injection on SQLite PRAGMA too
        let q_table = dialect.quote_identifier(table_name)?;
        match dialect {
            SqlDialect::Sqlite => Ok(BuiltQuery {
                dialect,
                sql: format!("PRAGMA table_info({q_table})"),
                params: Vec::new(),
            }),
            SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb | SqlDialect::Mssql => {
                let p1 = dialect.placeholder(1);
                Ok(BuiltQuery {
                    dialect,
                    sql: format!(
                        "SELECT column_name, data_type, is_nullable FROM information_schema.columns WHERE table_name = {p1} ORDER BY ordinal_position ASC"
                    ),
                    params: vec![SqlValue::from(table_name)],
                })
            }
            SqlDialect::Oracle => {
                let p1 = dialect.placeholder(1);
                Ok(BuiltQuery {
                    dialect,
                    sql: format!(
                        "SELECT column_name, data_type, nullable AS is_nullable FROM all_tab_columns WHERE table_name = UPPER({p1}) ORDER BY column_id ASC"
                    ),
                    params: vec![SqlValue::from(table_name)],
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_introspection_queries_cover_all_six_engines_and_guard_sqlite_pragma() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ver = SchemaIntrospectionCatalog::server_version_query(dialect);
            assert!(ver.sql.contains("server_version"));

            let tables = SchemaIntrospectionCatalog::list_tables_query(dialect, "public");
            if dialect == SqlDialect::Sqlite {
                assert!(tables.params.is_empty());
            } else {
                assert_eq!(tables.params.len(), 1);
            }

            let cols = SchemaIntrospectionCatalog::list_columns_query(dialect, "owners")
                .expect("valid table");
            assert!(!cols.sql.is_empty());

            // SQL injection attempt in table_name must fail identifier validation even on SQLite PRAGMA
            assert!(SchemaIntrospectionCatalog::list_columns_query(
                dialect,
                "owners); DROP TABLE x;--"
            )
            .is_err());
        }
    }
}
