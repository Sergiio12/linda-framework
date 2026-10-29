//! Engine-agnostic column-mapped relational record contract, SQL statement planner,
//! and pluggable wire-driver port across all 6 supported SQL dialects (`PostgreSQL`,
//! `MySQL`, `MariaDB`, `MSSQL`, `Oracle`, and `SQLite`).
//!
//! Complements [`SqliteRecord`](crate::SqliteRecord) and the JSON repositories by
//! enabling strongly-typed column mapping (`RelationalRecordContract`) with
//! lexical identifier validation, native dialect `UPSERT`/`MERGE` generation,
//! dialect pagination (`LIMIT/OFFSET` vs T-SQL/Oracle `OFFSET ... FETCH NEXT`),
//! real `sqlx` execution for PostgreSQL/MySQL/MariaDB (`PostgresRelationalRepository`,
//! `MySqlRelationalRepository`, `MariaDbRelationalRepository`), and a wire-driver
//! port (`AsyncSqlWireDriver` / `SyncSqlWireDriver`) for MSSQL (`tiberius`) and
//! Oracle (`oracle`/`sibyl`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SortDirection, SqlValue};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};
use thiserror::Error;

/// Canonical SQL column scalar type used for binary-safe wire decoding and DDL generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlColumnKind {
    Int64,
    Float64,
    Bool,
    Text,
    Bytes,
}

impl SqlColumnKind {
    /// Native SQL column type declaration for the target [`SqlDialect`].
    pub const fn ddl_type(self, dialect: SqlDialect, is_primary_key: bool) -> &'static str {
        match (self, dialect, is_primary_key) {
            (Self::Int64, SqlDialect::Oracle, _) => "NUMBER(19)",
            (Self::Int64, _, _) => "BIGINT",
            (Self::Float64, SqlDialect::Oracle, _) => "BINARY_DOUBLE",
            (Self::Float64, SqlDialect::Mssql, _) => "FLOAT(53)",
            (Self::Float64, _, _) => "DOUBLE PRECISION",
            (Self::Bool, SqlDialect::Mssql, _) => "BIT",
            (Self::Bool, SqlDialect::Oracle, _) => "NUMBER(1)",
            (Self::Bool, SqlDialect::Sqlite, _) => "INTEGER",
            (Self::Bool, _, _) => "BOOLEAN",
            (Self::Text, SqlDialect::MySql | SqlDialect::MariaDb, true) => "VARCHAR(255)",
            (Self::Text, SqlDialect::Mssql, true) => "NVARCHAR(255)",
            (Self::Text, SqlDialect::Mssql, false) => "NVARCHAR(MAX)",
            (Self::Text, SqlDialect::Oracle, true) => "VARCHAR2(255 CHAR)",
            (Self::Text, SqlDialect::Oracle, false) => "VARCHAR2(4000 CHAR)",
            (Self::Text, _, _) => "TEXT",
            (Self::Bytes, SqlDialect::Postgres, _) => "BYTEA",
            (Self::Bytes, SqlDialect::Mssql, _) => "VARBINARY(MAX)",
            (Self::Bytes, SqlDialect::Oracle, _) => "RAW(2000)",
            (Self::Bytes, _, _) => "BLOB",
        }
    }
}

/// Metadata for one non-primary-key relational column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelationalColumn {
    pub name: &'static str,
    pub kind: SqlColumnKind,
    pub nullable: bool,
}

impl RelationalColumn {
    /// Declares a required (`NOT NULL`) column.
    pub const fn required(name: &'static str, kind: SqlColumnKind) -> Self {
        Self {
            name,
            kind,
            nullable: false,
        }
    }

    /// Declares a nullable (`NULL`) column.
    pub const fn nullable(name: &'static str, kind: SqlColumnKind) -> Self {
        Self {
            name,
            kind,
            nullable: true,
        }
    }
}

/// Errors raised when decoding a [`RelationalRow`] into a domain/persistence struct.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RelationalDecodeError {
    #[error("missing required relational column `{0}`")]
    MissingColumn(String),
    #[error("unexpected NULL in non-nullable relational column `{0}`")]
    UnexpectedNull(String),
    #[error("type mismatch in relational column `{column}`: expected {expected}, found {actual}")]
    TypeMismatch {
        column: String,
        expected: &'static str,
        actual: &'static str,
    },
    #[error("invalid domain invariant in relational column `{column}`: {reason}")]
    InvalidValue { column: String, reason: String },
}

/// Engine-agnostic decoded SQL row mapping column names to [`SqlValue`]s.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RelationalRow {
    columns: BTreeMap<String, SqlValue>,
}

impl RelationalRow {
    /// Creates an empty row.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a named column value.
    pub fn insert(&mut self, column: impl Into<String>, value: impl Into<SqlValue>) {
        self.columns.insert(column.into(), value.into());
    }

    /// Builder helper inserting a named column value.
    pub fn with_column(mut self, column: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        self.insert(column, value);
        self
    }

    /// Raw lookup by column name.
    pub fn get_raw(&self, column: &str) -> Option<&SqlValue> {
        self.columns.get(column)
    }

    /// Extracts a required `i64` column.
    pub fn try_get_i64(&self, column: &str) -> Result<i64, RelationalDecodeError> {
        match self.columns.get(column) {
            None => Err(RelationalDecodeError::MissingColumn(column.to_owned())),
            Some(SqlValue::Null) => Err(RelationalDecodeError::UnexpectedNull(column.to_owned())),
            Some(SqlValue::Int64(v)) => Ok(*v),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Int64",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts an optional `i64` column.
    pub fn try_get_opt_i64(&self, column: &str) -> Result<Option<i64>, RelationalDecodeError> {
        match self.columns.get(column) {
            None | Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Int64(v)) => Ok(Some(*v)),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Option<Int64>",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts a required `f64` column.
    pub fn try_get_f64(&self, column: &str) -> Result<f64, RelationalDecodeError> {
        match self.columns.get(column) {
            None => Err(RelationalDecodeError::MissingColumn(column.to_owned())),
            Some(SqlValue::Null) => Err(RelationalDecodeError::UnexpectedNull(column.to_owned())),
            Some(SqlValue::Float64(v)) => Ok(*v),
            Some(SqlValue::Int64(v)) => Ok(*v as f64),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Float64",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts an optional `f64` column.
    pub fn try_get_opt_f64(&self, column: &str) -> Result<Option<f64>, RelationalDecodeError> {
        match self.columns.get(column) {
            None | Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Float64(v)) => Ok(Some(*v)),
            Some(SqlValue::Int64(v)) => Ok(Some(*v as f64)),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Option<Float64>",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts a required `bool` column (accepts `Bool` and `0`/`1` integers from SQLite/Oracle/MSSQL).
    pub fn try_get_bool(&self, column: &str) -> Result<bool, RelationalDecodeError> {
        match self.columns.get(column) {
            None => Err(RelationalDecodeError::MissingColumn(column.to_owned())),
            Some(SqlValue::Null) => Err(RelationalDecodeError::UnexpectedNull(column.to_owned())),
            Some(SqlValue::Bool(b)) => Ok(*b),
            Some(SqlValue::Int64(n)) => Ok(*n != 0),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Bool",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts an optional `bool` column.
    pub fn try_get_opt_bool(&self, column: &str) -> Result<Option<bool>, RelationalDecodeError> {
        match self.columns.get(column) {
            None | Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Bool(b)) => Ok(Some(*b)),
            Some(SqlValue::Int64(n)) => Ok(Some(*n != 0)),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Option<Bool>",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts a required `String` column.
    pub fn try_get_string(&self, column: &str) -> Result<String, RelationalDecodeError> {
        match self.columns.get(column) {
            None => Err(RelationalDecodeError::MissingColumn(column.to_owned())),
            Some(SqlValue::Null) => Err(RelationalDecodeError::UnexpectedNull(column.to_owned())),
            Some(SqlValue::Text(s) | SqlValue::Json(s)) => Ok(s.clone()),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Text",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts an optional `String` column.
    pub fn try_get_opt_string(
        &self,
        column: &str,
    ) -> Result<Option<String>, RelationalDecodeError> {
        match self.columns.get(column) {
            None | Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Text(s) | SqlValue::Json(s)) => Ok(Some(s.clone())),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Option<Text>",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts a required `Vec<u8>` binary column.
    pub fn try_get_bytes(&self, column: &str) -> Result<Vec<u8>, RelationalDecodeError> {
        match self.columns.get(column) {
            None => Err(RelationalDecodeError::MissingColumn(column.to_owned())),
            Some(SqlValue::Null) => Err(RelationalDecodeError::UnexpectedNull(column.to_owned())),
            Some(SqlValue::Bytes(b)) => Ok(b.clone()),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Bytes",
                actual: value_kind_name(other),
            }),
        }
    }

    /// Extracts an optional `Vec<u8>` binary column.
    pub fn try_get_opt_bytes(
        &self,
        column: &str,
    ) -> Result<Option<Vec<u8>>, RelationalDecodeError> {
        match self.columns.get(column) {
            None | Some(SqlValue::Null) => Ok(None),
            Some(SqlValue::Bytes(b)) => Ok(Some(b.clone())),
            Some(other) => Err(RelationalDecodeError::TypeMismatch {
                column: column.to_owned(),
                expected: "Option<Bytes>",
                actual: value_kind_name(other),
            }),
        }
    }
}

const fn value_kind_name(value: &SqlValue) -> &'static str {
    match value {
        SqlValue::Null => "Null",
        SqlValue::Bool(_) => "Bool",
        SqlValue::Int64(_) => "Int64",
        SqlValue::Float64(_) => "Float64",
        SqlValue::Text(_) => "Text",
        SqlValue::Bytes(_) => "Bytes",
        SqlValue::Json(_) => "Json",
    }
}

/// Engine-agnostic relational mapping contract across PostgreSQL, MySQL, MariaDB,
/// Microsoft SQL Server, Oracle Database, and SQLite.
pub trait RelationalRecordContract: Send + Sync + Sized + 'static {
    /// Unquoted SQL table name (validated per target [`SqlDialect`]).
    const TABLE_NAME: &'static str;
    /// Primary key column name (`"id"` by default).
    const ID_COLUMN: &'static str = "id";
    /// Scalar SQL type of [`Self::ID_COLUMN`].
    const ID_KIND: SqlColumnKind = SqlColumnKind::Int64;
    /// Ordered list of non-primary-key columns matching [`Self::relational_values`].
    const COLUMNS: &'static [RelationalColumn];

    /// Primary key encoded as a [`SqlValue`].
    fn record_id_sql(&self) -> SqlValue;

    /// Non-primary-key column values in the exact order of [`Self::COLUMNS`].
    fn relational_values(&self) -> Vec<SqlValue>;

    /// Reconstructs the record from a decoded [`RelationalRow`].
    fn from_relational_row(row: &RelationalRow) -> Result<Self, RelationalDecodeError>;
}

/// Dialect-aware SQL statement planner for any [`RelationalRecordContract`].
#[derive(Debug, Clone, Copy)]
pub struct RelationalPlanner<R: RelationalRecordContract> {
    dialect: SqlDialect,
    _marker: PhantomData<fn() -> R>,
}

impl<R: RelationalRecordContract> RelationalPlanner<R> {
    /// Creates and validates a planner for `dialect`, checking table and column identifiers.
    pub fn new(dialect: SqlDialect) -> Result<Self, DialectError> {
        dialect.validate_identifier(R::TABLE_NAME)?;
        dialect.validate_identifier(R::ID_COLUMN)?;
        for col in R::COLUMNS {
            dialect.validate_identifier(col.name)?;
        }
        Ok(Self {
            dialect,
            _marker: PhantomData,
        })
    }

    /// Target [`SqlDialect`].
    pub const fn dialect(&self) -> SqlDialect {
        self.dialect
    }

    /// Generates a portable `CREATE TABLE` statement for migrations or test bootstrapping.
    pub fn create_table_ddl(&self) -> Result<String, DialectError> {
        let table = self.dialect.quote_identifier(R::TABLE_NAME)?;
        let id_col = self.dialect.quote_identifier(R::ID_COLUMN)?;
        let id_ty = R::ID_KIND.ddl_type(self.dialect, true);

        let mut cols = Vec::with_capacity(1 + R::COLUMNS.len());
        cols.push(format!("{id_col} {id_ty} PRIMARY KEY"));
        for col in R::COLUMNS {
            let quoted = self.dialect.quote_identifier(col.name)?;
            let ty = col.kind.ddl_type(self.dialect, false);
            let nullability = if col.nullable { "NULL" } else { "NOT NULL" };
            cols.push(format!("{quoted} {ty} {nullability}"));
        }

        let body = cols.join(", ");
        Ok(match self.dialect {
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{}', N'U') IS NULL CREATE TABLE {table} ({body});",
                R::TABLE_NAME
            ),
            SqlDialect::Oracle => format!("CREATE TABLE {table} ({body})"),
            _ => format!("CREATE TABLE IF NOT EXISTS {table} ({body})"),
        })
    }

    /// Ordered list of `(column_name, SqlColumnKind)` starting with `ID_COLUMN`.
    pub fn all_column_specs(&self) -> Vec<(&'static str, SqlColumnKind)> {
        let mut out = Vec::with_capacity(1 + R::COLUMNS.len());
        out.push((R::ID_COLUMN, R::ID_KIND));
        for col in R::COLUMNS {
            out.push((col.name, col.kind));
        }
        out
    }

    fn all_column_names() -> Vec<&'static str> {
        let mut cols = Vec::with_capacity(1 + R::COLUMNS.len());
        cols.push(R::ID_COLUMN);
        for c in R::COLUMNS {
            cols.push(c.name);
        }
        cols
    }

    /// `SELECT <id, cols...> FROM <table> WHERE <id> = <p1>`
    pub fn plan_find_by_id(&self, id: SqlValue) -> Result<BuiltQuery, QueryBuildError> {
        let cols = Self::all_column_names();
        QueryBuilder::select(self.dialect, R::TABLE_NAME)
            .columns(cols)
            .where_eq(R::ID_COLUMN, id)
            .build()
    }

    /// `SELECT <id> FROM <table> WHERE <id> = <p1>`
    pub fn plan_exists_by_id(&self, id: SqlValue) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::select(self.dialect, R::TABLE_NAME)
            .columns([R::ID_COLUMN])
            .where_eq(R::ID_COLUMN, id)
            .order_by(R::ID_COLUMN, SortDirection::Asc)
            .paginate(0, 1)
            .build()
    }

    /// `SELECT <id, cols...> FROM <table> ORDER BY <id> ASC`
    pub fn plan_find_all(&self) -> Result<BuiltQuery, QueryBuildError> {
        let cols = Self::all_column_names();
        QueryBuilder::select(self.dialect, R::TABLE_NAME)
            .columns(cols)
            .order_by(R::ID_COLUMN, SortDirection::Asc)
            .build()
    }

    /// Paginated `SELECT` using `LIMIT/OFFSET` or T-SQL/Oracle `OFFSET ... FETCH NEXT`.
    pub fn plan_find_page(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let cols = Self::all_column_names();
        QueryBuilder::select(self.dialect, R::TABLE_NAME)
            .columns(cols)
            .order_by(R::ID_COLUMN, SortDirection::Asc)
            .paginate(offset, limit)
            .build()
    }

    /// `SELECT COUNT(*) AS total_count FROM <table>`
    pub fn plan_count(&self) -> Result<String, DialectError> {
        let table = self.dialect.quote_identifier(R::TABLE_NAME)?;
        Ok(format!("SELECT COUNT(*) AS total_count FROM {table}"))
    }

    /// Native dialect `UPSERT` / `MERGE` statement for `record`.
    pub fn plan_upsert(&self, record: &R) -> Result<BuiltQuery, QueryBuildError> {
        let mut builder = QueryBuilder::upsert(self.dialect, R::TABLE_NAME, R::ID_COLUMN)
            .value(R::ID_COLUMN, record.record_id_sql());
        for (col, val) in R::COLUMNS.iter().zip(record.relational_values()) {
            builder = builder.value(col.name, val);
        }
        builder.build()
    }

    /// `DELETE FROM <table> WHERE <id> = <p1>`
    pub fn plan_delete_by_id(&self, id: SqlValue) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::delete(self.dialect, R::TABLE_NAME)
            .where_eq(R::ID_COLUMN, id)
            .build()
    }
}

/// Synchronous wire-driver execution port for external drivers (e.g. `oracle` ODPI-C
/// blocking pools, ODBC, or deterministic offline wire-protocol tests).
pub trait SyncSqlWireDriver: Send + Sync {
    /// Executes a `SELECT` query and returns decoded [`RelationalRow`]s.
    fn query_rows(&self, query: &BuiltQuery) -> Result<Vec<RelationalRow>, String>;

    /// Executes a `DML` statement (`INSERT`/`UPSERT`/`MERGE`/`DELETE`), returning affected rows.
    fn execute(&self, query: &BuiltQuery) -> Result<u64, String>;
}

/// Deterministic wire-driver recorder that validates generated dialect SQL statements
/// and stores relational rows in memory for testing MSSQL, Oracle, and offline suites.
#[derive(Clone, Default)]
pub struct RecordingWireDriver {
    rows: Arc<Mutex<BTreeMap<String, RelationalRow>>>,
    executed_sql: Arc<Mutex<Vec<String>>>,
}

impl RecordingWireDriver {
    /// Creates an empty recording wire driver.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns every SQL statement dispatched through this driver in order.
    pub fn executed_statements(&self) -> Vec<String> {
        self.executed_sql
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Upserts a [`RelationalRecordContract`] through its [`RelationalPlanner`], recording the dialect SQL.
    pub fn save_with_planner<R: RelationalRecordContract>(
        &self,
        planner: &RelationalPlanner<R>,
        record: &R,
    ) -> Result<(), String> {
        let query = planner.plan_upsert(record).map_err(|e| e.to_string())?;
        self.executed_sql
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(query.sql.clone());

        let mut row = RelationalRow::new();
        let id_val = record.record_id_sql();
        let key = format!("{id_val:?}");
        row.insert(R::ID_COLUMN, id_val);
        for (col_meta, val) in R::COLUMNS.iter().zip(record.relational_values()) {
            row.insert(col_meta.name, val);
        }
        self.rows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, row);
        Ok(())
    }

    /// Loads a [`RelationalRecordContract`] by primary key through its [`RelationalPlanner`].
    pub fn find_by_id_with_planner<R: RelationalRecordContract>(
        &self,
        planner: &RelationalPlanner<R>,
        id: SqlValue,
    ) -> Result<Option<R>, String> {
        let query = planner
            .plan_find_by_id(id.clone())
            .map_err(|e| e.to_string())?;
        self.executed_sql
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(query.sql);

        let key = format!("{id:?}");
        let guard = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(&key) {
            Some(row) => R::from_relational_row(row)
                .map(Some)
                .map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    struct InvoiceRecord {
        id: i64,
        customer: String,
        total_cents: i64,
        paid: bool,
    }

    impl RelationalRecordContract for InvoiceRecord {
        const TABLE_NAME: &'static str = "invoices";
        const ID_COLUMN: &'static str = "id";
        const ID_KIND: SqlColumnKind = SqlColumnKind::Int64;
        const COLUMNS: &'static [RelationalColumn] = &[
            RelationalColumn::required("customer", SqlColumnKind::Text),
            RelationalColumn::required("total_cents", SqlColumnKind::Int64),
            RelationalColumn::required("paid", SqlColumnKind::Bool),
        ];

        fn record_id_sql(&self) -> SqlValue {
            SqlValue::Int64(self.id)
        }

        fn relational_values(&self) -> Vec<SqlValue> {
            vec![
                SqlValue::Text(self.customer.clone()),
                SqlValue::Int64(self.total_cents),
                SqlValue::Bool(self.paid),
            ]
        }

        fn from_relational_row(row: &RelationalRow) -> Result<Self, RelationalDecodeError> {
            Ok(Self {
                id: row.try_get_i64("id")?,
                customer: row.try_get_string("customer")?,
                total_cents: row.try_get_i64("total_cents")?,
                paid: row.try_get_bool("paid")?,
            })
        }
    }

    #[test]
    fn relational_planner_generates_ddl_upsert_and_pagination_for_all_six_engines() {
        let invoice = InvoiceRecord {
            id: 101,
            customer: "ACME S.L.".to_owned(),
            total_cents: 25_900,
            paid: true,
        };

        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let planner = RelationalPlanner::<InvoiceRecord>::new(dialect).unwrap();
            let ddl = planner.create_table_ddl().unwrap();
            assert!(ddl.contains("invoices"));

            let upsert = planner.plan_upsert(&invoice).unwrap();
            assert_eq!(upsert.params.len(), 4);
            match dialect {
                SqlDialect::Postgres | SqlDialect::Sqlite => {
                    assert!(upsert.sql.contains("ON CONFLICT"));
                }
                SqlDialect::MySql | SqlDialect::MariaDb => {
                    assert!(upsert.sql.contains("ON DUPLICATE KEY UPDATE"));
                }
                SqlDialect::Mssql => {
                    assert!(upsert.sql.contains("MERGE INTO [invoices] WITH (HOLDLOCK)"));
                }
                SqlDialect::Oracle => {
                    assert!(upsert.sql.contains("MERGE INTO \"invoices\""));
                    assert!(upsert.sql.contains("FROM DUAL"));
                }
            }

            let page = planner.plan_find_page(20, 10).unwrap();
            assert_eq!(page.params.len(), 2);
            if matches!(dialect, SqlDialect::Mssql | SqlDialect::Oracle) {
                assert!(page.sql.contains("ROWS FETCH NEXT"), "{}", page.sql);
            } else {
                assert!(
                    page.sql.contains("LIMIT") && page.sql.contains("OFFSET"),
                    "{}",
                    page.sql
                );
            }
        }
    }

    #[test]
    fn recording_wire_driver_round_trips_mssql_and_oracle_relational_records() {
        let driver = RecordingWireDriver::new();
        let mssql = RelationalPlanner::<InvoiceRecord>::new(SqlDialect::Mssql).unwrap();
        let oracle = RelationalPlanner::<InvoiceRecord>::new(SqlDialect::Oracle).unwrap();

        let inv = InvoiceRecord {
            id: 7,
            customer: "Cáceres Tech".to_owned(),
            total_cents: 99_000,
            paid: false,
        };
        driver.save_with_planner(&mssql, &inv).unwrap();
        let loaded = driver
            .find_by_id_with_planner(&oracle, SqlValue::Int64(7))
            .unwrap()
            .expect("invoice exists");
        assert_eq!(loaded, inv);

        let sql_log = driver.executed_statements();
        assert_eq!(sql_log.len(), 2);
        assert!(sql_log[0].contains("@P1"));
        assert!(sql_log[1].contains(":1"));
    }
}
