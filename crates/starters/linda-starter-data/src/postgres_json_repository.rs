use crate::sqlx_json_repository::{
    canonical_id, collapse_batch_rows, deserialize_json, entity_id, is_valid_table_name,
    map_repository_error, map_sqlx_error, numbered_placeholders, numbered_value_pairs,
    serialize_json, SqlxJsonRepositoryError, SQLX_JSON_ID_BATCH_SIZE,
};
use crate::{Entity, Page, PageRequest, PostgresDatabase, Repository, RepositoryError};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sqlx::{Postgres, Transaction};
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;

/// A SQLx repository that stores serialized entities in PostgreSQL text payloads.
///
/// The repository creates its table on construction. IDs are stored as stable,
/// case-sensitive text keys (up to 512 UTF-8 bytes); payloads are JSON text.
/// `find_all` orders IDs using PostgreSQL's deterministic `C` collation. This
/// document-style adapter complements direct SQL through [`PostgresDatabase::pool`].
pub struct PostgresJsonRepository<T, Id> {
    database: PostgresDatabase,
    table_name: String,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for PostgresJsonRepository<T, Id> {
    fn clone(&self) -> Self {
        Self {
            database: self.database.clone(),
            table_name: self.table_name.clone(),
            entity: PhantomData,
        }
    }
}

impl<T, Id> PostgresJsonRepository<T, Id> {
    /// Creates the JSON table if necessary and returns a repository for it.
    ///
    /// Table names must be ASCII identifiers no longer than PostgreSQL's
    /// 63-byte identifier limit. The reserved `pg_` prefix is rejected.
    pub async fn new(
        database: PostgresDatabase,
        table_name: impl Into<String>,
    ) -> Result<Self, SqlxJsonRepositoryError> {
        let table_name = table_name.into();
        if !is_valid_table_name(&table_name, 63, Some("pg_")) {
            return Err(SqlxJsonRepositoryError::InvalidTableName(table_name));
        }
        let statement = format!(
            "CREATE TABLE IF NOT EXISTS \"{table_name}\" (\
                \"id\" VARCHAR(512) COLLATE \"C\" NOT NULL PRIMARY KEY, \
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

    /// Returns the validated PostgreSQL table name.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }
}

impl<T, Id> PostgresJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    fn select_by_id_statement(&self) -> String {
        format!(
            "SELECT \"payload\" FROM \"{}\" WHERE \"id\" = $1",
            self.table_name
        )
    }

    fn select_all_statement(&self) -> String {
        format!(
            "SELECT \"payload\" FROM \"{}\" ORDER BY \"id\"",
            self.table_name
        )
    }

    fn select_count_statement(&self) -> String {
        format!("SELECT COUNT(*) FROM \"{}\"", self.table_name)
    }

    fn select_page_statement(&self) -> String {
        format!(
            "SELECT \"payload\" FROM \"{}\" ORDER BY \"id\" LIMIT $1 OFFSET $2",
            self.table_name
        )
    }

    fn exists_by_id_statement(&self) -> String {
        format!(
            "SELECT \"id\" FROM \"{}\" WHERE \"id\" = $1",
            self.table_name
        )
    }

    fn select_by_ids_statement(&self, count: usize) -> String {
        let placeholders = numbered_placeholders(count);
        format!(
            "SELECT \"id\", \"payload\" FROM \"{}\" WHERE \"id\" IN ({placeholders})",
            self.table_name
        )
    }

    fn select_ids_by_ids_statement(&self, count: usize) -> String {
        let placeholders = numbered_placeholders(count);
        format!(
            "SELECT \"id\" FROM \"{}\" WHERE \"id\" IN ({placeholders})",
            self.table_name
        )
    }

    async fn fetch_payloads_by_ids(
        &self,
        ids: &[String],
    ) -> Result<HashMap<String, String>, RepositoryError> {
        let mut payloads = HashMap::with_capacity(ids.len());
        for batch in ids.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let statement = self.select_by_ids_statement(batch.len());
            let mut query = sqlx::query_as::<_, (String, String)>(&statement);
            for id in batch {
                query = query.bind(id.clone());
            }
            let rows = query
                .fetch_all(self.database.pool())
                .await
                .map_err(|error| map_sqlx_error("PostgreSQL", "batch query", error))?;
            payloads.extend(rows);
        }
        Ok(payloads)
    }

    async fn fetch_existing_ids(&self, ids: &[String]) -> Result<HashSet<String>, RepositoryError> {
        let mut existing = HashSet::with_capacity(ids.len());
        for batch in ids.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let statement = self.select_ids_by_ids_statement(batch.len());
            let mut query = sqlx::query_scalar::<_, String>(&statement);
            for id in batch {
                query = query.bind(id.clone());
            }
            let found = query
                .fetch_all(self.database.pool())
                .await
                .map_err(|error| map_sqlx_error("PostgreSQL", "batch existence query", error))?;
            existing.extend(found);
        }
        Ok(existing)
    }

    fn upsert_statement(&self) -> String {
        format!(
            "INSERT INTO \"{}\" (\"id\", \"payload\") VALUES ($1, $2) \
             ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = EXCLUDED.\"payload\"",
            self.table_name
        )
    }

    fn upsert_batch_statement(&self, count: usize) -> String {
        let value_pairs = numbered_value_pairs(count);
        format!(
            "INSERT INTO \"{}\" (\"id\", \"payload\") VALUES {value_pairs} \
             ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = EXCLUDED.\"payload\"",
            self.table_name
        )
    }

    fn delete_by_id_statement(&self) -> String {
        format!("DELETE FROM \"{}\" WHERE \"id\" = $1", self.table_name)
    }

    fn delete_by_ids_statement(&self, count: usize) -> String {
        let placeholders = numbered_placeholders(count);
        format!(
            "DELETE FROM \"{}\" WHERE \"id\" IN ({placeholders})",
            self.table_name
        )
    }

    fn delete_all_statement(&self) -> String {
        format!("DELETE FROM \"{}\"", self.table_name)
    }

    fn count_to_usize(count: i64) -> Result<usize, RepositoryError> {
        usize::try_from(count).map_err(|_| {
            map_repository_error(
                "PostgreSQL",
                "count",
                "row count is outside the supported range",
            )
        })
    }

    fn rows_affected_to_usize(rows_affected: u64) -> Result<usize, RepositoryError> {
        usize::try_from(rows_affected).map_err(|_| {
            map_repository_error(
                "PostgreSQL",
                "delete",
                "affected-row count is outside the supported range",
            )
        })
    }

    async fn fetch_payloads_by_ids_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        ids: &[String],
    ) -> Result<HashMap<String, String>, RepositoryError> {
        let mut payloads = HashMap::with_capacity(ids.len());
        for batch in ids.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let statement = self.select_by_ids_statement(batch.len());
            let mut query = sqlx::query_as::<_, (String, String)>(&statement);
            for id in batch {
                query = query.bind(id.clone());
            }
            let rows = query
                .fetch_all(&mut **transaction)
                .await
                .map_err(|error| map_sqlx_error("PostgreSQL", "batch query", error))?;
            payloads.extend(rows);
        }
        Ok(payloads)
    }

    async fn fetch_existing_ids_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        ids: &[String],
    ) -> Result<HashSet<String>, RepositoryError> {
        let mut existing = HashSet::with_capacity(ids.len());
        for batch in ids.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let statement = self.select_ids_by_ids_statement(batch.len());
            let mut query = sqlx::query_scalar::<_, String>(&statement);
            for id in batch {
                query = query.bind(id.clone());
            }
            let found = query
                .fetch_all(&mut **transaction)
                .await
                .map_err(|error| map_sqlx_error("PostgreSQL", "batch existence query", error))?;
            existing.extend(found);
        }
        Ok(existing)
    }

    /// Finds an entity using the supplied PostgreSQL transaction.
    pub async fn find_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        id: &Id,
    ) -> Result<Option<T>, RepositoryError> {
        let id = canonical_id(id, "PostgreSQL")?;
        let payload = sqlx::query_scalar::<_, String>(&self.select_by_id_statement())
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "query", error))?;
        payload
            .map(|payload| deserialize_json(&payload, "PostgreSQL"))
            .transpose()
    }

    /// Finds matching entities in request order using the supplied transaction.
    ///
    /// Missing IDs are omitted and repeated IDs produce repeated entities.
    pub async fn find_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        ids: Vec<Id>,
    ) -> Result<Vec<T>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let keys = ids
            .iter()
            .map(|id| canonical_id(id, "PostgreSQL"))
            .collect::<Result<Vec<_>, _>>()?;
        let payloads = self
            .fetch_payloads_by_ids_in_transaction(transaction, &keys)
            .await?;
        let mut entities = Vec::with_capacity(keys.len());
        for id in keys {
            if let Some(payload) = payloads.get(&id) {
                entities.push(deserialize_json(payload, "PostgreSQL")?);
            }
        }
        Ok(entities)
    }

    /// Lists all entities using the supplied PostgreSQL transaction.
    pub async fn find_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
    ) -> Result<Vec<T>, RepositoryError> {
        let payloads = sqlx::query_scalar::<_, String>(&self.select_all_statement())
            .fetch_all(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "query", error))?;
        payloads
            .iter()
            .map(|payload| deserialize_json(payload, "PostgreSQL"))
            .collect()
    }

    /// Checks for an entity using the supplied PostgreSQL transaction.
    pub async fn exists_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let id = canonical_id(id, "PostgreSQL")?;
        let found = sqlx::query_scalar::<_, String>(&self.exists_by_id_statement())
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "existence query", error))?;
        Ok(found.is_some())
    }

    /// Checks each requested ID inside the supplied transaction, preserving input order.
    ///
    /// Missing IDs yield `false`, and repeated IDs produce repeated results.
    pub async fn exists_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        ids: Vec<Id>,
    ) -> Result<Vec<bool>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let keys = ids
            .iter()
            .map(|id| canonical_id(id, "PostgreSQL"))
            .collect::<Result<Vec<_>, _>>()?;
        let existing = self
            .fetch_existing_ids_in_transaction(transaction, &keys)
            .await?;
        Ok(keys.iter().map(|id| existing.contains(id)).collect())
    }

    /// Returns whether any requested ID exists inside the supplied transaction.
    ///
    /// IDs are checked in bounded chunks and the search stops at the first match.
    pub async fn exists_any_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        ids: Vec<Id>,
    ) -> Result<bool, RepositoryError> {
        for batch in ids.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let mut keys = Vec::with_capacity(batch.len());
            for id in batch {
                match canonical_id(id, "PostgreSQL") {
                    Ok(key) => keys.push(key),
                    Err(error) => {
                        if !keys.is_empty()
                            && !self
                                .fetch_existing_ids_in_transaction(transaction, &keys)
                                .await?
                                .is_empty()
                        {
                            return Ok(true);
                        }
                        return Err(error);
                    }
                }
            }
            if !self
                .fetch_existing_ids_in_transaction(transaction, &keys)
                .await?
                .is_empty()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Counts entities using the supplied PostgreSQL transaction.
    pub async fn count_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
    ) -> Result<usize, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(&self.select_count_statement())
            .fetch_one(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "count", error))?;
        Self::count_to_usize(count)
    }

    /// Returns a page using the supplied PostgreSQL transaction.
    pub async fn find_page_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        request: PageRequest,
    ) -> Result<Page<T>, RepositoryError> {
        let limit = i64::try_from(request.limit()).map_err(|_| {
            map_repository_error(
                "PostgreSQL",
                "pagination",
                "page limit is outside the supported range",
            )
        })?;
        let offset = i64::try_from(request.offset()).map_err(|_| {
            map_repository_error(
                "PostgreSQL",
                "pagination",
                "page offset is outside the supported range",
            )
        })?;
        let total = self.count_in_transaction(transaction).await?;
        let payloads = sqlx::query_scalar::<_, String>(&self.select_page_statement())
            .bind(limit)
            .bind(offset)
            .fetch_all(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "pagination", error))?;
        let items = payloads
            .iter()
            .map(|payload| deserialize_json(payload, "PostgreSQL"))
            .collect::<Result<Vec<T>, _>>()?;
        Ok(Page {
            items,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    /// Inserts or replaces an entity inside the supplied transaction.
    pub async fn save_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        entity: T,
    ) -> Result<T, RepositoryError> {
        let id = entity_id(&entity, "PostgreSQL")?;
        let payload = serialize_json(&entity, "PostgreSQL")?;
        sqlx::query(&self.upsert_statement())
            .bind(id)
            .bind(payload)
            .execute(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "upsert", error))?;
        Ok(entity)
    }

    /// Saves a batch using the supplied PostgreSQL transaction.
    ///
    /// All payloads are serialized before the first write, and the upserts are
    /// grouped into bounded multi-row statements that collapse repeated IDs.
    /// The caller owns the transaction and must roll it back if a later SQL
    /// statement fails.
    pub async fn save_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        entities: Vec<T>,
    ) -> Result<Vec<T>, RepositoryError> {
        for batch in entities.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let rows = collapse_batch_rows(batch, |entity| {
                let id = entity_id(entity, "PostgreSQL")?;
                let payload = serialize_json(entity, "PostgreSQL")?;
                Ok((id, payload))
            })?;
            let statement = self.upsert_batch_statement(rows.len());
            let mut query = sqlx::query(&statement);
            for (id, payload) in rows {
                query = query.bind(id).bind(payload);
            }
            query
                .execute(&mut **transaction)
                .await
                .map_err(|error| map_sqlx_error("PostgreSQL", "batch upsert", error))?;
        }
        Ok(entities)
    }

    /// Deletes an entity inside the supplied transaction.
    pub async fn delete_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let id = canonical_id(id, "PostgreSQL")?;
        let result = sqlx::query(&self.delete_by_id_statement())
            .bind(id)
            .execute(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "delete", error))?;
        Ok(result.rows_affected() > 0)
    }

    /// Deletes all entities using the supplied PostgreSQL transaction.
    pub async fn delete_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
    ) -> Result<usize, RepositoryError> {
        let result = sqlx::query(&self.delete_all_statement())
            .execute(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "delete all", error))?;
        Self::rows_affected_to_usize(result.rows_affected())
    }

    /// Deletes several entities using the supplied PostgreSQL transaction.
    ///
    /// Missing or repeated IDs do not increase the returned count. All IDs are
    /// validated before the first write, and each chunk is deleted with one
    /// bounded `IN` statement. If a delete fails, the caller owns the
    /// transaction and must roll it back.
    pub async fn delete_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        ids: Vec<Id>,
    ) -> Result<usize, RepositoryError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let keys = ids
            .iter()
            .map(|id| canonical_id(id, "PostgreSQL"))
            .collect::<Result<Vec<_>, _>>()?;
        let mut deleted = 0_usize;
        for batch in keys.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let statement = self.delete_by_ids_statement(batch.len());
            let mut query = sqlx::query(&statement);
            for id in batch {
                query = query.bind(id.clone());
            }
            let result = query
                .execute(&mut **transaction)
                .await
                .map_err(|error| map_sqlx_error("PostgreSQL", "batch delete", error))?;
            let affected = Self::rows_affected_to_usize(result.rows_affected())?;
            deleted = deleted.checked_add(affected).ok_or_else(|| {
                map_repository_error("PostgreSQL", "batch delete", "affected-row count overflow")
            })?;
        }
        Ok(deleted)
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for PostgresJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        let id = canonical_id(id, "PostgreSQL")?;
        let payload = sqlx::query_scalar::<_, String>(&self.select_by_id_statement())
            .bind(id)
            .fetch_optional(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "query", error))?;
        payload
            .map(|payload| deserialize_json(&payload, "PostgreSQL"))
            .transpose()
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let id = canonical_id(id, "PostgreSQL")?;
        let found = sqlx::query_scalar::<_, String>(&self.exists_by_id_statement())
            .bind(id)
            .fetch_optional(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "existence query", error))?;
        Ok(found.is_some())
    }

    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let keys = ids
            .iter()
            .map(|id| canonical_id(id, "PostgreSQL"))
            .collect::<Result<Vec<_>, _>>()?;
        let existing = self.fetch_existing_ids(&keys).await?;
        Ok(keys.iter().map(|id| existing.contains(id)).collect())
    }

    async fn exists_any_by_id(&self, ids: Vec<Id>) -> Result<bool, RepositoryError> {
        for batch in ids.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let mut keys = Vec::with_capacity(batch.len());
            for id in batch {
                match canonical_id(id, "PostgreSQL") {
                    Ok(key) => keys.push(key),
                    Err(error) => {
                        if !keys.is_empty() && !self.fetch_existing_ids(&keys).await?.is_empty() {
                            return Ok(true);
                        }
                        return Err(error);
                    }
                }
            }
            if !self.fetch_existing_ids(&keys).await?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        let payloads = sqlx::query_scalar::<_, String>(&self.select_all_statement())
            .fetch_all(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "query", error))?;
        payloads
            .iter()
            .map(|payload| deserialize_json(payload, "PostgreSQL"))
            .collect()
    }

    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let keys = ids
            .iter()
            .map(|id| canonical_id(id, "PostgreSQL"))
            .collect::<Result<Vec<_>, _>>()?;
        let payloads = self.fetch_payloads_by_ids(&keys).await?;
        let mut entities = Vec::with_capacity(keys.len());
        for id in keys {
            if let Some(payload) = payloads.get(&id) {
                entities.push(deserialize_json(payload, "PostgreSQL")?);
            }
        }
        Ok(entities)
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(&self.select_count_statement())
            .fetch_one(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "count", error))?;
        Self::count_to_usize(count)
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        let limit = i64::try_from(request.limit()).map_err(|_| {
            map_repository_error(
                "PostgreSQL",
                "pagination",
                "page limit is outside the supported range",
            )
        })?;
        let offset = i64::try_from(request.offset()).map_err(|_| {
            map_repository_error(
                "PostgreSQL",
                "pagination",
                "page offset is outside the supported range",
            )
        })?;
        let total = self.count().await?;
        let payloads = sqlx::query_scalar::<_, String>(&self.select_page_statement())
            .bind(limit)
            .bind(offset)
            .fetch_all(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "pagination", error))?;
        let items = payloads
            .iter()
            .map(|payload| deserialize_json(payload, "PostgreSQL"))
            .collect::<Result<Vec<T>, _>>()?;
        Ok(Page {
            items,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        let id = entity_id(&entity, "PostgreSQL")?;
        let payload = serialize_json(&entity, "PostgreSQL")?;
        sqlx::query(&self.upsert_statement())
            .bind(id)
            .bind(payload)
            .execute(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "upsert", error))?;
        Ok(entity)
    }

    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError> {
        if entities.is_empty() {
            return Ok(entities);
        }
        let mut transaction = self
            .database
            .begin()
            .await
            .map_err(|error| map_repository_error("PostgreSQL", "begin transaction", error))?;
        let saved = self
            .save_all_in_transaction(&mut transaction, entities)
            .await?;
        transaction
            .commit()
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "commit transaction", error))?;
        Ok(saved)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let id = canonical_id(id, "PostgreSQL")?;
        let result = sqlx::query(&self.delete_by_id_statement())
            .bind(id)
            .execute(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "delete", error))?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let result = sqlx::query(&self.delete_all_statement())
            .execute(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "delete all", error))?;
        Self::rows_affected_to_usize(result.rows_affected())
    }

    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut transaction = self
            .database
            .begin()
            .await
            .map_err(|error| map_repository_error("PostgreSQL", "begin transaction", error))?;
        let deleted = self
            .delete_all_by_id_in_transaction(&mut transaction, ids)
            .await?;
        transaction
            .commit()
            .await
            .map_err(|error| map_sqlx_error("PostgreSQL", "commit transaction", error))?;
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::{PostgresJsonRepository, SQLX_JSON_ID_BATCH_SIZE};
    use crate::{Entity, PageRequest, PostgresDatabase, Repository};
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

    fn unique_table_name() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};

        format!(
            "linda_json_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock after Unix epoch")
                .as_nanos()
        )
    }

    /// The two upserts are single statements: the line continuation in the
    /// literal has to vanish, because an escaped `\\` leaves a backslash in the
    /// SQL and PostgreSQL rejects it. Building the repository over a lazy pool
    /// needs no server, so a plain `cargo test` catches the regression -- the
    /// live tests only see it when `LINDA_TEST_POSTGRES_URL` is set.
    #[tokio::test]
    async fn upsert_statements_are_one_line_of_sql() {
        let repository = PostgresJsonRepository::<Record, String> {
            database: PostgresDatabase::from_pool(
                sqlx::postgres::PgPoolOptions::new()
                    .connect_lazy("postgres://linda:linda@127.0.0.1:5432/linda")
                    .expect("build a lazy pool"),
            ),
            table_name: "linda_json_records".to_owned(),
            entity: std::marker::PhantomData,
        };

        assert_eq!(
            repository.upsert_statement(),
            concat!(
                "INSERT INTO \"linda_json_records\" (\"id\", \"payload\") ",
                "VALUES ($1, $2) ",
                "ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = EXCLUDED.\"payload\""
            )
        );
        assert_eq!(
            repository.upsert_batch_statement(2),
            concat!(
                "INSERT INTO \"linda_json_records\" (\"id\", \"payload\") ",
                "VALUES ($1, $2), ($3, $4) ",
                "ON CONFLICT (\"id\") DO UPDATE SET \"payload\" = EXCLUDED.\"payload\""
            )
        );

        // The other builders come from the same kind of literal, so the whole set
        // is swept for the stray backslash the servers reject: a new builder with
        // the same slip fails here instead of at the first live run.
        let statements = [
            repository.select_by_id_statement(),
            repository.select_all_statement(),
            repository.select_count_statement(),
            repository.select_page_statement(),
            repository.exists_by_id_statement(),
            repository.select_by_ids_statement(2),
            repository.select_ids_by_ids_statement(2),
            repository.delete_by_id_statement(),
            repository.delete_by_ids_statement(2),
            repository.delete_all_statement(),
        ];
        for statement in statements {
            assert!(
                !statement.contains('\\'),
                "a literal backslash is not SQL: {statement}"
            );
        }
    }

    #[tokio::test]
    async fn postgresql_json_repository_implements_repository_operations() {
        let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
            return;
        };
        let database = PostgresDatabase::connect(&database_url, 3)
            .await
            .expect("connect to PostgreSQL test service");
        let table_name = unique_table_name();
        let repository =
            PostgresJsonRepository::<Record, String>::new(database.clone(), table_name.clone())
                .await
                .expect("create PostgreSQL JSON repository");
        let alpha = Record {
            id: "alpha".to_owned(),
            label: "first".to_owned(),
        };
        let beta = Record {
            id: "beta".to_owned(),
            label: "second".to_owned(),
        };
        let updated_alpha = Record {
            id: "alpha".to_owned(),
            label: "updated".to_owned(),
        };

        assert_eq!(repository.table_name(), table_name.as_str());
        assert!(repository
            .find_by_id(&alpha.id)
            .await
            .expect("find missing entity")
            .is_none());
        repository.save(alpha.clone()).await.expect("insert entity");
        repository
            .save(updated_alpha.clone())
            .await
            .expect("upsert entity");
        repository.save(beta).await.expect("insert beta");
        let uppercase_alpha = Record {
            id: "Alpha".to_owned(),
            label: "case-sensitive".to_owned(),
        };
        repository
            .save(uppercase_alpha.clone())
            .await
            .expect("insert case-sensitive key");
        assert_eq!(
            repository
                .find_by_id(&uppercase_alpha.id)
                .await
                .expect("find case-sensitive key"),
            Some(uppercase_alpha)
        );
        assert_eq!(
            repository
                .find_by_id(&alpha.id)
                .await
                .expect("find updated entity"),
            Some(updated_alpha)
        );
        assert_eq!(repository.count().await.expect("count entities"), 3);
        assert_eq!(
            repository
                .exists_all_by_id(vec![alpha.id.clone(), "missing".to_owned()])
                .await
                .expect("check identifiers"),
            vec![true, false]
        );
        let requested_ids = vec![
            "beta".to_owned(),
            "missing".to_owned(),
            "alpha".to_owned(),
            "Alpha".to_owned(),
            "beta".to_owned(),
        ];
        let requested_records = repository
            .find_all_by_id(requested_ids.clone())
            .await
            .expect("find entities by IDs");
        assert_eq!(
            requested_records
                .iter()
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            vec!["beta", "alpha", "Alpha", "beta"]
        );
        assert_eq!(
            repository
                .exists_all_by_id(requested_ids)
                .await
                .expect("check batch identifiers"),
            vec![true, false, true, true, true]
        );
        let mut ids_across_chunks = vec!["missing".to_owned(); SQLX_JSON_ID_BATCH_SIZE];
        ids_across_chunks.push("Alpha".to_owned());
        assert!(repository
            .exists_any_by_id(ids_across_chunks)
            .await
            .expect("check IDs across query chunks"));
        let existing_across_chunks = repository
            .exists_all_by_id(vec![alpha.id.clone(); SQLX_JSON_ID_BATCH_SIZE + 1])
            .await
            .expect("check all IDs across query chunks");
        assert_eq!(
            existing_across_chunks,
            vec![true; SQLX_JSON_ID_BATCH_SIZE + 1]
        );
        let repeated_records = repository
            .find_all_by_id(vec![alpha.id.clone(); SQLX_JSON_ID_BATCH_SIZE + 1])
            .await
            .expect("find repeated IDs across query chunks");
        assert_eq!(repeated_records.len(), SQLX_JSON_ID_BATCH_SIZE + 1);

        let mut failed_entities = (0..SQLX_JSON_ID_BATCH_SIZE)
            .map(|index| Record {
                id: format!("rollback_{index}"),
                label: "temporary".to_owned(),
            })
            .collect::<Vec<_>>();
        failed_entities.push(Record {
            id: "x".repeat(513),
            label: "oversized key".to_owned(),
        });
        let failed_batch = repository.save_all(failed_entities).await;
        assert!(failed_batch.is_err());
        assert_eq!(repository.count().await.expect("count after rollback"), 3);

        let batch = vec![
            Record {
                id: "gamma".to_owned(),
                label: "third".to_owned(),
            },
            Record {
                id: "delta".to_owned(),
                label: "fourth".to_owned(),
            },
        ];
        repository
            .save_all(batch)
            .await
            .expect("atomically save a batch");
        repository
            .save_all(vec![
                Record {
                    id: "gamma".to_owned(),
                    label: "stale".to_owned(),
                },
                Record {
                    id: "gamma".to_owned(),
                    label: "fresh".to_owned(),
                },
            ])
            .await
            .expect("collapse repeated identifiers in a batch");
        let collapsed = repository
            .find_by_id(&"gamma".to_owned())
            .await
            .expect("find collapsed identifier")
            .expect("collapsed identifier exists");
        assert_eq!(collapsed.label, "fresh");
        let page = repository
            .find_page(PageRequest::new(1, 2).expect("valid page request"))
            .await
            .expect("fetch page");
        assert_eq!(page.total, 5);
        assert_eq!(
            page.items
                .iter()
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "beta"]
        );
        let failed_delete = repository
            .delete_all_by_id(vec![alpha.id.clone(), "x".repeat(513)])
            .await;
        assert!(failed_delete.is_err());
        assert_eq!(repository.count().await.expect("count after rollback"), 5);
        assert_eq!(
            repository
                .delete_all_by_id(vec![alpha.id.clone(), "missing".to_owned(), alpha.id])
                .await
                .expect("delete selected records"),
            1
        );
        assert_eq!(repository.delete_all().await.expect("clear table"), 4);
        assert_eq!(repository.count().await.expect("count empty table"), 0);
        assert!(repository.find_by_id(&"x".repeat(513)).await.is_err());

        let mut spanning = (0..SQLX_JSON_ID_BATCH_SIZE)
            .map(|index| Record {
                id: format!("spanning_{index}"),
                label: "filler".to_owned(),
            })
            .collect::<Vec<_>>();
        spanning[0] = Record {
            id: "spanning".to_owned(),
            label: "stale".to_owned(),
        };
        spanning.push(Record {
            id: "spanning".to_owned(),
            label: "fresh".to_owned(),
        });
        let spanning_ids = spanning
            .iter()
            .map(|record| record.id.clone())
            .collect::<Vec<_>>();
        repository
            .save_all(spanning)
            .await
            .expect("save repeated identifiers across query chunks");
        let spanning_record = repository
            .find_by_id(&"spanning".to_owned())
            .await
            .expect("find identifier saved across query chunks")
            .expect("identifier saved across query chunks exists");
        assert_eq!(spanning_record.label, "fresh");
        assert_eq!(
            repository.count().await.expect("count spanning records"),
            SQLX_JSON_ID_BATCH_SIZE
        );
        assert_eq!(
            repository
                .delete_all_by_id(spanning_ids)
                .await
                .expect("delete identifiers across query chunks"),
            SQLX_JSON_ID_BATCH_SIZE
        );
        assert_eq!(repository.count().await.expect("count removed records"), 0);

        drop(repository);
        database
            .execute(&format!("DROP TABLE IF EXISTS \"{table_name}\""))
            .await
            .expect("drop PostgreSQL test table");
    }

    #[tokio::test]
    async fn postgresql_json_repository_uses_caller_owned_transactions() {
        let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
            return;
        };
        let database = PostgresDatabase::connect(&database_url, 3)
            .await
            .expect("connect to PostgreSQL test service");
        let table_name = unique_table_name();
        let repository =
            PostgresJsonRepository::<Record, String>::new(database.clone(), table_name.clone())
                .await
                .expect("create PostgreSQL JSON repository");
        let alpha = Record {
            id: "alpha".to_owned(),
            label: "first".to_owned(),
        };
        let beta = Record {
            id: "beta".to_owned(),
            label: "second".to_owned(),
        };

        let mut transaction = database.begin().await.expect("begin unit of work");
        repository
            .save_all_in_transaction(&mut transaction, vec![alpha.clone(), beta.clone()])
            .await
            .expect("save batch inside the transaction");
        assert_eq!(
            repository
                .find_by_id_in_transaction(&mut transaction, &alpha.id)
                .await
                .expect("find entity inside the transaction"),
            Some(alpha.clone())
        );
        assert!(repository
            .exists_by_id_in_transaction(&mut transaction, &beta.id)
            .await
            .expect("check entity inside the transaction"));
        assert_eq!(
            repository
                .exists_all_by_id_in_transaction(
                    &mut transaction,
                    vec![beta.id.clone(), "missing".to_owned(), alpha.id.clone()],
                )
                .await
                .expect("check identifiers inside the transaction"),
            vec![true, false, true]
        );
        assert!(repository
            .exists_any_by_id_in_transaction(
                &mut transaction,
                vec!["missing".to_owned(), beta.id.clone()],
            )
            .await
            .expect("check any identifier inside the transaction"));
        assert_eq!(
            repository
                .find_all_by_id_in_transaction(
                    &mut transaction,
                    vec![
                        beta.id.clone(),
                        "missing".to_owned(),
                        alpha.id.clone(),
                        beta.id.clone(),
                    ],
                )
                .await
                .expect("find identifiers inside the transaction"),
            vec![beta.clone(), alpha.clone(), beta.clone()]
        );
        assert_eq!(
            repository
                .find_all_in_transaction(&mut transaction)
                .await
                .expect("list entities inside the transaction"),
            vec![alpha.clone(), beta.clone()]
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut transaction)
                .await
                .expect("count inside the transaction"),
            2
        );
        let page = repository
            .find_page_in_transaction(
                &mut transaction,
                PageRequest::new(1, 1).expect("valid page request"),
            )
            .await
            .expect("page inside the transaction");
        assert_eq!(page.total, 2);
        assert_eq!(
            page.items
                .iter()
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            vec!["beta"]
        );
        assert!(repository
            .delete_by_id_in_transaction(&mut transaction, &beta.id)
            .await
            .expect("delete entity inside the transaction"));
        assert_eq!(
            repository
                .delete_all_by_id_in_transaction(&mut transaction, vec![alpha.id.clone()])
                .await
                .expect("delete identifiers inside the transaction"),
            1
        );
        assert_eq!(
            repository
                .count_in_transaction(&mut transaction)
                .await
                .expect("count after transactional deletes"),
            0
        );
        transaction.commit().await.expect("commit unit of work");
        assert_eq!(repository.count().await.expect("count after commit"), 0);

        let mut rolled_back = database.begin().await.expect("begin second unit of work");
        repository
            .save_in_transaction(&mut rolled_back, alpha.clone())
            .await
            .expect("save entity inside the rolled-back transaction");
        assert_eq!(
            repository
                .count_in_transaction(&mut rolled_back)
                .await
                .expect("count inside the rolled-back transaction"),
            1
        );
        repository
            .delete_all_in_transaction(&mut rolled_back)
            .await
            .expect("delete all inside the rolled-back transaction");
        rolled_back
            .rollback()
            .await
            .expect("roll back the unit of work");
        assert_eq!(
            repository.count().await.expect("count after rollback"),
            0,
            "rolled-back writes must not persist"
        );

        drop(repository);
        database
            .execute(&format!("DROP TABLE IF EXISTS \"{table_name}\""))
            .await
            .expect("drop PostgreSQL test table");
    }
}
