//! Native MariaDB connection pool (`MariaDbDatabase`) and JSON-document repository
//! (`MariaDbJsonRepository`) leveraging MariaDB's `JSON_VALID` constraint and
//! `ON DUPLICATE KEY UPDATE ... = VALUE(...)` upsert syntax.

use crate::sqlx_json_repository::{
    anonymous_placeholders, anonymous_value_pairs, canonical_id, collapse_batch_rows,
    deserialize_json, entity_id, is_valid_table_name, map_repository_error, map_sqlx_error,
    serialize_json, SqlxJsonRepositoryError, SQLX_JSON_ID_BATCH_SIZE,
};
use crate::{
    DatabasePoolConfig, Entity, Page, PageRequest, Repository, RepositoryError, SqlDialect,
    SqlxError,
};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};
use sqlx::{Executor, MySql, Transaction};
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;

/// Managed SQLx MariaDB connection pool accepting both `mariadb://` and `mysql://` URIs.
#[derive(Clone)]
pub struct MariaDbDatabase {
    pool: MySqlPool,
}

impl MariaDbDatabase {
    /// Connects to a MariaDB URL (`mariadb://...` or `mysql://...`) and opens a bounded pool.
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, SqlxError> {
        let config = DatabasePoolConfig::new(database_url).with_max_connections(max_connections);
        Self::connect_with_config(&config).await
    }

    /// Connects using a full [`DatabasePoolConfig`] and enforces MariaDB strict SQL mode.
    pub async fn connect_with_config(config: &DatabasePoolConfig) -> Result<Self, SqlxError> {
        let wire_url = normalize_mariadb_wire_url(&config.url);
        let max_conns = config.max_connections.max(1);
        let pool = MySqlPoolOptions::new()
            .max_connections(max_conns)
            .min_connections(config.min_connections.min(max_conns))
            .acquire_timeout(config.acquire_timeout)
            .idle_timeout(config.idle_timeout)
            .max_lifetime(config.max_lifetime)
            .test_before_acquire(config.test_before_acquire)
            .after_connect(|conn, _meta| {
                Box::pin(async move {
                    conn.execute(
                        "SET SESSION sql_mode = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_ENGINE_SUBSTITUTION'",
                    )
                    .await?;
                    Ok(())
                })
            })
            .connect(&wire_url)
            .await?;
        Ok(Self { pool })
    }

    /// Wraps an existing SQLx pool for MariaDB.
    pub fn from_pool(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Returns [`SqlDialect::MariaDb`].
    pub const fn dialect(&self) -> SqlDialect {
        SqlDialect::MariaDb
    }

    /// Returns a reference to the underlying SQLx pool.
    pub fn pool(&self) -> &MySqlPool {
        &self.pool
    }

    /// Verifies connectivity via `SELECT 1`.
    pub async fn ping(&self) -> Result<(), SqlxError> {
        sqlx::query(SqlDialect::MariaDb.ping_query())
            .fetch_one(&self.pool)
            .await?;
        Ok(())
    }

    /// Begins an explicit MariaDB transaction (`#[transactional]` compatible).
    pub async fn begin(&self) -> Result<Transaction<'_, MySql>, SqlxError> {
        Ok(self.pool.begin().await?)
    }

    /// Executes one SQL statement and returns the number of affected rows.
    pub async fn execute(&self, statement: &str) -> Result<u64, SqlxError> {
        let result = sqlx::query(statement).execute(&self.pool).await?;
        Ok(result.rows_affected())
    }

    /// Applies pending SQLx migrations from `directory`.
    pub async fn run_migrations(
        &self,
        directory: impl AsRef<std::path::Path>,
    ) -> Result<(), sqlx::migrate::MigrateError> {
        let migrator = sqlx::migrate::Migrator::new(directory.as_ref()).await?;
        migrator.run(&self.pool).await
    }

    /// Closes all pooled connections.
    pub async fn close(self) {
        self.pool.close().await;
    }
}

/// Normalizes `mariadb://` scheme prefixes to `mysql://` for SQLx's wire connector.
pub fn normalize_mariadb_wire_url(database_url: &str) -> String {
    let trimmed = database_url.trim();
    if let Some(rest) = trimmed.strip_prefix("mariadb://") {
        format!("mysql://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("MARIADB://") {
        format!("mysql://{rest}")
    } else {
        trimmed.to_owned()
    }
}

/// JSON-document repository backed by MariaDB `InnoDB` with `JSON_VALID` integrity
/// checks and MariaDB 10.3.3+ `VALUE(payload)` batched upserts.
pub struct MariaDbJsonRepository<T, Id> {
    database: MariaDbDatabase,
    table_name: String,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for MariaDbJsonRepository<T, Id> {
    fn clone(&self) -> Self {
        Self {
            database: self.database.clone(),
            table_name: self.table_name.clone(),
            entity: PhantomData,
        }
    }
}

impl<T, Id> MariaDbJsonRepository<T, Id> {
    /// Creates the MariaDB JSON table (`CHECK (JSON_VALID(payload))`) if missing.
    pub async fn new(
        database: MariaDbDatabase,
        table_name: impl Into<String>,
    ) -> Result<Self, SqlxJsonRepositoryError> {
        let table_name = table_name.into();
        if !is_valid_table_name(&table_name, 64, None) {
            return Err(SqlxJsonRepositoryError::InvalidTableName(table_name));
        }
        let ddl = SqlDialect::MariaDb
            .create_json_table_ddl(&table_name)
            .map_err(|_| SqlxJsonRepositoryError::InvalidTableName(table_name.clone()))?;
        database.execute(&ddl).await?;
        Ok(Self {
            database,
            table_name,
            entity: PhantomData,
        })
    }

    /// Validated MariaDB table identifier.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }
}

impl<T, Id> MariaDbJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    fn upsert_batch_statement(&self, count: usize) -> String {
        let pairs = anonymous_value_pairs(count);
        format!(
            "INSERT INTO `{}` (`id`, `payload`) VALUES {pairs} \
             ON DUPLICATE KEY UPDATE `payload` = VALUE(`payload`)",
            self.table_name
        )
    }

    /// Reads an entity inside an open MariaDB transaction.
    pub async fn find_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, MySql>,
        id: &Id,
    ) -> Result<Option<T>, RepositoryError> {
        let key = canonical_id(id, "MariaDB")?;
        let stmt = format!("SELECT `payload` FROM `{}` WHERE `id` = ?", self.table_name);
        let row: Option<(String,)> = sqlx::query_as(&stmt)
            .bind(key.as_bytes())
            .fetch_optional(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "query", error))?;
        row.map(|(payload,)| deserialize_json(&payload, "MariaDB"))
            .transpose()
    }

    /// Inserts or updates an entity inside an open MariaDB transaction.
    pub async fn save_in_transaction(
        &self,
        transaction: &mut Transaction<'_, MySql>,
        entity: T,
    ) -> Result<T, RepositoryError> {
        let key = entity_id(&entity, "MariaDB")?;
        let payload = serialize_json(&entity, "MariaDB")?;
        let stmt = self.upsert_batch_statement(1);
        sqlx::query(&stmt)
            .bind(key.as_bytes())
            .bind(payload)
            .execute(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "upsert", error))?;
        Ok(entity)
    }

    /// Deletes an entity by ID inside an open MariaDB transaction.
    pub async fn delete_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, MySql>,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let key = canonical_id(id, "MariaDB")?;
        let stmt = format!("DELETE FROM `{}` WHERE `id` = ?", self.table_name);
        let result = sqlx::query(&stmt)
            .bind(key.as_bytes())
            .execute(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "delete", error))?;
        Ok(result.rows_affected() > 0)
    }

    /// Reads all entities inside an open MariaDB transaction.
    pub async fn find_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, MySql>,
    ) -> Result<Vec<T>, RepositoryError> {
        let stmt = format!("SELECT `payload` FROM `{}` ORDER BY `id`", self.table_name);
        let rows: Vec<(String,)> = sqlx::query_as(&stmt)
            .fetch_all(&mut **transaction)
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "query", error))?;
        rows.into_iter()
            .map(|(p,)| deserialize_json(&p, "MariaDB"))
            .collect()
    }

    /// Upserts a batch of entities inside an open MariaDB transaction.
    pub async fn save_all_in_transaction(
        &self,
        transaction: &mut Transaction<'_, MySql>,
        entities: Vec<T>,
    ) -> Result<Vec<T>, RepositoryError> {
        if entities.is_empty() {
            return Ok(Vec::new());
        }
        let mut rows = Vec::with_capacity(entities.len());
        for entity in &entities {
            let key = entity_id(entity, "MariaDB")?;
            let payload = serialize_json(entity, "MariaDB")?;
            rows.push((key, payload));
        }
        for chunk in collapse_batch_rows(rows).chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let stmt = self.upsert_batch_statement(chunk.len());
            let mut query = sqlx::query(&stmt);
            for (k, p) in chunk {
                query = query.bind(k.as_bytes()).bind(p);
            }
            query
                .execute(&mut **transaction)
                .await
                .map_err(|error| map_sqlx_error("MariaDB", "batch upsert", error))?;
        }
        Ok(entities)
    }

    /// Deletes a batch of IDs inside an open MariaDB transaction.
    pub async fn delete_all_by_id_in_transaction(
        &self,
        transaction: &mut Transaction<'_, MySql>,
        ids: Vec<Id>,
    ) -> Result<usize, RepositoryError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut keys = Vec::with_capacity(ids.len());
        for id in &ids {
            keys.push(canonical_id(id, "MariaDB")?);
        }
        let mut deleted: u64 = 0;
        for chunk in keys.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let ph = anonymous_placeholders(chunk.len());
            let stmt = format!("DELETE FROM `{}` WHERE `id` IN ({ph})", self.table_name);
            let mut query = sqlx::query(&stmt);
            for k in chunk {
                query = query.bind(k.as_bytes());
            }
            let res = query
                .execute(&mut **transaction)
                .await
                .map_err(|error| map_sqlx_error("MariaDB", "batch delete", error))?;
            deleted = deleted.saturating_add(res.rows_affected());
        }
        usize::try_from(deleted)
            .map_err(|_| RepositoryError::Storage("affected row overflow".to_owned()))
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for MariaDbJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        let key = canonical_id(id, "MariaDB")?;
        let stmt = format!("SELECT `payload` FROM `{}` WHERE `id` = ?", self.table_name);
        let row: Option<(String,)> = sqlx::query_as(&stmt)
            .bind(key.as_bytes())
            .fetch_optional(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "query", error))?;
        row.map(|(payload,)| deserialize_json(&payload, "MariaDB"))
            .transpose()
    }

    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut keys = Vec::with_capacity(ids.len());
        for id in &ids {
            keys.push(canonical_id(id, "MariaDB")?);
        }
        let mut by_key: HashMap<String, String> = HashMap::new();
        for chunk in keys.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let ph = anonymous_placeholders(chunk.len());
            let stmt = format!(
                "SELECT CAST(`id` AS CHAR CHARACTER SET utf8mb4), `payload` FROM `{}` WHERE `id` IN ({ph})",
                self.table_name
            );
            let mut query = sqlx::query_as::<_, (String, String)>(&stmt);
            for key in chunk {
                query = query.bind(key.as_bytes());
            }
            let rows = query
                .fetch_all(self.database.pool())
                .await
                .map_err(|error| map_sqlx_error("MariaDB", "batch query", error))?;
            for (k, payload) in rows {
                let _ = deserialize_json(&payload, "MariaDB")?;
                by_key.insert(k, payload);
            }
        }
        keys.into_iter()
            .filter_map(|k| by_key.get(&k))
            .map(|payload| deserialize_json(payload, "MariaDB"))
            .collect()
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let key = canonical_id(id, "MariaDB")?;
        let stmt = format!("SELECT 1 FROM `{}` WHERE `id` = ? LIMIT 1", self.table_name);
        let row: Option<(i32,)> = sqlx::query_as(&stmt)
            .bind(key.as_bytes())
            .fetch_optional(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "existence query", error))?;
        Ok(row.is_some())
    }

    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut keys = Vec::with_capacity(ids.len());
        for id in &ids {
            keys.push(canonical_id(id, "MariaDB")?);
        }
        let mut found = HashSet::new();
        for chunk in keys.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let ph = anonymous_placeholders(chunk.len());
            let stmt = format!(
                "SELECT CAST(`id` AS CHAR CHARACTER SET utf8mb4) FROM `{}` WHERE `id` IN ({ph})",
                self.table_name
            );
            let mut query = sqlx::query_as::<_, (String,)>(&stmt);
            for key in chunk {
                query = query.bind(key.as_bytes());
            }
            for (k,) in query
                .fetch_all(self.database.pool())
                .await
                .map_err(|error| map_sqlx_error("MariaDB", "batch existence query", error))?
            {
                found.insert(k);
            }
        }
        Ok(keys.into_iter().map(|k| found.contains(&k)).collect())
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        let stmt = format!("SELECT `payload` FROM `{}` ORDER BY `id`", self.table_name);
        let rows: Vec<(String,)> = sqlx::query_as(&stmt)
            .fetch_all(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "query", error))?;
        rows.into_iter()
            .map(|(p,)| deserialize_json(&p, "MariaDB"))
            .collect()
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let stmt = format!("SELECT COUNT(*) FROM `{}`", self.table_name);
        let (total,): (i64,) = sqlx::query_as(&stmt)
            .fetch_one(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "count", error))?;
        usize::try_from(total).map_err(|_| RepositoryError::Storage("negative count".to_owned()))
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        let total = self.count().await?;
        let stmt = format!(
            "SELECT `payload` FROM `{}` ORDER BY `id` LIMIT ? OFFSET ?",
            self.table_name
        );
        let rows: Vec<(String,)> = sqlx::query_as(&stmt)
            .bind(u64::try_from(request.limit()).unwrap_or(u64::MAX))
            .bind(u64::try_from(request.offset()).unwrap_or(u64::MAX))
            .fetch_all(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "pagination", error))?;
        let items: Result<Vec<T>, RepositoryError> = rows
            .into_iter()
            .map(|(p,)| deserialize_json(&p, "MariaDB"))
            .collect();
        Ok(Page {
            items: items?,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        let key = entity_id(&entity, "MariaDB")?;
        let payload = serialize_json(&entity, "MariaDB")?;
        let stmt = self.upsert_batch_statement(1);
        sqlx::query(&stmt)
            .bind(key.as_bytes())
            .bind(payload)
            .execute(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "upsert", error))?;
        Ok(entity)
    }

    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError> {
        if entities.is_empty() {
            return Ok(Vec::new());
        }
        let mut rows = Vec::with_capacity(entities.len());
        for entity in &entities {
            let key = entity_id(entity, "MariaDB")?;
            let payload = serialize_json(entity, "MariaDB")?;
            rows.push((key, payload));
        }
        let collapsed = collapse_batch_rows(rows);
        let mut tx = self
            .database
            .begin()
            .await
            .map_err(|error| map_repository_error("MariaDB", "begin transaction", error))?;
        for chunk in collapsed.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let stmt = self.upsert_batch_statement(chunk.len());
            let mut query = sqlx::query(&stmt);
            for (k, p) in chunk {
                query = query.bind(k.as_bytes()).bind(p);
            }
            query
                .execute(&mut *tx)
                .await
                .map_err(|error| map_sqlx_error("MariaDB", "batch upsert", error))?;
        }
        tx.commit()
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "commit transaction", error))?;
        Ok(entities)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let key = canonical_id(id, "MariaDB")?;
        let stmt = format!("DELETE FROM `{}` WHERE `id` = ?", self.table_name);
        let res = sqlx::query(&stmt)
            .bind(key.as_bytes())
            .execute(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "delete", error))?;
        Ok(res.rows_affected() > 0)
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let stmt = format!("DELETE FROM `{}`", self.table_name);
        let res = sqlx::query(&stmt)
            .execute(self.database.pool())
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "delete all", error))?;
        usize::try_from(res.rows_affected())
            .map_err(|_| RepositoryError::Storage("affected row overflow".to_owned()))
    }

    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut keys = Vec::with_capacity(ids.len());
        for id in &ids {
            keys.push(canonical_id(id, "MariaDB")?);
        }
        let mut tx = self
            .database
            .begin()
            .await
            .map_err(|error| map_repository_error("MariaDB", "begin transaction", error))?;
        let mut deleted: u64 = 0;
        for chunk in keys.chunks(SQLX_JSON_ID_BATCH_SIZE) {
            let ph = anonymous_placeholders(chunk.len());
            let stmt = format!("DELETE FROM `{}` WHERE `id` IN ({ph})", self.table_name);
            let mut query = sqlx::query(&stmt);
            for k in chunk {
                query = query.bind(k.as_bytes());
            }
            let res = query
                .execute(&mut *tx)
                .await
                .map_err(|error| map_sqlx_error("MariaDB", "batch delete", error))?;
            deleted = deleted.saturating_add(res.rows_affected());
        }
        tx.commit()
            .await
            .map_err(|error| map_sqlx_error("MariaDB", "commit transaction", error))?;
        usize::try_from(deleted)
            .map_err(|_| RepositoryError::Storage("affected row overflow".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_mariadb_scheme_to_mysql_wire_scheme() {
        assert_eq!(
            normalize_mariadb_wire_url("mariadb://root:pw@127.0.0.1:3306/clinic"),
            "mysql://root:pw@127.0.0.1:3306/clinic"
        );
        assert_eq!(
            normalize_mariadb_wire_url("mysql://root:pw@127.0.0.1:3306/clinic"),
            "mysql://root:pw@127.0.0.1:3306/clinic"
        );
    }
}
