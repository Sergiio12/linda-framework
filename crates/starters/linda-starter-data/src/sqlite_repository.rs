use crate::{Entity, Page, PageRequest, Repository, RepositoryError, SqliteDatabase, SqlxError};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sqlx::{Sqlite, Transaction};
use std::marker::PhantomData;
use thiserror::Error;

/// A SQLx repository that stores serialized entities in SQLite JSON payloads.
///
/// Each table contains a canonical text identifier and a JSON payload. The
/// entity must support Serde serialization, and its identifier's `ToString`
/// implementation must be stable and collision-free. Use a distinct table for
/// each entity type. `find_all` returns rows in binary text-key order. This
/// adapter is useful for simple document-like records; use
/// [`SqliteDatabase::pool`] for relational queries, joins, and application-specific schemas.
pub struct SqliteJsonRepository<T, Id> {
    database: SqliteDatabase,
    table_name: String,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for SqliteJsonRepository<T, Id> {
    fn clone(&self) -> Self {
        Self {
            database: self.database.clone(),
            table_name: self.table_name.clone(),
            entity: PhantomData,
        }
    }
}

impl<T, Id> SqliteJsonRepository<T, Id> {
    /// Creates the table if necessary and returns a repository for that table.
    ///
    /// Table names are restricted to ASCII SQL identifiers (`[A-Za-z_][A-Za-z0-9_]*`)
    /// and may not use SQLite's reserved `sqlite_` prefix.
    pub async fn new(
        database: SqliteDatabase,
        table_name: impl Into<String>,
    ) -> Result<Self, SqliteRepositoryError> {
        let table_name = table_name.into();
        if !is_valid_table_name(&table_name) {
            return Err(SqliteRepositoryError::InvalidTableName(table_name));
        }
        let statement = format!(
            "CREATE TABLE IF NOT EXISTS \"{table_name}\" (\
                \"id\" TEXT NOT NULL PRIMARY KEY, \
                \"payload\" TEXT NOT NULL\
            )"
        );
        database.execute(&statement).await?;
        Ok(Self {
            database,
            table_name,
            entity: PhantomData,
        })
    }

    /// Returns the validated SQLite table name.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }
}

impl<T, Id> SqliteJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    /// Finds an entity using an existing SQLite transaction.
    pub async fn find_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &Id,
    ) -> Result<Option<T>, RepositoryError> {
        let statement = self.select_by_id_statement();
        let row = sqlx::query_as::<_, (String, String)>(&statement)
            .bind(id.to_string())
            .fetch_optional(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        row.map(|(stored_id, payload)| self.decode_record(&stored_id, &payload))
            .transpose()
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
                 SELECT target.\"id\", target.\"payload\" \
                 FROM requested \
                 INNER JOIN \"{}\" AS target ON target.\"id\" = requested.id \
                 ORDER BY requested.position",
                self.table_name
            );
            let mut query = sqlx::query_as::<_, (String, String)>(&statement);
            for id in requested_ids {
                query = query.bind(id.to_string());
            }
            let rows = query
                .fetch_all(&mut **transaction)
                .await
                .map_err(map_sqlx_error)?;
            for (stored_id, payload) in rows {
                entities.push(self.decode_record(&stored_id, &payload)?);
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
        let statement = self.exists_by_id_statement();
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
                       SELECT 1 FROM "{}" AS target
                       WHERE target."id" = requested.id
                   )
                   FROM requested
                   ORDER BY requested.position"#,
                self.table_name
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
                       INNER JOIN "{}" AS target ON target."id" = requested.id
                   )"#,
                self.table_name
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
        let statement = self.select_all_statement();
        let rows = sqlx::query_as::<_, (String, String)>(&statement)
            .fetch_all(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|(stored_id, payload)| self.decode_record(&stored_id, &payload))
            .collect()
    }

    /// Returns the number of entities using an existing SQLite transaction.
    pub async fn count_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<usize, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(&self.select_count_statement())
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
        let total = sqlx::query_scalar::<_, i64>(&self.select_count_statement())
            .fetch_one(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        let rows = sqlx::query_as::<_, (String, String)>(&self.select_page_statement())
            .bind(limit)
            .bind(offset)
            .fetch_all(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        self.build_page(rows, total, request)
    }

    /// Inserts or replaces an entity inside the supplied transaction.
    pub async fn save_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        entity: T,
    ) -> Result<T, RepositoryError> {
        let (id, payload) = self.encode_record(&entity)?;
        let statement = self.upsert_statement();
        sqlx::query(&statement)
            .bind(id)
            .bind(payload)
            .execute(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        Ok(entity)
    }

    /// Saves a batch using the supplied SQLite transaction.
    ///
    /// All JSON payloads are serialized before the first write, and the upserts
    /// are grouped into bounded multi-row statements. Repeated IDs follow the
    /// last write of the batch. The caller owns the transaction and must roll it
    /// back if a later SQL statement fails.
    pub async fn save_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        entities: Vec<T>,
    ) -> Result<Vec<T>, RepositoryError> {
        let encoded = entities
            .iter()
            .map(|entity| self.encode_record(entity))
            .collect::<Result<Vec<_>, _>>()?;
        for batch in encoded.chunks(SQLITE_ID_BATCH_SIZE) {
            let statement = self.upsert_batch_statement(batch.len());
            let mut query = sqlx::query(&statement);
            for (id, payload) in batch {
                query = query.bind(id.clone()).bind(payload.clone());
            }
            query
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
            let statement = self.delete_by_ids_statement(requested_ids.len());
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
        let statement = format!(r#"DELETE FROM "{}""#, self.table_name);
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
        let statement = self.delete_statement();
        let result = sqlx::query(&statement)
            .bind(id.to_string())
            .execute(&mut **transaction)
            .await
            .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    fn encode_record(&self, entity: &T) -> Result<(String, String), RepositoryError> {
        let id = entity.id().to_string();
        let payload = serde_json::to_string(entity).map_err(|error| {
            storage_error("could not serialize SQLite repository entity", error)
        })?;
        Ok((id, payload))
    }

    fn decode_record(&self, stored_id: &str, payload: &str) -> Result<T, RepositoryError> {
        let entity: T = serde_json::from_str(payload).map_err(|error| {
            storage_error("could not deserialize SQLite repository entity", error)
        })?;
        if entity.id().to_string() != stored_id {
            return Err(RepositoryError::Storage(
                "SQLite repository entity identifier does not match its stored key".to_owned(),
            ));
        }
        Ok(entity)
    }

    fn build_page(
        &self,
        rows: Vec<(String, String)>,
        total: i64,
        request: PageRequest,
    ) -> Result<Page<T>, RepositoryError> {
        let total = sqlite_count_to_usize(total)?;
        let items = rows
            .into_iter()
            .map(|(stored_id, payload)| self.decode_record(&stored_id, &payload))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            items,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    fn select_by_id_statement(&self) -> String {
        format!(
            "SELECT \"id\", \"payload\" FROM \"{}\" WHERE \"id\" = ?",
            self.table_name
        )
    }

    fn exists_by_id_statement(&self) -> String {
        format!("SELECT 1 FROM \"{}\" WHERE \"id\" = ?", self.table_name)
    }

    fn select_all_statement(&self) -> String {
        format!(
            "SELECT \"id\", \"payload\" FROM \"{}\" ORDER BY \"id\" COLLATE BINARY",
            self.table_name
        )
    }

    fn select_count_statement(&self) -> String {
        format!("SELECT COUNT(*) FROM \"{}\"", self.table_name)
    }

    fn select_page_statement(&self) -> String {
        format!(
            "SELECT \"id\", \"payload\" FROM \"{}\" \
             ORDER BY \"id\" COLLATE BINARY LIMIT ? OFFSET ?",
            self.table_name
        )
    }

    fn upsert_statement(&self) -> String {
        format!(
            "INSERT INTO \"{}\" (\"id\", \"payload\") VALUES (?, ?) \
             ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = excluded.\"payload\"",
            self.table_name
        )
    }

    fn delete_statement(&self) -> String {
        format!("DELETE FROM \"{}\" WHERE \"id\" = ?", self.table_name)
    }

    fn upsert_batch_statement(&self, count: usize) -> String {
        let placeholders = sqlite_id_pairs_placeholder(count);
        format!(
            "INSERT INTO \"{}\" (\"id\", \"payload\") VALUES {placeholders} \
             ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = excluded.\"payload\"",
            self.table_name
        )
    }

    fn delete_by_ids_statement(&self, count: usize) -> String {
        let placeholders = sqlite_anonymous_placeholders(count);
        format!(
            "DELETE FROM \"{}\" WHERE \"id\" IN ({placeholders})",
            self.table_name
        )
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for SqliteJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        let statement = self.select_by_id_statement();
        let row = sqlx::query_as::<_, (String, String)>(&statement)
            .bind(id.to_string())
            .fetch_optional(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        row.map(|(stored_id, payload)| self.decode_record(&stored_id, &payload))
            .transpose()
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
        let statement = self.exists_by_id_statement();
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
        let statement = self.select_all_statement();
        let rows = sqlx::query_as::<_, (String, String)>(&statement)
            .fetch_all(self.database.pool())
            .await
            .map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|(stored_id, payload)| self.decode_record(&stored_id, &payload))
            .collect()
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(&self.select_count_statement())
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
        let (id, payload) = self.encode_record(&entity)?;
        let statement = self.upsert_statement();
        sqlx::query(&statement)
            .bind(id)
            .bind(payload)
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
        let statement = self.delete_statement();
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

pub(crate) fn is_valid_table_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !name
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("sqlite_"))
}

pub(crate) fn map_sqlx_error(error: sqlx::Error) -> RepositoryError {
    storage_error("SQLite repository query failed", error)
}

/// Conservative SQLite batch size below the default host-parameter limit.
pub(crate) const SQLITE_ID_BATCH_SIZE: usize = 400;

pub(crate) fn sqlite_id_batch_values_placeholder(count: usize) -> String {
    (0..count)
        .map(|position| format!("(?, {position})"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn sqlite_anonymous_placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

pub(crate) fn sqlite_id_pairs_placeholder(count: usize) -> String {
    vec!["(?, ?)"; count].join(", ")
}

pub(crate) fn sqlite_page_bindings(request: PageRequest) -> Result<(i64, i64), RepositoryError> {
    let limit = i64::try_from(request.limit()).map_err(|_| {
        RepositoryError::Storage("SQLite page limit is outside the supported range".to_owned())
    })?;
    let offset = i64::try_from(request.offset()).map_err(|_| {
        RepositoryError::Storage("SQLite page offset is outside the supported range".to_owned())
    })?;
    Ok((limit, offset))
}

pub(crate) fn sqlite_count_to_usize(count: i64) -> Result<usize, RepositoryError> {
    usize::try_from(count).map_err(|_| {
        RepositoryError::Storage("SQLite row count is outside the supported range".to_owned())
    })
}

pub(crate) fn sqlite_rows_affected_to_usize(rows_affected: u64) -> Result<usize, RepositoryError> {
    usize::try_from(rows_affected).map_err(|_| {
        RepositoryError::Storage(
            "SQLite changed-row count is outside the supported range".to_owned(),
        )
    })
}

impl From<SqlxError> for RepositoryError {
    fn from(error: SqlxError) -> Self {
        storage_error("SQLite transaction failed", error)
    }
}

fn storage_error(context: &str, error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Storage(format!("{context}: {error}"))
}

/// Errors constructing a SQLite repository.
#[derive(Debug, Error)]
pub enum SqliteRepositoryError {
    /// The table name is not a safe, supported SQLite identifier.
    #[error("invalid SQLite repository table name `{0}`")]
    InvalidTableName(String),
    /// A mapped column name is not a safe, supported SQLite identifier.
    #[error("invalid SQLite repository column name `{0}`")]
    InvalidColumnName(String),
    /// The mapping declares the same column more than once.
    #[error("duplicate SQLite repository column `{0}`")]
    DuplicateColumn(String),
    /// The SQLite table could not be created or accessed.
    #[error(transparent)]
    Sqlx(#[from] SqlxError),
}

#[cfg(test)]
mod tests {
    use super::{SqliteJsonRepository, SqliteRepositoryError, SQLITE_ID_BATCH_SIZE};
    use crate::{Entity, PageRequest, Repository, RepositoryError, SqliteDatabase};
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Record {
        id: String,
        label: String,
    }

    impl Entity<String> for Record {
        fn id(&self) -> String {
            self.id.clone()
        }
    }

    async fn database() -> SqliteDatabase {
        SqliteDatabase::connect("sqlite::memory:", 4)
            .await
            .expect("open in-memory SQLite")
    }

    #[test]
    fn builds_anonymous_placeholders_for_bounded_statements() {
        use super::{sqlite_anonymous_placeholders, sqlite_id_pairs_placeholder};

        assert_eq!(sqlite_anonymous_placeholders(1), "?");
        assert_eq!(sqlite_anonymous_placeholders(3), "?, ?, ?");
        assert_eq!(
            sqlite_anonymous_placeholders(SQLITE_ID_BATCH_SIZE)
                .matches('?')
                .count(),
            SQLITE_ID_BATCH_SIZE
        );
        assert_eq!(sqlite_id_pairs_placeholder(2), "(?, ?), (?, ?)");
        assert_eq!(
            sqlite_id_pairs_placeholder(SQLITE_ID_BATCH_SIZE)
                .matches('?')
                .count(),
            SQLITE_ID_BATCH_SIZE * 2
        );
    }

    #[tokio::test]
    async fn sqlite_json_repository_performs_crud_and_upsert() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database, "records")
            .await
            .expect("create SQLite repository");
        let alpha = Record {
            id: "alpha".to_owned(),
            label: "first".to_owned(),
        };
        let zeta = Record {
            id: "zeta".to_owned(),
            label: "last".to_owned(),
        };
        let updated_alpha = Record {
            id: "alpha".to_owned(),
            label: "updated".to_owned(),
        };

        assert_eq!(repository.table_name(), "records");
        assert_eq!(repository.find_by_id(&alpha.id).await.expect("find"), None);
        assert_eq!(
            repository.save(alpha.clone()).await.expect("insert alpha"),
            Record {
                id: "alpha".to_owned(),
                label: "first".to_owned(),
            }
        );
        repository.save(zeta.clone()).await.expect("insert zeta");
        repository
            .save(updated_alpha.clone())
            .await
            .expect("upsert alpha");

        assert_eq!(
            repository
                .find_by_id(&updated_alpha.id)
                .await
                .expect("find updated alpha"),
            Some(updated_alpha.clone())
        );
        assert_eq!(
            repository.find_all().await.expect("list entities"),
            vec![updated_alpha, zeta]
        );
        assert!(repository
            .delete_by_id(&"alpha".to_owned())
            .await
            .expect("delete alpha"));
        assert!(!repository
            .delete_by_id(&"alpha".to_owned())
            .await
            .expect("delete missing alpha"));
        assert_eq!(
            repository
                .find_all()
                .await
                .expect("list after delete")
                .len(),
            1
        );
        assert_eq!(repository.delete_all().await.expect("delete all"), 1);
        assert_eq!(repository.count().await.expect("count after delete-all"), 0);
        assert_eq!(repository.delete_all().await.expect("delete empty"), 0);
    }

    #[tokio::test]
    async fn sqlite_json_repository_saves_batches_and_upserts_existing_ids() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database, "records")
            .await
            .expect("create SQLite repository");
        let first = Record {
            id: "alpha".to_owned(),
            label: "first".to_owned(),
        };
        let second = Record {
            id: "beta".to_owned(),
            label: "second".to_owned(),
        };
        let updated_first = Record {
            id: "alpha".to_owned(),
            label: "updated".to_owned(),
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
                .find_all_by_id(vec![
                    second.id.clone(),
                    "missing".to_owned(),
                    first.id.clone(),
                    second.id.clone(),
                ])
                .await
                .expect("find requested IDs"),
            vec![second.clone(), updated_first.clone(), second.clone()]
        );
        assert_eq!(
            repository
                .exists_all_by_id(vec![
                    second.id.clone(),
                    "missing".to_owned(),
                    first.id.clone(),
                    second.id.clone(),
                ])
                .await
                .expect("check requested IDs"),
            vec![true, false, true, true]
        );
        assert!(repository
            .exists_any_by_id(vec![
                "missing".to_owned(),
                second.id.clone(),
                first.id.clone(),
            ])
            .await
            .expect("check whether any requested ID exists"));
        assert!(!repository
            .exists_any_by_id(vec!["missing".to_owned()])
            .await
            .expect("check only missing IDs"));
        assert!(!repository
            .exists_any_by_id(Vec::new())
            .await
            .expect("check empty ID list"));
        let mut boundary_ids = vec!["missing".to_owned(); SQLITE_ID_BATCH_SIZE + 1];
        boundary_ids[SQLITE_ID_BATCH_SIZE - 1] = second.id.clone();
        boundary_ids[SQLITE_ID_BATCH_SIZE] = first.id.clone();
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
        let mut boundary_existence_ids = vec!["missing".to_owned(); SQLITE_ID_BATCH_SIZE + 1];
        boundary_existence_ids[SQLITE_ID_BATCH_SIZE - 1] = second.id.clone();
        boundary_existence_ids[SQLITE_ID_BATCH_SIZE] = first.id.clone();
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
        let mut any_boundary_ids = vec!["missing".to_owned(); SQLITE_ID_BATCH_SIZE + 1];
        any_boundary_ids[SQLITE_ID_BATCH_SIZE] = first.id.clone();
        assert!(repository
            .exists_any_by_id(any_boundary_ids)
            .await
            .expect("find an existing ID in a later SQLite chunk"));
        assert!(repository
            .save_all(Vec::new())
            .await
            .expect("save empty batch")
            .is_empty());
        assert_eq!(repository.count().await.expect("count records"), 2);
        assert_eq!(
            repository
                .find_by_id(&updated_first.id)
                .await
                .expect("find updated record"),
            Some(updated_first)
        );
    }

    #[tokio::test]
    async fn sqlite_json_save_all_rolls_back_when_a_write_fails() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database.clone(), "records")
            .await
            .expect("create SQLite repository");
        database
            .execute(
                "CREATE TRIGGER reject_record BEFORE INSERT ON records \
                 WHEN NEW.id = 'rejected' BEGIN \
                 SELECT RAISE(ABORT, 'planned batch failure'); END",
            )
            .await
            .expect("create rejecting trigger");

        let accepted = Record {
            id: "accepted".to_owned(),
            label: "first write".to_owned(),
        };
        let rejected = Record {
            id: "rejected".to_owned(),
            label: "failing write".to_owned(),
        };
        assert!(matches!(
            repository.save_all(vec![accepted, rejected]).await,
            Err(RepositoryError::Storage(_))
        ));
        assert_eq!(repository.count().await.expect("count after rollback"), 0);
    }

    #[tokio::test]
    async fn sqlite_json_save_all_writes_batches_across_query_chunks() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database, "records")
            .await
            .expect("create SQLite repository");
        let records = (0..=SQLITE_ID_BATCH_SIZE)
            .map(|index| Record {
                id: format!("chunked_{index}"),
                label: format!("payload {index}"),
            })
            .collect::<Vec<_>>();
        let saved = repository
            .save_all(records)
            .await
            .expect("save records across chunks");
        assert_eq!(saved.len(), SQLITE_ID_BATCH_SIZE + 1);
        assert_eq!(
            repository.count().await.expect("count saved records"),
            SQLITE_ID_BATCH_SIZE + 1
        );
        assert_eq!(
            repository
                .find_by_id(&format!("chunked_{SQLITE_ID_BATCH_SIZE}"))
                .await
                .expect("find record from the last chunk")
                .expect("record from the last chunk exists")
                .label,
            format!("payload {SQLITE_ID_BATCH_SIZE}")
        );
        repository
            .save_all(vec![
                Record {
                    id: "chunked_0".to_owned(),
                    label: "stale".to_owned(),
                },
                Record {
                    id: "chunked_0".to_owned(),
                    label: "fresh".to_owned(),
                },
            ])
            .await
            .expect("upsert repeated identifiers");
        assert_eq!(
            repository
                .find_by_id(&"chunked_0".to_owned())
                .await
                .expect("find repeated identifier")
                .expect("repeated identifier exists")
                .label,
            "fresh"
        );
        assert_eq!(
            repository.count().await.expect("count after upserts"),
            SQLITE_ID_BATCH_SIZE + 1
        );
    }

    #[tokio::test]
    async fn sqlite_json_repository_deletes_batches_and_counts_removed_ids() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database, "records")
            .await
            .expect("create SQLite repository");
        let records = vec![
            Record {
                id: "alpha".to_owned(),
                label: "first".to_owned(),
            },
            Record {
                id: "beta".to_owned(),
                label: "second".to_owned(),
            },
        ];
        repository.save_all(records).await.expect("seed records");

        assert_eq!(
            repository
                .delete_all_by_id(vec![
                    "alpha".to_owned(),
                    "missing".to_owned(),
                    "beta".to_owned(),
                    "alpha".to_owned(),
                ])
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

        let boundary_records = (0..=SQLITE_ID_BATCH_SIZE)
            .map(|index| Record {
                id: format!("boundary_{index}"),
                label: "chunk filler".to_owned(),
            })
            .collect::<Vec<_>>();
        repository
            .save_all(boundary_records)
            .await
            .expect("seed records across delete chunks");
        let mut delete_ids = (0..=SQLITE_ID_BATCH_SIZE)
            .map(|index| format!("boundary_{index}"))
            .collect::<Vec<_>>();
        delete_ids.push("missing".to_owned());
        delete_ids.push("boundary_0".to_owned());
        assert_eq!(
            repository
                .delete_all_by_id(delete_ids)
                .await
                .expect("delete IDs across chunks"),
            SQLITE_ID_BATCH_SIZE + 1
        );
        assert_eq!(repository.count().await.expect("count after chunked deletes"), 0);
    }

    #[tokio::test]
    async fn sqlite_json_delete_all_by_id_rolls_back_when_a_delete_fails() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database.clone(), "records")
            .await
            .expect("create SQLite repository");
        let records = vec![
            Record {
                id: "accepted".to_owned(),
                label: "first".to_owned(),
            },
            Record {
                id: "rejected".to_owned(),
                label: "second".to_owned(),
            },
        ];
        repository.save_all(records).await.expect("seed records");
        database
            .execute(
                "CREATE TRIGGER reject_delete BEFORE DELETE ON records \
                 WHEN OLD.id = 'rejected' BEGIN \
                 SELECT RAISE(ABORT, 'planned batch delete failure'); END",
            )
            .await
            .expect("create rejecting trigger");

        assert!(matches!(
            repository
                .delete_all_by_id(vec!["accepted".to_owned(), "rejected".to_owned()])
                .await,
            Err(RepositoryError::Storage(_))
        ));
        assert_eq!(repository.count().await.expect("count after rollback"), 2);
    }

    #[tokio::test]
    async fn sqlite_json_repository_pages_by_binary_identifier_order() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database, "records")
            .await
            .expect("create SQLite repository");
        for id in ["zeta", "gamma", "alpha"] {
            repository
                .save(Record {
                    id: id.to_owned(),
                    label: id.to_owned(),
                })
                .await
                .expect("insert record");
        }

        let first = repository
            .find_page(PageRequest::new(0, 2).expect("first page"))
            .await
            .expect("read first page");
        assert_eq!(
            first
                .items
                .iter()
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "gamma"]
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
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            vec!["zeta"]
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
    async fn sqlite_json_repository_checks_existence_without_decoding_payloads() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database.clone(), "records")
            .await
            .expect("create SQLite repository");
        let record = Record {
            id: "present".to_owned(),
            label: "stored".to_owned(),
        };
        repository
            .save(record.clone())
            .await
            .expect("insert record");
        database
            .execute("UPDATE records SET payload = 'not-json' WHERE id = 'present'")
            .await
            .expect("corrupt payload");

        assert_eq!(repository.count().await.expect("count stored key"), 1);
        assert!(repository
            .exists_by_id(&record.id)
            .await
            .expect("key exists despite corrupted payload"));
        assert!(!repository
            .exists_by_id(&"missing".to_owned())
            .await
            .expect("missing key does not exist"));
        assert_eq!(
            repository
                .exists_all_by_id(vec![
                    record.id.clone(),
                    "missing".to_owned(),
                    record.id.clone()
                ])
                .await
                .expect("batch keys exist despite corrupted payload"),
            vec![true, false, true]
        );
        assert!(repository
            .exists_any_by_id(vec!["missing".to_owned(), record.id.clone()])
            .await
            .expect("batch keys exist despite corrupted payload"));
        assert!(!repository
            .exists_any_by_id(Vec::new())
            .await
            .expect("empty ID list cannot match"));
        assert!(matches!(
            repository.find_by_id(&record.id).await,
            Err(RepositoryError::Storage(_))
        ));
    }

    #[tokio::test]
    async fn repository_operations_participate_in_sqlite_transactions() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database.clone(), "records")
            .await
            .expect("create SQLite repository");
        let record = Record {
            id: "transactional".to_owned(),
            label: "pending".to_owned(),
        };

        let mut rolled_back = database.begin().await.expect("begin rollback transaction");
        repository
            .save_in_transaction(&mut rolled_back, record.clone())
            .await
            .expect("insert inside transaction");
        assert_eq!(
            repository
                .count_in_transaction(&mut rolled_back)
                .await
                .expect("count inside transaction"),
            1
        );
        assert!(repository
            .exists_by_id_in_transaction(&mut rolled_back, &record.id)
            .await
            .expect("check key inside transaction"));
        assert!(!repository
            .exists_by_id_in_transaction(&mut rolled_back, &"missing".to_owned())
            .await
            .expect("check missing key inside transaction"));
        assert_eq!(
            repository
                .find_by_id_in_transaction(&mut rolled_back, &record.id)
                .await
                .expect("read inside transaction"),
            Some(record.clone())
        );
        assert_eq!(
            repository
                .find_all_by_id_in_transaction(
                    &mut rolled_back,
                    vec![record.id.clone(), "missing".to_owned(), record.id.clone()],
                )
                .await
                .expect("find IDs inside transaction"),
            vec![record.clone(), record.clone()]
        );
        assert_eq!(
            repository
                .exists_all_by_id_in_transaction(
                    &mut rolled_back,
                    vec![record.id.clone(), "missing".to_owned(), record.id.clone()],
                )
                .await
                .expect("check IDs inside transaction"),
            vec![true, false, true]
        );
        assert!(repository
            .exists_any_by_id_in_transaction(
                &mut rolled_back,
                vec!["missing".to_owned(), record.id.clone()],
            )
            .await
            .expect("check whether any ID exists in transaction"));
        assert!(!repository
            .exists_any_by_id_in_transaction(&mut rolled_back, vec!["missing".to_owned()])
            .await
            .expect("check only missing IDs in transaction"));
        assert!(!repository
            .exists_any_by_id_in_transaction(&mut rolled_back, Vec::new())
            .await
            .expect("check empty IDs in transaction"));
        let transaction_page = repository
            .find_page_in_transaction(
                &mut rolled_back,
                PageRequest::new(0, 1).expect("transaction page"),
            )
            .await
            .expect("read page inside transaction");
        assert_eq!(transaction_page.items, vec![record.clone()]);
        assert_eq!(transaction_page.total, 1);
        let second_record = Record {
            id: "transactional-second".to_owned(),
            label: "second".to_owned(),
        };
        assert_eq!(
            repository
                .save_all_in_transaction(&mut rolled_back, vec![second_record.clone()])
                .await
                .expect("save batch in transaction"),
            vec![second_record.clone()]
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut rolled_back)
                .await
                .expect("count batch in transaction"),
            2
        );
        assert_eq!(
            repository
                .delete_all_by_id_in_transaction(&mut rolled_back, vec![second_record.id.clone()],)
                .await
                .expect("delete batch in transaction"),
            1
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut rolled_back)
                .await
                .expect("count after transaction batch delete"),
            1
        );
        assert_eq!(
            repository
                .delete_all_in_transaction(&mut rolled_back)
                .await
                .expect("delete all inside transaction"),
            1
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut rolled_back)
                .await
                .expect("count after transaction delete-all"),
            0
        );
        rolled_back.rollback().await.expect("rollback transaction");
        assert_eq!(repository.count().await.expect("count after rollback"), 0);
        assert_eq!(
            repository
                .find_by_id(&record.id)
                .await
                .expect("read after rollback"),
            None
        );

        let mut committed = database.begin().await.expect("begin commit transaction");
        repository
            .save_in_transaction(&mut committed, record.clone())
            .await
            .expect("insert in transaction");
        committed.commit().await.expect("commit transaction");
        assert_eq!(
            repository
                .find_by_id(&record.id)
                .await
                .expect("read committed entity"),
            Some(record)
        );
    }

    #[tokio::test]
    async fn rejects_unsafe_table_names_before_creating_sql() {
        let database = database().await;
        let result =
            SqliteJsonRepository::<Record, String>::new(database, "records; DROP TABLE users;--")
                .await;

        assert!(matches!(
            result,
            Err(SqliteRepositoryError::InvalidTableName(_))
        ));
    }

    #[tokio::test]
    async fn reports_corrupted_payloads_and_identifier_mismatches() {
        let database = database().await;
        let repository = SqliteJsonRepository::<Record, String>::new(database.clone(), "records")
            .await
            .expect("create SQLite repository");
        let record = Record {
            id: "expected".to_owned(),
            label: "valid".to_owned(),
        };
        repository.save(record).await.expect("insert record");
        let corrupt_payload_update = concat!(
            "UPDATE \"records\" SET \"payload\" = ",
            "'{\"id\":\"different\",\"label\":\"tampered\"}' ",
            "WHERE \"id\" = 'expected'"
        );
        database
            .execute(corrupt_payload_update)
            .await
            .expect("tamper with stored payload");

        assert!(matches!(
            repository.find_by_id(&"expected".to_owned()).await,
            Err(RepositoryError::Storage(_))
        ));
    }
}
