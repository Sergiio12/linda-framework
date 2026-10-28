use super::sqlite_repository::{
    map_sqlx_error, sqlite_anonymous_placeholders, sqlite_count_to_usize,
    sqlite_id_batch_values_placeholder, sqlite_page_bindings, sqlite_rows_affected_to_usize,
    SQLITE_ID_BATCH_SIZE,
};
use crate::{
    Entity, Page, PageRequest, Repository, RepositoryError, SqliteDatabase, SqliteRepositoryError,
    SqlxError,
};
use async_trait::async_trait;
use sqlx::query_builder::QueryBuilder;
use sqlx::sqlite::SqliteRow;
use sqlx::{Sqlite, Transaction};
use std::collections::BTreeSet;
use std::marker::PhantomData;

/// A value that can be bound to a SQLite column by [`SqliteRepository`].
#[derive(Debug, Clone, PartialEq)]
pub enum SqliteValue {
    /// SQL `NULL`.
    Null,
    /// A signed 64-bit integer.
    Integer(i64),
    /// A floating-point value.
    Real(f64),
    /// UTF-8 text.
    Text(String),
    /// A binary blob.
    Blob(Vec<u8>),
}

macro_rules! impl_integer_sqlite_value {
    ($($number:ty),+ $(,)?) => {
        $(
            impl From<$number> for SqliteValue {
                fn from(value: $number) -> Self {
                    Self::Integer(i64::from(value))
                }
            }
        )+
    };
}

impl_integer_sqlite_value!(i8, i16, i32, u8, u16, u32);

impl From<i64> for SqliteValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<bool> for SqliteValue {
    fn from(value: bool) -> Self {
        Self::Integer(if value { 1 } else { 0 })
    }
}

impl From<f32> for SqliteValue {
    fn from(value: f32) -> Self {
        Self::Real(f64::from(value))
    }
}

impl From<f64> for SqliteValue {
    fn from(value: f64) -> Self {
        Self::Real(value)
    }
}

impl From<String> for SqliteValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for SqliteValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<Vec<u8>> for SqliteValue {
    fn from(value: Vec<u8>) -> Self {
        Self::Blob(value)
    }
}

impl From<&[u8]> for SqliteValue {
    fn from(value: &[u8]) -> Self {
        Self::Blob(value.to_vec())
    }
}

impl<T> From<Option<T>> for SqliteValue
where
    T: Into<SqliteValue>,
{
    fn from(value: Option<T>) -> Self {
        value.map(Into::into).unwrap_or(Self::Null)
    }
}

/// Relational row mapping required by [`SqliteRepository`].
///
/// `COLUMNS` lists non-identifier columns in exactly the order returned by
/// `sqlite_values`. Migrations must create `TABLE_NAME` with those columns and
/// `ID_COLUMN` as its key. `from_sqlite_row` should decode columns by name.
/// Identifiers are stored through `ToString`, so that representation must be
/// stable and collision-free for the lifetime of the stored records.
pub trait SqliteRecord<Id>: Entity<Id> + Send + Sync + Sized + 'static
where
    Id: ToString + Send + Sync + 'static,
{
    /// Existing table managed by application migrations.
    const TABLE_NAME: &'static str;
    /// Primary-key column name.
    const ID_COLUMN: &'static str = "id";
    /// Non-ID columns in the same order as [`SqliteRecord::sqlite_values`].
    const COLUMNS: &'static [&'static str];

    /// Decodes one selected row. Import `SqliteRowExt` to use `try_get` by name.
    fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError>;

    /// Returns values for `COLUMNS`, in the declared order.
    fn sqlite_values(&self) -> Vec<SqliteValue>;
}

/// Repository implementation for an existing, migration-managed SQLite table.
pub struct SqliteRepository<T, Id> {
    database: SqliteDatabase,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for SqliteRepository<T, Id> {
    fn clone(&self) -> Self {
        Self {
            database: self.database.clone(),
            entity: PhantomData,
        }
    }
}

impl<T, Id> SqliteRepository<T, Id>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    /// Creates a repository after validating its table and column identifiers.
    ///
    /// This does not create or alter the table; apply migrations before using
    /// repository operations.
    pub fn new(database: SqliteDatabase) -> Result<Self, SqliteRepositoryError> {
        validate_record_mapping::<T, Id>()?;
        Ok(Self {
            database,
            entity: PhantomData,
        })
    }

    /// Returns the table name declared by the record mapping.
    pub fn table_name(&self) -> &'static str {
        T::TABLE_NAME
    }
}

impl<T, Id> SqliteRepository<T, Id>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    /// Finds an entity using an existing SQLite transaction.
    pub async fn find_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &Id,
    ) -> Result<Option<T>, RepositoryError> {
        let statement = select_by_id_statement::<T, Id>();
        let row = sqlx::query(&statement)
            .bind(id.to_string())
            .fetch_optional(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        row.map(decode_sqlite_row::<T, Id>).transpose()
    }

    /// Finds matching entities in request order using an existing transaction.
    ///
    /// Missing IDs are omitted and repeated IDs produce repeated entities.
    pub async fn find_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        ids: Vec<Id>,
    ) -> Result<Vec<T>, RepositoryError> {
        let mut entities = Vec::with_capacity(ids.len());
        for requested_ids in ids.chunks(SQLITE_ID_BATCH_SIZE) {
            let placeholders = sqlite_id_batch_values_placeholder(requested_ids.len());
            let statement = format!(
                "WITH requested(id, position) AS (VALUES {placeholders}) \
                 SELECT {} \
                 FROM requested \
                 INNER JOIN {} AS target ON target.{} = requested.id \
                 ORDER BY requested.position",
                select_columns_for_alias::<T, Id>("target"),
                quote_identifier(T::TABLE_NAME),
                quote_identifier(T::ID_COLUMN)
            );
            let mut query = sqlx::query(&statement);
            for id in requested_ids {
                query = query.bind(id.to_string());
            }
            let rows = query
                .fetch_all(&mut **transaction)
                .await
                .map_err(map_sqlx_error)?;
            for row in rows {
                entities.push(decode_sqlite_row::<T, Id>(row)?);
            }
        }
        Ok(entities)
    }

    /// Checks for an entity using an existing SQLite transaction.
    pub async fn exists_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let statement = exists_by_id_statement::<T, Id>();
        let found = sqlx::query_scalar::<_, i64>(&statement)
            .bind(id.to_string())
            .fetch_optional(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        Ok(found.is_some())
    }

    /// Checks each requested ID inside the supplied transaction, preserving input order.
    ///
    /// Missing IDs yield `false`, and repeated IDs produce repeated results.
    pub async fn exists_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        ids: Vec<Id>,
    ) -> Result<Vec<bool>, RepositoryError> {
        let mut existing = Vec::with_capacity(ids.len());
        for requested_ids in ids.chunks(SQLITE_ID_BATCH_SIZE) {
            let placeholders = sqlite_id_batch_values_placeholder(requested_ids.len());
            let statement = format!(
                r#"WITH requested(id, position) AS (VALUES {placeholders})
                   SELECT EXISTS (
                       SELECT 1 FROM {} AS target
                       WHERE target.{} = requested.id
                   )
                   FROM requested
                   ORDER BY requested.position"#,
                quote_identifier(T::TABLE_NAME),
                quote_identifier(T::ID_COLUMN)
            );
            let mut query = sqlx::query_scalar::<_, i64>(&statement);
            for id in requested_ids {
                query = query.bind(id.to_string());
            }
            let rows = query
                .fetch_all(&mut **transaction)
                .await
                .map_err(map_sqlx_error)?;
            existing.extend(rows.into_iter().map(|found| found != 0));
        }
        Ok(existing)
    }

    /// Returns whether any requested ID exists inside the supplied transaction.
    ///
    /// IDs are checked in bounded chunks and the search stops at the first match.
    pub async fn exists_any_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        ids: Vec<Id>,
    ) -> Result<bool, RepositoryError> {
        for requested_ids in ids.chunks(SQLITE_ID_BATCH_SIZE) {
            let placeholders = sqlite_id_batch_values_placeholder(requested_ids.len());
            let statement = format!(
                r#"WITH requested(id, position) AS (VALUES {placeholders})
                   SELECT EXISTS (
                       SELECT 1 FROM requested
                       INNER JOIN {} AS target ON target.{} = requested.id
                   )"#,
                quote_identifier(T::TABLE_NAME),
                quote_identifier(T::ID_COLUMN)
            );
            let mut query = sqlx::query_scalar::<_, i64>(&statement);
            for id in requested_ids {
                query = query.bind(id.to_string());
            }
            let found = query
                .fetch_one(&mut **transaction)
                .await
                .map_err(map_sqlx_error)?;
            if found != 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Returns all entities using an existing SQLite transaction.
    pub async fn find_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<Vec<T>, RepositoryError> {
        let statement = select_all_statement::<T, Id>();
        let rows = sqlx::query(&statement)
            .fetch_all(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        rows.into_iter().map(decode_sqlite_row::<T, Id>).collect()
    }

    /// Returns the number of entities using an existing SQLite transaction.
    pub async fn count_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<usize, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(&select_count_statement::<T, Id>())
            .fetch_one(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        sqlite_count_to_usize(count)
    }

    /// Returns a page using an existing SQLite transaction.
    pub async fn find_page_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        request: PageRequest,
    ) -> Result<Page<T>, RepositoryError> {
        let (limit, offset) = sqlite_page_bindings(request)?;
        let total = sqlx::query_scalar::<_, i64>(&select_count_statement::<T, Id>())
            .fetch_one(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        let rows = sqlx::query(&select_page_statement::<T, Id>())
            .bind(limit)
            .bind(offset)
            .fetch_all(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        build_page::<T, Id>(rows, total, request)
    }

    /// Inserts or updates an entity inside the supplied transaction.
    pub async fn save_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        entity: T,
    ) -> Result<T, RepositoryError> {
        let mut query = build_upsert_query::<T, Id>(&entity)?;
        query
            .build()
            .execute(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        Ok(entity)
    }

    /// Saves a batch using the supplied SQLite transaction.
    ///
    /// All row mappings are validated before the first write. The caller owns
    /// the transaction and must roll it back if a later SQL statement fails.
    pub async fn save_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        entities: Vec<T>,
    ) -> Result<Vec<T>, RepositoryError> {
        let queries = entities
            .iter()
            .map(build_upsert_query::<T, Id>)
            .collect::<Result<Vec<_>, _>>()?;
        for mut query in queries {
            query
                .build()
                .execute(&mut **transaction)
                .await
                .map_err(map_sqlx_error)?;
        }
        Ok(entities)
    }

    /// Deletes several entities using the supplied SQLite transaction.
    ///
    /// Missing or repeated IDs do not increase the returned count. IDs are
    /// grouped into bounded `IN` statements. If a delete fails, the caller owns
    /// the transaction and must roll it back.
    pub async fn delete_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        ids: Vec<Id>,
    ) -> Result<usize, RepositoryError> {
        let mut deleted = 0;
        for requested_ids in ids.chunks(SQLITE_ID_BATCH_SIZE) {
            let statement = delete_by_ids_statement::<T, Id>(requested_ids.len());
            let mut query = sqlx::query(&statement);
            for id in requested_ids {
                query = query.bind(id.to_string());
            }
            let result = query
                .execute(&mut **transaction)
                .await
                .map_err(map_sqlx_error)?;
            deleted += sqlite_rows_affected_to_usize(result.rows_affected())?;
        }
        Ok(deleted)
    }

    /// Deletes all entities using the supplied transaction.
    pub async fn delete_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<usize, RepositoryError> {
        let statement = format!("DELETE FROM {}", quote_identifier(T::TABLE_NAME));
        let result = sqlx::query(&statement)
            .execute(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        sqlite_rows_affected_to_usize(result.rows_affected())
    }

    /// Deletes an entity inside the supplied transaction.
    pub async fn delete_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let statement = delete_statement::<T, Id>();
        let result = sqlx::query(&statement)
            .bind(id.to_string())
            .execute(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for SqliteRepository<T, Id>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        let statement = select_by_id_statement::<T, Id>();
        let row = sqlx::query(&statement)
            .bind(id.to_string())
            .fetch_optional(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        row.map(decode_sqlite_row::<T, Id>).transpose()
    }

    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let entities = self
            .find_all_by_id_in_transaction(&mut transaction, ids)
            .await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(entities)
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let statement = exists_by_id_statement::<T, Id>();
        let found = sqlx::query_scalar::<_, i64>(&statement)
            .bind(id.to_string())
            .fetch_optional(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        Ok(found.is_some())
    }

    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let existing = self
            .exists_all_by_id_in_transaction(&mut transaction, ids)
            .await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(existing)
    }

    async fn exists_any_by_id(&self, ids: Vec<Id>) -> Result<bool, RepositoryError> {
        if ids.is_empty() {
            return Ok(false);
        }
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let exists = self
            .exists_any_by_id_in_transaction(&mut transaction, ids)
            .await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(exists)
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        let statement = select_all_statement::<T, Id>();
        let rows = sqlx::query(&statement)
            .fetch_all(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        rows.into_iter().map(decode_sqlite_row::<T, Id>).collect()
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(&select_count_statement::<T, Id>())
            .fetch_one(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        sqlite_count_to_usize(count)
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let page = self
            .find_page_in_transaction(&mut transaction, request)
            .await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(page)
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        let mut query = build_upsert_query::<T, Id>(&entity)?;
        query
            .build()
            .execute(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        Ok(entity)
    }

    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError> {
        if entities.is_empty() {
            return Ok(entities);
        }
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let saved = self
            .save_all_in_transaction(&mut transaction, entities)
            .await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(saved)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let statement = delete_statement::<T, Id>();
        let result = sqlx::query(&statement)
            .bind(id.to_string())
            .execute(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let deleted = self.delete_all_in_transaction(&mut transaction).await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(deleted)
    }

    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut transaction = self.database.begin().await.map_err(RepositoryError::from)?;
        let deleted = self
            .delete_all_by_id_in_transaction(&mut transaction, ids)
            .await?;
        transaction.commit().await.map_err(SqlxError::from)?;
        Ok(deleted)
    }
}

fn validate_record_mapping<T, Id>() -> Result<(), SqliteRepositoryError>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    if !super::sqlite_repository::is_valid_table_name(T::TABLE_NAME) {
        return Err(SqliteRepositoryError::InvalidTableName(
            T::TABLE_NAME.to_owned(),
        ));
    }
    if !super::sqlite_repository::is_valid_table_name(T::ID_COLUMN) {
        return Err(SqliteRepositoryError::InvalidColumnName(
            T::ID_COLUMN.to_owned(),
        ));
    }

    let mut column_names = BTreeSet::new();
    column_names.insert(T::ID_COLUMN.to_ascii_lowercase());
    for column in T::COLUMNS {
        if !super::sqlite_repository::is_valid_table_name(column) {
            return Err(SqliteRepositoryError::InvalidColumnName(
                (*column).to_owned(),
            ));
        }
        if !column_names.insert(column.to_ascii_lowercase()) {
            return Err(SqliteRepositoryError::DuplicateColumn((*column).to_owned()));
        }
    }
    Ok(())
}

fn select_by_id_statement<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    format!(
        "SELECT {} FROM {} WHERE {} = ?",
        select_columns::<T, Id>(),
        quote_identifier(T::TABLE_NAME),
        quote_identifier(T::ID_COLUMN)
    )
}

fn exists_by_id_statement<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    format!(
        "SELECT 1 FROM {} WHERE {} = ?",
        quote_identifier(T::TABLE_NAME),
        quote_identifier(T::ID_COLUMN)
    )
}

fn select_all_statement<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    format!(
        "SELECT {} FROM {} ORDER BY {} COLLATE BINARY",
        select_columns::<T, Id>(),
        quote_identifier(T::TABLE_NAME),
        quote_identifier(T::ID_COLUMN)
    )
}

fn select_count_statement<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    format!("SELECT COUNT(*) FROM {}", quote_identifier(T::TABLE_NAME))
}

fn select_page_statement<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    format!(
        "SELECT {} FROM {} ORDER BY {} COLLATE BINARY LIMIT ? OFFSET ?",
        select_columns::<T, Id>(),
        quote_identifier(T::TABLE_NAME),
        quote_identifier(T::ID_COLUMN)
    )
}

fn build_page<T, Id>(
    rows: Vec<SqliteRow>,
    total: i64,
    request: PageRequest,
) -> Result<Page<T>, RepositoryError>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    let items = rows
        .into_iter()
        .map(decode_sqlite_row::<T, Id>)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Page {
        items,
        total: sqlite_count_to_usize(total)?,
        offset: request.offset(),
        limit: request.limit(),
    })
}

fn delete_statement<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    format!(
        "DELETE FROM {} WHERE {} = ?",
        quote_identifier(T::TABLE_NAME),
        quote_identifier(T::ID_COLUMN)
    )
}

fn delete_by_ids_statement<T, Id>(count: usize) -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    let placeholders = sqlite_anonymous_placeholders(count);
    format!(
        "DELETE FROM {} WHERE {} IN ({placeholders})",
        quote_identifier(T::TABLE_NAME),
        quote_identifier(T::ID_COLUMN)
    )
}

fn select_columns<T, Id>() -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    std::iter::once(T::ID_COLUMN)
        .chain(T::COLUMNS.iter().copied())
        .map(quote_identifier)
        .collect::<Vec<_>>()
        .join(", ")
}

fn select_columns_for_alias<T, Id>(alias: &str) -> String
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    std::iter::once(T::ID_COLUMN)
        .chain(T::COLUMNS.iter().copied())
        .map(|column| {
            let quoted = quote_identifier(column);
            format!("{alias}.{quoted} AS {quoted}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn build_upsert_query<T, Id>(entity: &T) -> Result<QueryBuilder<'static, Sqlite>, RepositoryError>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    let values = entity.sqlite_values();
    if values.len() != T::COLUMNS.len() {
        return Err(RepositoryError::Storage(format!(
            "SQLite record `{}` declared {} columns but provided {} values",
            T::TABLE_NAME,
            T::COLUMNS.len(),
            values.len()
        )));
    }

    let columns = std::iter::once(T::ID_COLUMN)
        .chain(T::COLUMNS.iter().copied())
        .map(quote_identifier)
        .collect::<Vec<_>>()
        .join(", ");
    let mut query = QueryBuilder::<Sqlite>::new(format!(
        "INSERT INTO {} ({columns}) VALUES (",
        quote_identifier(T::TABLE_NAME)
    ));
    query.push_bind(entity.id().to_string());
    for value in values {
        query.push(", ");
        match value {
            SqliteValue::Null => {
                query.push_bind(Option::<String>::None);
            }
            SqliteValue::Integer(value) => {
                query.push_bind(value);
            }
            SqliteValue::Real(value) => {
                query.push_bind(value);
            }
            SqliteValue::Text(value) => {
                query.push_bind(value);
            }
            SqliteValue::Blob(value) => {
                query.push_bind(value);
            }
        }
    }
    query.push(") ON CONFLICT (");
    query.push(quote_identifier(T::ID_COLUMN));
    query.push(") ");
    if T::COLUMNS.is_empty() {
        query.push("DO NOTHING");
    } else {
        query.push("DO UPDATE SET ");
        for (index, column) in T::COLUMNS.iter().enumerate() {
            if index > 0 {
                query.push(", ");
            }
            query.push(quote_identifier(column));
            query.push(" = excluded.");
            query.push(quote_identifier(column));
        }
    }
    Ok(query)
}

fn decode_sqlite_row<T, Id>(row: SqliteRow) -> Result<T, RepositoryError>
where
    T: SqliteRecord<Id>,
    Id: ToString + Send + Sync + 'static,
{
    T::from_sqlite_row(row).map_err(|error| {
        RepositoryError::Storage(format!("could not decode SQLite record: {error}"))
    })
}

fn quote_identifier(identifier: &str) -> String {
    let escaped = identifier.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::{
        SqliteRecord, SqliteRepository, SqliteRepositoryError, SqliteValue, SQLITE_ID_BATCH_SIZE,
    };
    use crate::SqliteRowExt as _;
    use crate::{
        Entity, PageRequest, Repository, RepositoryError, SqliteDatabase, SqliteRow, SqlxError,
    };

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Person {
        id: i64,
        name: String,
        active: bool,
    }

    impl Entity<i64> for Person {
        fn id(&self) -> i64 {
            self.id
        }
    }

    impl SqliteRecord<i64> for Person {
        const TABLE_NAME: &'static str = "people";
        const COLUMNS: &'static [&'static str] = &["name", "active"];

        fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
            Ok(Self {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                active: row.try_get::<i64, _>("active")? != 0,
            })
        }

        fn sqlite_values(&self) -> Vec<SqliteValue> {
            vec![self.name.clone().into(), self.active.into()]
        }
    }

    async fn setup() -> (SqliteDatabase, SqliteRepository<Person, i64>) {
        let database = SqliteDatabase::connect("sqlite::memory:", 4)
            .await
            .expect("open in-memory SQLite");
        database
            .execute(
                "CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT NOT NULL, active INTEGER NOT NULL)",
            )
            .await
            .expect("create relational table");
        let repository =
            SqliteRepository::new(database.clone()).expect("validate repository mapping");
        (database, repository)
    }

    #[tokio::test]
    async fn sqlite_repository_performs_relational_crud_and_upsert() {
        let (database, repository) = setup().await;
        let first = Person {
            id: 7,
            name: "Milo".to_owned(),
            active: true,
        };
        let updated = Person {
            id: 7,
            name: "Milo the cat".to_owned(),
            active: false,
        };
        let second = Person {
            id: 9,
            name: "Ada".to_owned(),
            active: true,
        };

        assert_eq!(repository.table_name(), "people");
        assert_eq!(
            repository.find_by_id(&7).await.expect("missing person"),
            None
        );
        repository.save(first).await.expect("insert person");
        repository
            .save(updated.clone())
            .await
            .expect("upsert person");
        repository
            .save(second.clone())
            .await
            .expect("insert second person");
        assert_eq!(
            repository
                .find_by_id(&7)
                .await
                .expect("find updated person"),
            Some(updated.clone())
        );
        assert_eq!(
            repository.find_all().await.expect("list people"),
            vec![updated, second]
        );
        let (name, active): (String, i64) =
            sqlx::query_as("SELECT name, active FROM people WHERE id = 7")
                .fetch_one(database.pool())
                .await
                .expect("read relational columns");
        assert_eq!(name, "Milo the cat");
        assert_eq!(active, 0);
        assert!(repository.delete_by_id(&7).await.expect("delete person"));
        assert!(!repository
            .delete_by_id(&7)
            .await
            .expect("delete missing person"));
        assert_eq!(repository.delete_all().await.expect("delete all"), 1);
        assert_eq!(repository.count().await.expect("count after delete-all"), 0);
        assert_eq!(repository.delete_all().await.expect("delete empty"), 0);
    }

    #[tokio::test]
    async fn relational_repository_checks_primary_key_existence() {
        let (_, repository) = setup().await;
        let person = Person {
            id: 42,
            name: "Ada".to_owned(),
            active: true,
        };

        assert_eq!(repository.count().await.expect("empty table count"), 0);
        assert!(!repository
            .exists_by_id(&person.id)
            .await
            .expect("missing person does not exist"));
        repository
            .save(person.clone())
            .await
            .expect("insert person");
        assert_eq!(repository.count().await.expect("count person"), 1);
        assert!(repository
            .exists_by_id(&person.id)
            .await
            .expect("person exists"));
        assert!(!repository
            .exists_by_id(&99)
            .await
            .expect("different key does not exist"));
    }

    #[tokio::test]
    async fn relational_repository_saves_batches_and_upserts_existing_ids() {
        let (_, repository) = setup().await;
        let first = Person {
            id: 7,
            name: "Ada".to_owned(),
            active: true,
        };
        let second = Person {
            id: 9,
            name: "Grace".to_owned(),
            active: true,
        };
        let updated_first = Person {
            id: 7,
            name: "Ada Lovelace".to_owned(),
            active: false,
        };

        assert_eq!(
            repository
                .save_all(vec![first.clone(), second.clone()])
                .await
                .expect("save first batch"),
            vec![first.clone(), second.clone()]
        );
        assert_eq!(
            repository
                .save_all(vec![updated_first.clone()])
                .await
                .expect("upsert in second batch"),
            vec![updated_first.clone()]
        );
        assert_eq!(
            repository
                .find_all_by_id(vec![9, 99, 7, 9])
                .await
                .expect("find requested IDs"),
            vec![second.clone(), updated_first.clone(), second.clone()]
        );
        assert_eq!(
            repository
                .exists_all_by_id(vec![9, 99, 7, 9])
                .await
                .expect("check requested IDs"),
            vec![true, false, true, true]
        );
        assert!(repository
            .exists_any_by_id(vec![99, 9, 7])
            .await
            .expect("check whether any requested ID exists"));
        assert!(!repository
            .exists_any_by_id(vec![99])
            .await
            .expect("check only missing IDs"));
        assert!(!repository
            .exists_any_by_id(Vec::new())
            .await
            .expect("check empty ID list"));
        let mut boundary_ids = vec![99; SQLITE_ID_BATCH_SIZE + 1];
        boundary_ids[SQLITE_ID_BATCH_SIZE - 1] = 9;
        boundary_ids[SQLITE_ID_BATCH_SIZE] = 7;
        assert_eq!(
            repository
                .find_all_by_id(boundary_ids)
                .await
                .expect("find IDs across SQLite chunks"),
            vec![second.clone(), updated_first.clone()]
        );
        assert!(repository
            .find_all_by_id(Vec::new())
            .await
            .expect("find empty batch")
            .is_empty());
        let mut boundary_existence_ids = vec![99; SQLITE_ID_BATCH_SIZE + 1];
        boundary_existence_ids[SQLITE_ID_BATCH_SIZE - 1] = 9;
        boundary_existence_ids[SQLITE_ID_BATCH_SIZE] = 7;
        let mut expected_existence = vec![false; SQLITE_ID_BATCH_SIZE + 1];
        expected_existence[SQLITE_ID_BATCH_SIZE - 1] = true;
        expected_existence[SQLITE_ID_BATCH_SIZE] = true;
        assert_eq!(
            repository
                .exists_all_by_id(boundary_existence_ids)
                .await
                .expect("check IDs across SQLite chunks"),
            expected_existence
        );
        assert!(repository
            .exists_all_by_id(Vec::new())
            .await
            .expect("check empty batch")
            .is_empty());
        let mut any_boundary_ids = vec![99; SQLITE_ID_BATCH_SIZE + 1];
        any_boundary_ids[SQLITE_ID_BATCH_SIZE] = 7;
        assert!(repository
            .exists_any_by_id(any_boundary_ids)
            .await
            .expect("find an existing ID in a later SQLite chunk"));
        assert_eq!(repository.count().await.expect("count people"), 2);
        assert_eq!(
            repository
                .find_by_id(&7)
                .await
                .expect("find updated person"),
            Some(updated_first)
        );
        assert!(repository
            .save_all(Vec::new())
            .await
            .expect("save empty batch")
            .is_empty());
    }

    #[tokio::test]
    async fn relational_repository_deletes_batches_and_counts_removed_ids() {
        let (_, repository) = setup().await;
        let people = vec![
            Person {
                id: 7,
                name: "Ada".to_owned(),
                active: true,
            },
            Person {
                id: 9,
                name: "Grace".to_owned(),
                active: false,
            },
        ];
        repository.save_all(people).await.expect("seed people");

        assert_eq!(
            repository
                .delete_all_by_id(vec![7, 99, 9, 7])
                .await
                .expect("delete batch"),
            2
        );
        assert_eq!(repository.count().await.expect("count after deletes"), 0);
        assert_eq!(
            repository
                .delete_all_by_id(Vec::new())
                .await
                .expect("delete empty batch"),
            0
        );

        let boundary_people = (0..=SQLITE_ID_BATCH_SIZE)
            .map(|index| Person {
                id: index as i64 + 1,
                name: format!("Person {index}"),
                active: true,
            })
            .collect::<Vec<_>>();
        repository
            .save_all(boundary_people)
            .await
            .expect("seed people across delete chunks");
        let mut delete_ids = (1..=SQLITE_ID_BATCH_SIZE as i64 + 1).collect::<Vec<_>>();
        delete_ids.push(50_000);
        delete_ids.push(1);
        assert_eq!(
            repository
                .delete_all_by_id(delete_ids)
                .await
                .expect("delete IDs across chunks"),
            SQLITE_ID_BATCH_SIZE + 1
        );
        assert_eq!(
            repository
                .count()
                .await
                .expect("count after chunked deletes"),
            0
        );
    }

    #[tokio::test]
    async fn relational_repository_delete_all_by_id_rolls_back_when_a_delete_fails() {
        let (database, repository) = setup().await;
        let people = vec![
            Person {
                id: 7,
                name: "Ada".to_owned(),
                active: true,
            },
            Person {
                id: 9,
                name: "Grace".to_owned(),
                active: false,
            },
        ];
        repository.save_all(people).await.expect("seed people");
        database
            .execute(
                "CREATE TRIGGER reject_delete BEFORE DELETE ON people \
                 WHEN OLD.id = 9 BEGIN \
                 SELECT RAISE(ABORT, 'planned batch delete failure'); END",
            )
            .await
            .expect("create rejecting trigger");

        assert!(matches!(
            repository.delete_all_by_id(vec![7, 9]).await,
            Err(RepositoryError::Storage(_))
        ));
        assert_eq!(repository.count().await.expect("count after rollback"), 2);
    }

    #[tokio::test]
    async fn relational_repository_save_all_rolls_back_when_a_write_fails() {
        let (database, repository) = setup().await;
        database
            .execute(
                "CREATE TRIGGER reject_person BEFORE INSERT ON people \
                 WHEN NEW.id = 9 BEGIN \
                 SELECT RAISE(ABORT, 'planned batch failure'); END",
            )
            .await
            .expect("create rejecting trigger");

        let accepted = Person {
            id: 7,
            name: "Ada".to_owned(),
            active: true,
        };
        let rejected = Person {
            id: 9,
            name: "Grace".to_owned(),
            active: false,
        };
        assert!(matches!(
            repository.save_all(vec![accepted, rejected]).await,
            Err(RepositoryError::Storage(_))
        ));
        assert_eq!(repository.count().await.expect("count after rollback"), 0);
    }

    #[tokio::test]
    async fn relational_repository_saves_batches_in_the_callers_transaction() {
        let (database, repository) = setup().await;
        let people = vec![
            Person {
                id: 7,
                name: "Ada".to_owned(),
                active: true,
            },
            Person {
                id: 9,
                name: "Grace".to_owned(),
                active: false,
            },
        ];
        let mut transaction = database.begin().await.expect("begin batch transaction");

        assert_eq!(
            repository
                .save_all_in_transaction(&mut transaction, people.clone())
                .await
                .expect("save batch in transaction"),
            people
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut transaction)
                .await
                .expect("count batch in transaction"),
            2
        );
        assert_eq!(
            repository
                .find_all_by_id_in_transaction(&mut transaction, vec![9, 99, 7, 9])
                .await
                .expect("find IDs inside transaction"),
            vec![people[1].clone(), people[0].clone(), people[1].clone()]
        );
        assert_eq!(
            repository
                .exists_all_by_id_in_transaction(&mut transaction, vec![9, 99, 7, 9])
                .await
                .expect("check IDs inside transaction"),
            vec![true, false, true, true]
        );
        assert!(repository
            .exists_any_by_id_in_transaction(&mut transaction, vec![99, 9, 7])
            .await
            .expect("check whether any ID exists in transaction"));
        assert!(!repository
            .exists_any_by_id_in_transaction(&mut transaction, vec![99])
            .await
            .expect("check only missing IDs in transaction"));
        assert!(!repository
            .exists_any_by_id_in_transaction(&mut transaction, Vec::new())
            .await
            .expect("check empty IDs in transaction"));
        assert_eq!(
            repository
                .delete_all_by_id_in_transaction(&mut transaction, vec![7, 9])
                .await
                .expect("delete batch in transaction"),
            2
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut transaction)
                .await
                .expect("count after transaction batch delete"),
            0
        );
        transaction
            .rollback()
            .await
            .expect("rollback batch transaction");
        assert_eq!(repository.count().await.expect("count after rollback"), 0);
    }

    #[tokio::test]
    async fn relational_repository_pages_by_primary_key_without_loading_all_rows() {
        let (_, repository) = setup().await;
        for id in [11, 7, 9] {
            repository
                .save(Person {
                    id,
                    name: format!("person-{id}"),
                    active: true,
                })
                .await
                .expect("insert person");
        }

        let first = repository
            .find_page(PageRequest::new(0, 2).expect("first page"))
            .await
            .expect("read first page");
        assert_eq!(
            first
                .items
                .iter()
                .map(|person| person.id)
                .collect::<Vec<_>>(),
            vec![7, 9]
        );
        assert_eq!(first.total, 3);
        assert!(first.has_next());
        assert!(!first.has_previous());

        let second = repository
            .find_page(PageRequest::new(2, 2).expect("second page"))
            .await
            .expect("read second page");
        assert_eq!(
            second
                .items
                .iter()
                .map(|person| person.id)
                .collect::<Vec<_>>(),
            vec![11]
        );
        assert!(!second.has_next());
        assert!(second.has_previous());

        let outside = repository
            .find_page(PageRequest::new(10, 2).expect("outside page"))
            .await
            .expect("read outside page");
        assert!(outside.items.is_empty());
        assert_eq!(outside.total, 3);
    }

    #[tokio::test]
    async fn relational_delete_all_respects_caller_transactions() {
        let (database, repository) = setup().await;
        let people = vec![
            Person {
                id: 7,
                name: "Ada".to_owned(),
                active: true,
            },
            Person {
                id: 9,
                name: "Grace".to_owned(),
                active: false,
            },
        ];
        repository
            .save_all(people.clone())
            .await
            .expect("seed people");

        let mut rolled_back = database.begin().await.expect("begin rollback transaction");
        assert_eq!(
            repository
                .delete_all_in_transaction(&mut rolled_back)
                .await
                .expect("delete all in transaction"),
            2
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut rolled_back)
                .await
                .expect("count after transactional delete-all"),
            0
        );
        rolled_back.rollback().await.expect("rollback delete-all");
        assert_eq!(repository.count().await.expect("count after rollback"), 2);

        let mut committed = database.begin().await.expect("begin commit transaction");
        assert_eq!(
            repository
                .delete_all_in_transaction(&mut committed)
                .await
                .expect("delete all before commit"),
            2
        );
        committed.commit().await.expect("commit delete-all");
        assert_eq!(repository.count().await.expect("count after commit"), 0);
    }

    #[tokio::test]
    async fn relational_crud_methods_use_the_callers_transaction() {
        let (database, repository) = setup().await;
        let person = Person {
            id: 42,
            name: "transactional".to_owned(),
            active: true,
        };

        let mut transaction = database.begin().await.expect("begin transaction");
        repository
            .save_in_transaction(&mut transaction, person.clone())
            .await
            .expect("insert in transaction");
        assert_eq!(
            repository
                .count_in_transaction(&mut transaction)
                .await
                .expect("count in transaction"),
            1
        );
        assert!(repository
            .exists_by_id_in_transaction(&mut transaction, &person.id)
            .await
            .expect("check key in transaction"));
        assert!(!repository
            .exists_by_id_in_transaction(&mut transaction, &99)
            .await
            .expect("check missing key in transaction"));
        assert_eq!(
            repository
                .find_by_id_in_transaction(&mut transaction, &person.id)
                .await
                .expect("read in transaction"),
            Some(person.clone())
        );
        let transaction_page = repository
            .find_page_in_transaction(
                &mut transaction,
                PageRequest::new(0, 1).expect("transaction page"),
            )
            .await
            .expect("read page in transaction");
        assert_eq!(transaction_page.items, vec![person.clone()]);
        assert_eq!(transaction_page.total, 1);
        assert!(repository
            .delete_by_id_in_transaction(&mut transaction, &person.id)
            .await
            .expect("delete in transaction"));
        assert!(repository
            .find_all_in_transaction(&mut transaction)
            .await
            .expect("list in transaction")
            .is_empty());
        assert_eq!(
            repository
                .count_in_transaction(&mut transaction)
                .await
                .expect("count after transactional delete"),
            0
        );
        transaction.rollback().await.expect("rollback transaction");
        assert_eq!(
            repository
                .find_by_id(&person.id)
                .await
                .expect("read after rollback"),
            None
        );

        let mut transaction = database.begin().await.expect("begin commit transaction");
        repository
            .save_in_transaction(&mut transaction, person.clone())
            .await
            .expect("insert before commit");
        transaction.commit().await.expect("commit transaction");
        assert_eq!(
            repository
                .find_by_id(&person.id)
                .await
                .expect("read after commit"),
            Some(person)
        );
    }

    #[tokio::test]
    async fn rejects_unsafe_relational_column_names() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");
        let result = SqliteRepository::<UnsafeColumn, i64>::new(database);

        assert!(matches!(
            result,
            Err(SqliteRepositoryError::InvalidColumnName(_))
        ));
    }

    #[tokio::test]
    async fn rejects_duplicate_relational_column_names() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");
        let result = SqliteRepository::<DuplicateColumn, i64>::new(database);

        assert!(matches!(
            result,
            Err(SqliteRepositoryError::DuplicateColumn(_))
        ));
    }

    #[derive(Debug)]
    struct DuplicateColumn {
        id: i64,
    }

    impl Entity<i64> for DuplicateColumn {
        fn id(&self) -> i64 {
            self.id
        }
    }

    impl SqliteRecord<i64> for DuplicateColumn {
        const TABLE_NAME: &'static str = "duplicate_columns";
        const COLUMNS: &'static [&'static str] = &["ID"];

        fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
            Ok(Self {
                id: row.try_get("id")?,
            })
        }

        fn sqlite_values(&self) -> Vec<SqliteValue> {
            vec![0_i64.into()]
        }
    }

    #[derive(Debug)]
    struct UnsafeColumn {
        id: i64,
    }

    impl Entity<i64> for UnsafeColumn {
        fn id(&self) -> i64 {
            self.id
        }
    }

    impl SqliteRecord<i64> for UnsafeColumn {
        const TABLE_NAME: &'static str = "unsafe_columns";
        const COLUMNS: &'static [&'static str] = &["name; DROP TABLE people;--"];

        fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
            Ok(Self {
                id: row.try_get("id")?,
            })
        }

        fn sqlite_values(&self) -> Vec<SqliteValue> {
            Vec::new()
        }
    }

    #[tokio::test]
    async fn reports_a_record_value_count_that_does_not_match_its_columns() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open in-memory SQLite");
        database
            .execute("CREATE TABLE mismatched_values (id TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .await
            .expect("create table");
        let repository = SqliteRepository::<MismatchedValues, String>::new(database)
            .expect("validate repository mapping");
        let result = repository
            .save(MismatchedValues {
                id: "entry".to_owned(),
            })
            .await;

        assert!(matches!(result, Err(RepositoryError::Storage(_))));
    }

    #[derive(Debug)]
    struct MismatchedValues {
        id: String,
    }

    impl Entity<String> for MismatchedValues {
        fn id(&self) -> String {
            self.id.clone()
        }
    }

    impl SqliteRecord<String> for MismatchedValues {
        const TABLE_NAME: &'static str = "mismatched_values";
        const COLUMNS: &'static [&'static str] = &["value"];

        fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
            Ok(Self {
                id: row.try_get("id")?,
            })
        }

        fn sqlite_values(&self) -> Vec<SqliteValue> {
            Vec::new()
        }
    }
}
