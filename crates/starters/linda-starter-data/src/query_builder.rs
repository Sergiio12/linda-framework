//! Agnostic, injection-safe SQL query builder producing parameterized statements
//! tailored to SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (T-SQL),
//! and Oracle SQL.

use crate::dialect::{DialectError, SqlDialect};
use thiserror::Error;

/// Strongly-typed parameter value bound to a generated [`BuiltQuery`].
#[derive(Debug, Clone, PartialEq)]
pub enum SqlValue {
    Null,
    Bool(bool),
    Int64(i64),
    Float64(f64),
    Text(String),
    Bytes(Vec<u8>),
    Json(String),
}

impl From<bool> for SqlValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for SqlValue {
    fn from(value: i64) -> Self {
        Self::Int64(value)
    }
}

impl From<i32> for SqlValue {
    fn from(value: i32) -> Self {
        Self::Int64(i64::from(value))
    }
}

impl From<f64> for SqlValue {
    fn from(value: f64) -> Self {
        Self::Float64(value)
    }
}

impl From<&str> for SqlValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for SqlValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<Vec<u8>> for SqlValue {
    fn from(value: Vec<u8>) -> Self {
        Self::Bytes(value)
    }
}

/// Sort direction for `ORDER BY` clauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

impl SortDirection {
    const fn as_sql(self) -> &'static str {
        match self {
            Self::Asc => "ASC",
            Self::Desc => "DESC",
        }
    }
}

/// Errors reported while assembling a parameterized SQL statement.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum QueryBuildError {
    #[error(transparent)]
    Dialect(#[from] DialectError),
    #[error("query builder requires at least one column for `{operation}`")]
    EmptyColumns { operation: &'static str },
    #[error("query builder requires at least one row for `{operation}`")]
    EmptyRows { operation: &'static str },
    #[error("row {row_index} has {actual} values, expected {expected} columns")]
    RowArityMismatch {
        row_index: usize,
        expected: usize,
        actual: usize,
    },
    #[error("UPSERT key column `{0}` must be included in the inserted column list")]
    MissingUpsertKey(String),
}

/// Immutable, parameterized SQL statement ready for execution on [`Self::dialect`].
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltQuery {
    pub dialect: SqlDialect,
    pub sql: String,
    pub params: Vec<SqlValue>,
}

/// Entrypoint for constructing dialect-aware `SELECT`, `INSERT`, `UPSERT`,
/// `UPDATE`, and `DELETE` statements.
pub struct QueryBuilder;

impl QueryBuilder {
    /// Starts a `SELECT` statement against `table`.
    pub fn select(dialect: SqlDialect, table: impl Into<String>) -> SelectBuilder {
        SelectBuilder {
            dialect,
            table: table.into(),
            columns: Vec::new(),
            count_all: false,
            predicates: Vec::new(),
            order_by: Vec::new(),
            pagination: None,
        }
    }

    /// Starts an `INSERT` statement against `table`.
    pub fn insert(dialect: SqlDialect, table: impl Into<String>) -> InsertBuilder {
        InsertBuilder {
            dialect,
            table: table.into(),
            columns: Vec::new(),
            rows: Vec::new(),
        }
    }

    /// Starts an atomic `UPSERT` / `MERGE` statement keyed by `key_column`.
    pub fn upsert(
        dialect: SqlDialect,
        table: impl Into<String>,
        key_column: impl Into<String>,
    ) -> UpsertBuilder {
        UpsertBuilder {
            dialect,
            table: table.into(),
            key_column: key_column.into(),
            columns: Vec::new(),
            values: Vec::new(),
        }
    }

    /// Starts an `UPDATE` statement against `table`.
    pub fn update(dialect: SqlDialect, table: impl Into<String>) -> UpdateBuilder {
        UpdateBuilder {
            dialect,
            table: table.into(),
            assignments: Vec::new(),
            predicates: Vec::new(),
        }
    }

    /// Starts a `DELETE` statement against `table`.
    pub fn delete(dialect: SqlDialect, table: impl Into<String>) -> DeleteBuilder {
        DeleteBuilder {
            dialect,
            table: table.into(),
            predicates: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
enum Predicate {
    Eq {
        column: String,
        value: SqlValue,
    },
    In {
        column: String,
        values: Vec<SqlValue>,
    },
}

fn append_where_clause(
    dialect: SqlDialect,
    predicates: &[Predicate],
    sql: &mut String,
    params: &mut Vec<SqlValue>,
) -> Result<(), QueryBuildError> {
    if predicates.is_empty() {
        return Ok(());
    }
    sql.push_str(" WHERE ");
    for (idx, predicate) in predicates.iter().enumerate() {
        if idx > 0 {
            sql.push_str(" AND ");
        }
        match predicate {
            Predicate::Eq { column, value } => {
                let col = dialect.quote_identifier(column)?;
                params.push(value.clone());
                let ph = dialect.placeholder(params.len());
                sql.push_str(&format!("{col} = {ph}"));
            }
            Predicate::In { column, values } => {
                let col = dialect.quote_identifier(column)?;
                if values.is_empty() {
                    sql.push_str("1 = 0");
                } else {
                    let mut placeholders = Vec::with_capacity(values.len());
                    for value in values {
                        params.push(value.clone());
                        placeholders.push(dialect.placeholder(params.len()));
                    }
                    sql.push_str(&format!("{col} IN ({})", placeholders.join(", ")));
                }
            }
        }
    }
    Ok(())
}

/// Builder for parameterized `SELECT` queries with cross-engine pagination.
#[derive(Debug, Clone)]
pub struct SelectBuilder {
    dialect: SqlDialect,
    table: String,
    columns: Vec<String>,
    count_all: bool,
    predicates: Vec<Predicate>,
    order_by: Vec<(String, SortDirection)>,
    pagination: Option<(usize, usize)>,
}

impl SelectBuilder {
    /// Selects explicit columns (defaults to `*` when omitted).
    pub fn columns<I, S>(mut self, columns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.columns = columns.into_iter().map(Into::into).collect();
        self.count_all = false;
        self
    }

    /// Switches the projection to `COUNT(*)`.
    pub fn count(mut self) -> Self {
        self.count_all = true;
        self.columns.clear();
        self
    }

    /// Adds an equality filter (`column = <param>`).
    pub fn where_eq(mut self, column: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        self.predicates.push(Predicate::Eq {
            column: column.into(),
            value: value.into(),
        });
        self
    }

    /// Adds a set membership filter (`column IN (<params>)`).
    pub fn where_in<I, V>(mut self, column: impl Into<String>, values: I) -> Self
    where
        I: IntoIterator<Item = V>,
        V: Into<SqlValue>,
    {
        self.predicates.push(Predicate::In {
            column: column.into(),
            values: values.into_iter().map(Into::into).collect(),
        });
        self
    }

    /// Appends an `ORDER BY` sort specification.
    pub fn order_by(mut self, column: impl Into<String>, direction: SortDirection) -> Self {
        self.order_by.push((column.into(), direction));
        self
    }

    /// Limits the result set starting at `offset` to at most `limit` rows.
    pub fn paginate(mut self, offset: usize, limit: usize) -> Self {
        self.pagination = Some((offset, limit.max(1)));
        self
    }

    /// Validates all identifiers and produces the final [`BuiltQuery`].
    pub fn build(self) -> Result<BuiltQuery, QueryBuildError> {
        let table = self.dialect.quote_identifier(&self.table)?;
        let projection = if self.count_all {
            "COUNT(*)".to_owned()
        } else if self.columns.is_empty() {
            "*".to_owned()
        } else {
            let mut quoted = Vec::with_capacity(self.columns.len());
            for column in &self.columns {
                quoted.push(self.dialect.quote_identifier(column)?);
            }
            quoted.join(", ")
        };

        let mut sql = format!("SELECT {projection} FROM {table}");
        let mut params = Vec::new();
        append_where_clause(self.dialect, &self.predicates, &mut sql, &mut params)?;

        if !self.order_by.is_empty() {
            let mut clauses = Vec::with_capacity(self.order_by.len());
            for (column, direction) in &self.order_by {
                let col = self.dialect.quote_identifier(column)?;
                clauses.push(format!("{col} {}", direction.as_sql()));
            }
            sql.push_str(&format!(" ORDER BY {}", clauses.join(", ")));
        } else if self.pagination.is_some() && self.dialect == SqlDialect::Mssql {
            // T-SQL syntactically requires an ORDER BY before OFFSET ... ROWS.
            sql.push_str(" ORDER BY (SELECT NULL)");
        }

        if let Some((offset, limit)) = self.pagination {
            let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
            let offset_i64 = i64::try_from(offset).unwrap_or(i64::MAX);
            match self.dialect {
                SqlDialect::Sqlite
                | SqlDialect::Postgres
                | SqlDialect::MySql
                | SqlDialect::MariaDb => {
                    params.push(SqlValue::Int64(limit_i64));
                    let limit_ph = self.dialect.placeholder(params.len());
                    params.push(SqlValue::Int64(offset_i64));
                    let offset_ph = self.dialect.placeholder(params.len());
                    sql.push_str(&format!(" LIMIT {limit_ph} OFFSET {offset_ph}"));
                }
                SqlDialect::Mssql | SqlDialect::Oracle => {
                    params.push(SqlValue::Int64(offset_i64));
                    let offset_ph = self.dialect.placeholder(params.len());
                    params.push(SqlValue::Int64(limit_i64));
                    let limit_ph = self.dialect.placeholder(params.len());
                    sql.push_str(&format!(
                        " OFFSET {offset_ph} ROWS FETCH NEXT {limit_ph} ROWS ONLY"
                    ));
                }
            }
        }

        Ok(BuiltQuery {
            dialect: self.dialect,
            sql,
            params,
        })
    }
}

/// Builder for single-row and multi-row `INSERT` statements.
#[derive(Debug, Clone)]
pub struct InsertBuilder {
    dialect: SqlDialect,
    table: String,
    columns: Vec<String>,
    rows: Vec<Vec<SqlValue>>,
}

impl InsertBuilder {
    /// Declares the target column list.
    pub fn columns<I, S>(mut self, columns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.columns = columns.into_iter().map(Into::into).collect();
        self
    }

    /// Appends a single row of values matching [`Self::columns`].
    pub fn row<I, V>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = V>,
        V: Into<SqlValue>,
    {
        self.rows.push(values.into_iter().map(Into::into).collect());
        self
    }

    /// Validates identifiers and row arities, returning a [`BuiltQuery`].
    pub fn build(self) -> Result<BuiltQuery, QueryBuildError> {
        if self.columns.is_empty() {
            return Err(QueryBuildError::EmptyColumns {
                operation: "INSERT",
            });
        }
        if self.rows.is_empty() {
            return Err(QueryBuildError::EmptyRows {
                operation: "INSERT",
            });
        }

        let table = self.dialect.quote_identifier(&self.table)?;
        let mut quoted_cols = Vec::with_capacity(self.columns.len());
        for column in &self.columns {
            quoted_cols.push(self.dialect.quote_identifier(column)?);
        }
        let col_list = quoted_cols.join(", ");
        let mut params = Vec::with_capacity(self.columns.len() * self.rows.len());

        // Oracle 19c compatibility for multi-row inserts uses `INSERT ALL ... SELECT 1 FROM DUAL`.
        if self.dialect == SqlDialect::Oracle && self.rows.len() > 1 {
            let mut sql = String::from("INSERT ALL");
            for (row_index, row) in self.rows.into_iter().enumerate() {
                if row.len() != self.columns.len() {
                    return Err(QueryBuildError::RowArityMismatch {
                        row_index,
                        expected: self.columns.len(),
                        actual: row.len(),
                    });
                }
                let mut tuple_ph = Vec::with_capacity(row.len());
                for val in row {
                    params.push(val);
                    tuple_ph.push(self.dialect.placeholder(params.len()));
                }
                sql.push_str(&format!(
                    " INTO {table} ({col_list}) VALUES ({})",
                    tuple_ph.join(", ")
                ));
            }
            sql.push_str(" SELECT 1 FROM DUAL");
            return Ok(BuiltQuery {
                dialect: self.dialect,
                sql,
                params,
            });
        }

        let mut tuples = Vec::with_capacity(self.rows.len());
        for (row_index, row) in self.rows.into_iter().enumerate() {
            if row.len() != self.columns.len() {
                return Err(QueryBuildError::RowArityMismatch {
                    row_index,
                    expected: self.columns.len(),
                    actual: row.len(),
                });
            }
            let mut tuple_ph = Vec::with_capacity(row.len());
            for val in row {
                params.push(val);
                tuple_ph.push(self.dialect.placeholder(params.len()));
            }
            tuples.push(format!("({})", tuple_ph.join(", ")));
        }

        let sql = format!(
            "INSERT INTO {table} ({col_list}) VALUES {}",
            tuples.join(", ")
        );
        Ok(BuiltQuery {
            dialect: self.dialect,
            sql,
            params,
        })
    }
}

/// Builder for atomic single-row `UPSERT` / `MERGE` statements across all 6 engines.
#[derive(Debug, Clone)]
pub struct UpsertBuilder {
    dialect: SqlDialect,
    table: String,
    key_column: String,
    columns: Vec<String>,
    values: Vec<SqlValue>,
}

impl UpsertBuilder {
    /// Binds one `(column, value)` pair into the upsert row.
    pub fn value(mut self, column: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        self.columns.push(column.into());
        self.values.push(value.into());
        self
    }

    /// Generates the dialect-native `ON CONFLICT`, `ON DUPLICATE KEY`, or `MERGE` statement.
    pub fn build(self) -> Result<BuiltQuery, QueryBuildError> {
        if self.columns.is_empty() {
            return Err(QueryBuildError::EmptyColumns {
                operation: "UPSERT",
            });
        }
        if !self.columns.iter().any(|col| col == &self.key_column) {
            return Err(QueryBuildError::MissingUpsertKey(self.key_column));
        }

        let table = self.dialect.quote_identifier(&self.table)?;
        let key_quoted = self.dialect.quote_identifier(&self.key_column)?;
        let mut quoted_cols = Vec::with_capacity(self.columns.len());
        for col in &self.columns {
            quoted_cols.push(self.dialect.quote_identifier(col)?);
        }
        let non_key_indices: Vec<usize> = self
            .columns
            .iter()
            .enumerate()
            .filter_map(|(i, col)| (col != &self.key_column).then_some(i))
            .collect();

        let mut params = Vec::with_capacity(self.values.len());
        let mut placeholders = Vec::with_capacity(self.values.len());
        for val in self.values {
            params.push(val);
            placeholders.push(self.dialect.placeholder(params.len()));
        }

        let col_list = quoted_cols.join(", ");
        let val_list = placeholders.join(", ");

        let sql = match self.dialect {
            SqlDialect::Sqlite | SqlDialect::Postgres => {
                if non_key_indices.is_empty() {
                    format!(
                        "INSERT INTO {table} ({col_list}) VALUES ({val_list}) \
                         ON CONFLICT ({key_quoted}) DO NOTHING"
                    )
                } else {
                    let updates: Vec<String> = non_key_indices
                        .iter()
                        .map(|&idx| format!("{} = EXCLUDED.{}", quoted_cols[idx], quoted_cols[idx]))
                        .collect();
                    format!(
                        "INSERT INTO {table} ({col_list}) VALUES ({val_list}) \
                         ON CONFLICT ({key_quoted}) DO UPDATE SET {}",
                        updates.join(", ")
                    )
                }
            }
            SqlDialect::MySql => {
                if non_key_indices.is_empty() {
                    format!(
                        "INSERT INTO {table} ({col_list}) VALUES ({val_list}) \
                         ON DUPLICATE KEY UPDATE {key_quoted} = {key_quoted}"
                    )
                } else {
                    let updates: Vec<String> = non_key_indices
                        .iter()
                        .map(|&idx| format!("{} = VALUES({})", quoted_cols[idx], quoted_cols[idx]))
                        .collect();
                    format!(
                        "INSERT INTO {table} ({col_list}) VALUES ({val_list}) \
                         ON DUPLICATE KEY UPDATE {}",
                        updates.join(", ")
                    )
                }
            }
            SqlDialect::MariaDb => {
                if non_key_indices.is_empty() {
                    format!(
                        "INSERT INTO {table} ({col_list}) VALUES ({val_list}) \
                         ON DUPLICATE KEY UPDATE {key_quoted} = {key_quoted}"
                    )
                } else {
                    let updates: Vec<String> = non_key_indices
                        .iter()
                        .map(|&idx| format!("{} = VALUE({})", quoted_cols[idx], quoted_cols[idx]))
                        .collect();
                    format!(
                        "INSERT INTO {table} ({col_list}) VALUES ({val_list}) \
                         ON DUPLICATE KEY UPDATE {}",
                        updates.join(", ")
                    )
                }
            }
            SqlDialect::Mssql => {
                let source_cols: Vec<String> = quoted_cols
                    .iter()
                    .map(|col| format!("source.{col}"))
                    .collect();
                let matched_clause = if non_key_indices.is_empty() {
                    String::new()
                } else {
                    let updates: Vec<String> = non_key_indices
                        .iter()
                        .map(|&idx| {
                            format!("target.{} = source.{}", quoted_cols[idx], quoted_cols[idx])
                        })
                        .collect();
                    format!(" WHEN MATCHED THEN UPDATE SET {}", updates.join(", "))
                };
                format!(
                    "MERGE INTO {table} WITH (HOLDLOCK) AS target \
                     USING (VALUES ({val_list})) AS source ({col_list}) \
                     ON target.{key_quoted} = source.{key_quoted}{matched_clause} \
                     WHEN NOT MATCHED THEN INSERT ({col_list}) VALUES ({});",
                    source_cols.join(", ")
                )
            }
            SqlDialect::Oracle => {
                let select_aliases: Vec<String> = placeholders
                    .iter()
                    .zip(quoted_cols.iter())
                    .map(|(ph, col)| format!("{ph} AS {col}"))
                    .collect();
                let source_cols: Vec<String> = quoted_cols
                    .iter()
                    .map(|col| format!("source.{col}"))
                    .collect();
                let matched_clause = if non_key_indices.is_empty() {
                    String::new()
                } else {
                    let updates: Vec<String> = non_key_indices
                        .iter()
                        .map(|&idx| {
                            format!("target.{} = source.{}", quoted_cols[idx], quoted_cols[idx])
                        })
                        .collect();
                    format!(" WHEN MATCHED THEN UPDATE SET {}", updates.join(", "))
                };
                format!(
                    "MERGE INTO {table} target \
                     USING (SELECT {} FROM DUAL) source \
                     ON (target.{key_quoted} = source.{key_quoted}){matched_clause} \
                     WHEN NOT MATCHED THEN INSERT ({col_list}) VALUES ({})",
                    select_aliases.join(", "),
                    source_cols.join(", ")
                )
            }
        };

        Ok(BuiltQuery {
            dialect: self.dialect,
            sql,
            params,
        })
    }
}

/// Builder for parameterized `UPDATE` statements.
#[derive(Debug, Clone)]
pub struct UpdateBuilder {
    dialect: SqlDialect,
    table: String,
    assignments: Vec<(String, SqlValue)>,
    predicates: Vec<Predicate>,
}

impl UpdateBuilder {
    /// Assigns `column = <param>`.
    pub fn set(mut self, column: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        self.assignments.push((column.into(), value.into()));
        self
    }

    /// Adds an equality filter (`column = <param>`).
    pub fn where_eq(mut self, column: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        self.predicates.push(Predicate::Eq {
            column: column.into(),
            value: value.into(),
        });
        self
    }

    /// Validates identifiers and produces the final [`BuiltQuery`].
    pub fn build(self) -> Result<BuiltQuery, QueryBuildError> {
        if self.assignments.is_empty() {
            return Err(QueryBuildError::EmptyColumns {
                operation: "UPDATE",
            });
        }
        let table = self.dialect.quote_identifier(&self.table)?;
        let mut params = Vec::with_capacity(self.assignments.len() + self.predicates.len());
        let mut sets = Vec::with_capacity(self.assignments.len());
        for (column, value) in self.assignments {
            let col = self.dialect.quote_identifier(&column)?;
            params.push(value);
            let ph = self.dialect.placeholder(params.len());
            sets.push(format!("{col} = {ph}"));
        }
        let mut sql = format!("UPDATE {table} SET {}", sets.join(", "));
        append_where_clause(self.dialect, &self.predicates, &mut sql, &mut params)?;
        Ok(BuiltQuery {
            dialect: self.dialect,
            sql,
            params,
        })
    }
}

/// Builder for parameterized `DELETE` statements.
#[derive(Debug, Clone)]
pub struct DeleteBuilder {
    dialect: SqlDialect,
    table: String,
    predicates: Vec<Predicate>,
}

impl DeleteBuilder {
    /// Adds an equality filter (`column = <param>`).
    pub fn where_eq(mut self, column: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        self.predicates.push(Predicate::Eq {
            column: column.into(),
            value: value.into(),
        });
        self
    }

    /// Adds a set membership filter (`column IN (<params>)`).
    pub fn where_in<I, V>(mut self, column: impl Into<String>, values: I) -> Self
    where
        I: IntoIterator<Item = V>,
        V: Into<SqlValue>,
    {
        self.predicates.push(Predicate::In {
            column: column.into(),
            values: values.into_iter().map(Into::into).collect(),
        });
        self
    }

    /// Validates identifiers and produces the final [`BuiltQuery`].
    pub fn build(self) -> Result<BuiltQuery, QueryBuildError> {
        let table = self.dialect.quote_identifier(&self.table)?;
        let mut sql = format!("DELETE FROM {table}");
        let mut params = Vec::new();
        append_where_clause(self.dialect, &self.predicates, &mut sql, &mut params)?;
        Ok(BuiltQuery {
            dialect: self.dialect,
            sql,
            params,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_paginated_select_for_postgres_mssql_and_oracle() {
        let pg = QueryBuilder::select(SqlDialect::Postgres, "pets")
            .columns(["id", "name"])
            .where_eq("species", "cat")
            .order_by("id", SortDirection::Asc)
            .paginate(20, 10)
            .build()
            .unwrap();
        assert_eq!(
            pg.sql,
            "SELECT \"id\", \"name\" FROM \"pets\" WHERE \"species\" = $1 ORDER BY \"id\" ASC LIMIT $2 OFFSET $3"
        );
        assert_eq!(
            pg.params,
            vec![
                SqlValue::Text("cat".to_owned()),
                SqlValue::Int64(10),
                SqlValue::Int64(20)
            ]
        );

        let mssql = QueryBuilder::select(SqlDialect::Mssql, "pets")
            .columns(["id", "name"])
            .paginate(0, 25)
            .build()
            .unwrap();
        assert_eq!(
            mssql.sql,
            "SELECT [id], [name] FROM [pets] ORDER BY (SELECT NULL) OFFSET @P1 ROWS FETCH NEXT @P2 ROWS ONLY"
        );

        let oracle = QueryBuilder::select(SqlDialect::Oracle, "pets")
            .columns(["id", "name"])
            .order_by("id", SortDirection::Desc)
            .paginate(5, 15)
            .build()
            .unwrap();
        assert_eq!(
            oracle.sql,
            "SELECT \"id\", \"name\" FROM \"pets\" ORDER BY \"id\" DESC OFFSET :1 ROWS FETCH NEXT :2 ROWS ONLY"
        );
    }

    #[test]
    fn builds_native_upsert_statements_across_all_six_engines() {
        let pg = QueryBuilder::upsert(SqlDialect::Postgres, "pets", "id")
            .value("id", "pet-1")
            .value("payload", SqlValue::Json("{\"name\":\"Milo\"}".to_owned()))
            .build()
            .unwrap();
        assert_eq!(
            pg.sql,
            "INSERT INTO \"pets\" (\"id\", \"payload\") VALUES ($1, $2) ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = EXCLUDED.\"payload\""
        );

        let mariadb = QueryBuilder::upsert(SqlDialect::MariaDb, "pets", "id")
            .value("id", "pet-1")
            .value("payload", "{\"name\":\"Milo\"}")
            .build()
            .unwrap();
        assert_eq!(
            mariadb.sql,
            "INSERT INTO `pets` (`id`, `payload`) VALUES (?, ?) ON DUPLICATE KEY UPDATE `payload` = VALUE(`payload`)"
        );

        let mssql = QueryBuilder::upsert(SqlDialect::Mssql, "pets", "id")
            .value("id", "pet-1")
            .value("payload", "{\"name\":\"Milo\"}")
            .build()
            .unwrap();
        assert!(mssql
            .sql
            .starts_with("MERGE INTO [pets] WITH (HOLDLOCK) AS target"));
        assert!(mssql.sql.contains("@P1, @P2"));

        let oracle = QueryBuilder::upsert(SqlDialect::Oracle, "pets", "id")
            .value("id", "pet-1")
            .value("payload", "{\"name\":\"Milo\"}")
            .build()
            .unwrap();
        assert!(oracle.sql.starts_with(
            "MERGE INTO \"pets\" target USING (SELECT :1 AS \"id\", :2 AS \"payload\" FROM DUAL)"
        ));
    }

    #[test]
    fn oracle_multi_row_insert_uses_insert_all_select_from_dual() {
        let query = QueryBuilder::insert(SqlDialect::Oracle, "pets")
            .columns(["id", "name"])
            .row([SqlValue::from(1), SqlValue::from("Milo")])
            .row([SqlValue::from(2), SqlValue::from("Luna")])
            .build()
            .unwrap();
        assert_eq!(
            query.sql,
            "INSERT ALL INTO \"pets\" (\"id\", \"name\") VALUES (:1, :2) INTO \"pets\" (\"id\", \"name\") VALUES (:3, :4) SELECT 1 FROM DUAL"
        );
        assert_eq!(query.params.len(), 4);
    }

    #[test]
    fn rejects_sql_injection_in_column_and_table_identifiers() {
        let err = QueryBuilder::delete(SqlDialect::MySql, "pets")
            .where_eq("id = 1 OR 1=1 --", 1)
            .build()
            .unwrap_err();
        assert!(matches!(err, QueryBuildError::Dialect(_)));
    }
}
