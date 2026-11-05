use async_trait::async_trait;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::hash::Hash;
use std::marker::PhantomData;
use std::sync::Arc;
use thiserror::Error;

/// An entity with a stable repository identifier.
pub trait Entity<Id> {
    /// Returns this entity's identifier by value.
    fn id(&self) -> Id;
}

/// A valid offset-and-limit request for repository pagination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    offset: usize,
    limit: usize,
}

impl PageRequest {
    /// Creates a page request. Limits must be greater than zero.
    pub fn new(offset: usize, limit: usize) -> Result<Self, PageRequestError> {
        if limit == 0 {
            return Err(PageRequestError::ZeroLimit);
        }
        Ok(Self { offset, limit })
    }

    /// Returns the number of records to skip.
    pub fn offset(self) -> usize {
        self.offset
    }

    /// Returns the maximum number of records in the page.
    pub fn limit(self) -> usize {
        self.limit
    }
}

/// A repository page and its total result count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    /// Records in this page, in the repository's `find_all` order.
    pub items: Vec<T>,
    /// Number of records matching the repository query before pagination.
    pub total: usize,
    /// Number of records skipped before this page.
    pub offset: usize,
    /// Maximum number of records requested for this page.
    pub limit: usize,
}

impl<T> Page<T> {
    /// Returns whether another page follows this one.
    pub fn has_next(&self) -> bool {
        self.offset.saturating_add(self.items.len()) < self.total
    }

    /// Returns whether records precede this page.
    pub fn has_previous(&self) -> bool {
        self.offset > 0 && self.total > 0
    }
}

/// An invalid repository page request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PageRequestError {
    /// A page must request at least one record.
    #[error("page limit must be greater than zero")]
    ZeroLimit,
}

/// Asynchronous repository contract for an entity type.
#[async_trait]
pub trait Repository<T, Id>: Send + Sync
where
    T: Send + Sync,
    Id: Send + Sync,
{
    /// Finds an entity by primary key.
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError>;

    /// Returns whether an entity with the given primary key exists.
    ///
    /// The default implementation loads the entity through `find_by_id`.
    /// Storage-backed adapters should override it with a key-only query.
    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        Ok(self.find_by_id(id).await?.is_some())
    }

    /// Checks whether each requested primary key exists, preserving input order.
    ///
    /// Missing IDs produce `false`, and repeated IDs produce repeated results.
    /// The default implementation calls [`Repository::exists_by_id`] for each ID.
    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError>
    where
        Id: 'async_trait,
    {
        let mut existing = Vec::with_capacity(ids.len());
        for id in ids {
            existing.push(self.exists_by_id(&id).await?);
        }
        Ok(existing)
    }

    /// Returns whether at least one requested primary key exists.
    ///
    /// An empty ID list returns `false`. The default implementation checks IDs
    /// in input order and stops at the first match.
    async fn exists_any_by_id(&self, ids: Vec<Id>) -> Result<bool, RepositoryError>
    where
        Id: 'async_trait,
    {
        for id in ids {
            if self.exists_by_id(&id).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Returns all entities in this repository.
    async fn find_all(&self) -> Result<Vec<T>, RepositoryError>;

    /// Finds existing entities in the order of the requested IDs.
    ///
    /// Missing IDs are omitted, and repeated IDs produce repeated entities.
    /// The default implementation calls [`Repository::find_by_id`] for each ID.
    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError>
    where
        T: 'async_trait,
        Id: 'async_trait,
    {
        let mut entities = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(entity) = self.find_by_id(&id).await? {
                entities.push(entity);
            }
        }
        Ok(entities)
    }

    /// Returns the number of entities in this repository.
    ///
    /// The default implementation loads all entities. Storage-backed adapters
    /// should override it with a count query.
    async fn count(&self) -> Result<usize, RepositoryError> {
        Ok(self.find_all().await?.len())
    }

    /// Returns a page of entities without changing the `find_all` ordering.
    ///
    /// This default implementation loads the full collection. Storage-backed
    /// adapters should override it to apply pagination in their query.
    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        let all = self.find_all().await?;
        let total = all.len();
        let items = all
            .into_iter()
            .skip(request.offset())
            .take(request.limit())
            .collect();
        Ok(Page {
            items,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    /// Inserts or replaces an entity and returns the stored value.
    async fn save(&self, entity: T) -> Result<T, RepositoryError>;

    /// Inserts or replaces several entities and returns their stored values.
    ///
    /// The default implementation calls [`Repository::save`] in input order, so
    /// earlier entities may remain saved if a later call fails. Storage adapters
    /// may override it to provide atomic batch semantics.
    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError>
    where
        T: 'async_trait,
    {
        let mut stored = Vec::with_capacity(entities.len());
        for entity in entities {
            stored.push(self.save(entity).await?);
        }
        Ok(stored)
    }

    /// Removes an entity, returning whether a row existed.
    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError>;

    /// Removes every entity and returns the number actually deleted.
    ///
    /// This default implementation loads all entities and deletes them in the
    /// order returned by `find_all`. If a later deletion fails, earlier deletes
    /// may remain. Storage-backed adapters should override it atomically.
    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let entities = self.find_all().await?;
        let mut deleted = 0;
        for entity in entities {
            let id = entity.id();
            if self.delete_by_id(&id).await? {
                deleted += 1;
            }
        }
        Ok(deleted)
    }

    /// Removes entities by primary key and returns the number of IDs deleted.
    ///
    /// Missing and repeated IDs do not increase the returned count. The default
    /// implementation calls [`Repository::delete_by_id`] in input order, so
    /// earlier deletions may remain if a later call fails.
    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError>
    where
        Id: 'async_trait,
    {
        let mut deleted = 0;
        for id in ids {
            if self.delete_by_id(&id).await? {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

/// A cloneable, type-erased repository for dependency injection.
///
/// The handle gives components one stable concrete bean type while allowing an
/// application to swap repository implementations, including test doubles,
/// without coupling services to a particular adapter.
pub struct RepositoryHandle<T, Id>
where
    T: Send + Sync + 'static,
    Id: Send + Sync + 'static,
{
    repository: Arc<dyn Repository<T, Id>>,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for RepositoryHandle<T, Id>
where
    T: Send + Sync + 'static,
    Id: Send + Sync + 'static,
{
    fn clone(&self) -> Self {
        Self {
            repository: Arc::clone(&self.repository),
            entity: PhantomData,
        }
    }
}

impl<T, Id> RepositoryHandle<T, Id>
where
    T: Send + Sync + 'static,
    Id: Send + Sync + 'static,
{
    /// Wraps a repository value for registration in an application context.
    pub fn new<R>(repository: R) -> Self
    where
        R: Repository<T, Id> + 'static,
    {
        Self::from_arc(Arc::new(repository))
    }

    /// Wraps a shared repository while preserving the caller's `Arc` handle.
    pub fn from_arc<R>(repository: Arc<R>) -> Self
    where
        R: Repository<T, Id> + 'static,
    {
        Self {
            repository,
            entity: PhantomData,
        }
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for RepositoryHandle<T, Id>
where
    T: Send + Sync + 'static,
    Id: Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        self.repository.find_by_id(id).await
    }

    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError> {
        self.repository.find_all_by_id(ids).await
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        self.repository.exists_by_id(id).await
    }

    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError> {
        self.repository.exists_all_by_id(ids).await
    }

    async fn exists_any_by_id(&self, ids: Vec<Id>) -> Result<bool, RepositoryError> {
        self.repository.exists_any_by_id(ids).await
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        self.repository.find_all().await
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        self.repository.count().await
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        self.repository.find_page(request).await
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        self.repository.save(entity).await
    }

    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError> {
        self.repository.save_all(entities).await
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        self.repository.delete_by_id(id).await
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        self.repository.delete_all().await
    }

    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError> {
        self.repository.delete_all_by_id(ids).await
    }
}

/// Thread-safe in-memory repository useful for tests and small applications.
pub struct InMemoryRepository<T, Id> {
    entries: RwLock<HashMap<Id, T>>,
}

impl<T, Id> Default for InMemoryRepository<T, Id> {
    fn default() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
        }
    }
}

impl<T, Id> InMemoryRepository<T, Id>
where
    Id: Eq + Hash,
{
    /// Creates an empty repository.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of stored records.
    pub fn len(&self) -> usize {
        self.entries.read().len()
    }

    /// Returns whether the repository contains no records.
    pub fn is_empty(&self) -> bool {
        self.entries.read().is_empty()
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for InMemoryRepository<T, Id>
where
    T: Entity<Id> + Clone + Send + Sync + 'static,
    Id: Clone + Eq + Hash + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        Ok(self.entries.read().get(id).cloned())
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        Ok(self.entries.read().contains_key(id))
    }

    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError> {
        let entries = self.entries.read();
        Ok(ids
            .into_iter()
            .map(|id| entries.contains_key(&id))
            .collect())
    }

    async fn exists_any_by_id(&self, ids: Vec<Id>) -> Result<bool, RepositoryError> {
        let entries = self.entries.read();
        Ok(ids.into_iter().any(|id| entries.contains_key(&id)))
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        Ok(self.entries.read().values().cloned().collect())
    }

    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError> {
        let entries = self.entries.read();
        Ok(ids
            .into_iter()
            .filter_map(|id| entries.get(&id).cloned())
            .collect())
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        Ok(self.entries.read().len())
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        let entries = self.entries.read();
        let total = entries.len();
        let items = entries
            .values()
            .skip(request.offset())
            .take(request.limit())
            .cloned()
            .collect();
        Ok(Page {
            items,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        self.entries.write().insert(entity.id(), entity.clone());
        Ok(entity)
    }

    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError> {
        let mut entries = self.entries.write();
        for entity in &entities {
            entries.insert(entity.id(), entity.clone());
        }
        Ok(entities)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        Ok(self.entries.write().remove(id).is_some())
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let mut entries = self.entries.write();
        let deleted = entries.len();
        entries.clear();
        Ok(deleted)
    }

    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError> {
        let mut entries = self.entries.write();
        let mut deleted = 0;
        for id in ids {
            if entries.remove(&id).is_some() {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

/// Errors returned by repository adapters.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RepositoryError {
    #[error("repository operation failed: {0}")]
    Storage(String),
    #[error("entity with key `{0}` was not found")]
    NotFound(String),
}

impl From<RepositoryError> for linda_core::DomainError {
    fn from(error: RepositoryError) -> Self {
        match error {
            RepositoryError::NotFound(key) => linda_core::DomainError::not_found(
                "entity",
                format!("entity `{key}` was not found"),
            ),
            RepositoryError::Storage(cause) => {
                linda_core::DomainError::infrastructure("repository.storage", cause)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Record {
        id: u64,
        label: String,
    }

    impl Entity<u64> for Record {
        fn id(&self) -> u64 {
            self.id
        }
    }

    #[derive(Default)]
    struct RecordingRepository {
        entries: RwLock<HashMap<u64, Record>>,
        find_calls: RwLock<Vec<u64>>,
        save_calls: RwLock<Vec<u64>>,
        delete_calls: RwLock<Vec<u64>>,
        fail_find_on: Option<u64>,
        fail_on: Option<u64>,
        fail_delete_on: Option<u64>,
    }

    #[async_trait]
    impl Repository<Record, u64> for RecordingRepository {
        async fn find_by_id(&self, id: &u64) -> Result<Option<Record>, RepositoryError> {
            self.find_calls.write().push(*id);
            if self.fail_find_on == Some(*id) {
                return Err(RepositoryError::Storage("planned find failure".to_owned()));
            }
            Ok(self.entries.read().get(id).cloned())
        }

        async fn find_all(&self) -> Result<Vec<Record>, RepositoryError> {
            let mut entries = self.entries.read().values().cloned().collect::<Vec<_>>();
            entries.sort_by_key(|record| record.id);
            Ok(entries)
        }

        async fn save(&self, entity: Record) -> Result<Record, RepositoryError> {
            self.save_calls.write().push(entity.id);
            if self.fail_on == Some(entity.id) {
                return Err(RepositoryError::Storage("planned save failure".to_owned()));
            }
            let _ = self.entries.write().insert(entity.id, entity.clone());
            Ok(entity)
        }

        async fn delete_by_id(&self, id: &u64) -> Result<bool, RepositoryError> {
            self.delete_calls.write().push(*id);
            if self.fail_delete_on == Some(*id) {
                return Err(RepositoryError::Storage(
                    "planned delete failure".to_owned(),
                ));
            }
            Ok(self.entries.write().remove(id).is_some())
        }
    }

    #[tokio::test]
    async fn default_batch_lookup_fallbacks_preserve_order_and_stop_on_failure() {
        let repository = RecordingRepository::default();
        let first = Record {
            id: 7,
            label: "first".to_owned(),
        };
        let second = Record {
            id: 8,
            label: "second".to_owned(),
        };
        for record in [first.clone(), second.clone()] {
            repository.save(record).await.expect("seed record");
        }

        assert_eq!(
            repository
                .find_all_by_id(vec![8, 99, 7, 8])
                .await
                .expect("find batch"),
            vec![second.clone(), first.clone(), second.clone()]
        );
        assert_eq!(repository.find_calls.read().as_slice(), &[8, 99, 7, 8]);
        assert_eq!(
            repository
                .exists_all_by_id(vec![8, 99, 7, 8])
                .await
                .expect("check batch"),
            vec![true, false, true, true]
        );
        assert_eq!(
            repository.find_calls.read().as_slice(),
            &[8, 99, 7, 8, 8, 99, 7, 8]
        );
        assert!(repository
            .exists_any_by_id(vec![99, 8, 7])
            .await
            .expect("check whether any ID exists"));
        assert!(!repository
            .exists_any_by_id(vec![99])
            .await
            .expect("check missing IDs"));
        assert!(!repository
            .exists_any_by_id(Vec::new())
            .await
            .expect("check empty ID list"));
        assert_eq!(
            repository.find_calls.read().as_slice(),
            &[8, 99, 7, 8, 8, 99, 7, 8, 99, 8, 99]
        );
        assert!(repository
            .find_all_by_id(Vec::new())
            .await
            .expect("find empty batch")
            .is_empty());
        assert!(repository
            .exists_all_by_id(Vec::new())
            .await
            .expect("check empty batch")
            .is_empty());
        assert_eq!(
            repository.find_calls.read().as_slice(),
            &[8, 99, 7, 8, 8, 99, 7, 8, 99, 8, 99]
        );

        let failing_repository = RecordingRepository {
            fail_find_on: Some(8),
            ..RecordingRepository::default()
        };
        for record in [
            first,
            second,
            Record {
                id: 9,
                label: "third".to_owned(),
            },
        ] {
            failing_repository.save(record).await.expect("seed record");
        }
        assert_eq!(
            failing_repository.find_all_by_id(vec![7, 8, 9]).await,
            Err(RepositoryError::Storage("planned find failure".to_owned()))
        );
        assert_eq!(failing_repository.find_calls.read().as_slice(), &[7, 8]);
        failing_repository.find_calls.write().clear();
        assert_eq!(
            failing_repository.exists_all_by_id(vec![7, 8, 9]).await,
            Err(RepositoryError::Storage("planned find failure".to_owned()))
        );
        assert_eq!(failing_repository.find_calls.read().as_slice(), &[7, 8]);
        failing_repository.find_calls.write().clear();
        // `exists_any_by_id` stops at the first match, so the failing ID has to
        // come before an existing one for the error to surface.
        assert_eq!(
            failing_repository.exists_any_by_id(vec![8, 9, 7]).await,
            Err(RepositoryError::Storage("planned find failure".to_owned()))
        );
        assert_eq!(failing_repository.find_calls.read().as_slice(), &[8]);
    }

    #[tokio::test]
    async fn default_delete_all_by_id_fallback_preserves_order_and_partial_failures() {
        let repository = RecordingRepository::default();
        for record in [
            Record {
                id: 7,
                label: "first".to_owned(),
            },
            Record {
                id: 8,
                label: "second".to_owned(),
            },
        ] {
            repository.save(record).await.expect("seed record");
        }

        assert_eq!(
            repository
                .delete_all_by_id(vec![7, 8, 8, 99])
                .await
                .expect("delete batch"),
            2
        );
        assert_eq!(repository.delete_calls.read().as_slice(), &[7, 8, 8, 99]);
        assert_eq!(repository.entries.read().len(), 0);
        assert_eq!(
            repository
                .delete_all_by_id(Vec::new())
                .await
                .expect("delete empty batch"),
            0
        );
        assert_eq!(repository.delete_calls.read().as_slice(), &[7, 8, 8, 99]);

        let failing_repository = RecordingRepository {
            fail_delete_on: Some(8),
            ..RecordingRepository::default()
        };
        for record in [
            Record {
                id: 7,
                label: "first".to_owned(),
            },
            Record {
                id: 8,
                label: "second".to_owned(),
            },
            Record {
                id: 9,
                label: "third".to_owned(),
            },
        ] {
            failing_repository.save(record).await.expect("seed record");
        }
        assert_eq!(
            failing_repository.delete_all_by_id(vec![7, 8, 9]).await,
            Err(RepositoryError::Storage(
                "planned delete failure".to_owned()
            ))
        );
        assert_eq!(failing_repository.delete_calls.read().as_slice(), &[7, 8]);
        assert_eq!(failing_repository.entries.read().len(), 2);
        assert!(!failing_repository.entries.read().contains_key(&7));
        assert!(failing_repository.entries.read().contains_key(&8));
        assert!(failing_repository.entries.read().contains_key(&9));
    }

    #[tokio::test]
    async fn default_delete_all_fallback_clears_records_and_stops_on_failure() {
        let repository = RecordingRepository::default();
        for id in [9, 7, 8] {
            repository
                .save(Record {
                    id,
                    label: id.to_string(),
                })
                .await
                .expect("seed record");
        }

        assert_eq!(repository.delete_all().await.expect("delete all"), 3);
        assert_eq!(repository.delete_calls.read().as_slice(), &[7, 8, 9]);
        assert!(repository.entries.read().is_empty());
        assert_eq!(
            repository
                .delete_all()
                .await
                .expect("delete empty repository"),
            0
        );
        assert_eq!(repository.delete_calls.read().as_slice(), &[7, 8, 9]);

        let failing_repository = RecordingRepository {
            fail_delete_on: Some(8),
            ..RecordingRepository::default()
        };
        for id in [7, 8, 9] {
            failing_repository
                .save(Record {
                    id,
                    label: id.to_string(),
                })
                .await
                .expect("seed record");
        }
        assert_eq!(
            failing_repository.delete_all().await,
            Err(RepositoryError::Storage(
                "planned delete failure".to_owned()
            ))
        );
        assert_eq!(failing_repository.delete_calls.read().as_slice(), &[7, 8]);
        assert!(!failing_repository.entries.read().contains_key(&7));
        assert!(failing_repository.entries.read().contains_key(&8));
        assert!(failing_repository.entries.read().contains_key(&9));
    }

    #[tokio::test]
    async fn default_save_all_fallback_saves_sequentially_and_stops_on_failure() {
        let repository = RecordingRepository::default();
        let first = Record {
            id: 7,
            label: "first".to_owned(),
        };
        let second = Record {
            id: 8,
            label: "second".to_owned(),
        };
        let updated_first = Record {
            id: 7,
            label: "updated".to_owned(),
        };
        let batch = vec![first.clone(), second.clone(), updated_first.clone()];

        assert_eq!(
            repository
                .save_all(batch.clone())
                .await
                .expect("save batch"),
            batch
        );
        assert!(repository
            .save_all(Vec::new())
            .await
            .expect("save empty batch")
            .is_empty());
        assert_eq!(repository.save_calls.read().as_slice(), &[7, 8, 7]);
        assert_eq!(
            repository
                .find_by_id(&7)
                .await
                .expect("find updated record"),
            Some(updated_first)
        );

        let failing_repository = RecordingRepository {
            fail_on: Some(8),
            ..RecordingRepository::default()
        };
        assert_eq!(
            failing_repository
                .save_all(vec![first.clone(), second])
                .await,
            Err(RepositoryError::Storage("planned save failure".to_owned()))
        );
        assert_eq!(failing_repository.save_calls.read().as_slice(), &[7, 8]);
        assert_eq!(
            failing_repository
                .find_by_id(&7)
                .await
                .expect("first save remains"),
            Some(first)
        );
        assert_eq!(
            failing_repository
                .find_by_id(&8)
                .await
                .expect("failed save is absent"),
            None
        );
    }

    #[tokio::test]
    async fn memory_repository_performs_crud_operations() {
        let repository = InMemoryRepository::<Record, u64>::new();
        let record = Record {
            id: 7,
            label: "Linda".to_owned(),
        };
        assert_eq!(repository.save(record.clone()).await.expect("save"), record);
        assert_eq!(repository.count().await.expect("count record"), 1);
        assert!(repository.exists_by_id(&7).await.expect("record exists"));
        assert_eq!(
            repository.find_by_id(&7).await.expect("find"),
            Some(record.clone())
        );
        assert_eq!(repository.find_all().await.expect("list"), vec![record]);
        assert!(repository.delete_by_id(&7).await.expect("delete"));
        assert_eq!(repository.count().await.expect("count after delete"), 0);
        assert!(!repository.exists_by_id(&7).await.expect("record is absent"));
        assert!(!repository.delete_by_id(&7).await.expect("delete absent"));
        assert!(repository.is_empty());
    }

    #[tokio::test]
    async fn memory_repository_saves_batches_and_replaces_duplicate_keys() {
        let repository = InMemoryRepository::<Record, u64>::new();
        let first = Record {
            id: 7,
            label: "first".to_owned(),
        };
        let second = Record {
            id: 8,
            label: "second".to_owned(),
        };
        let updated_first = Record {
            id: 7,
            label: "updated".to_owned(),
        };

        assert_eq!(
            repository
                .save_all(vec![first.clone(), second.clone(), updated_first.clone()])
                .await
                .expect("save batch"),
            vec![first, second, updated_first.clone()]
        );
        assert_eq!(repository.count().await.expect("count batch"), 2);
        assert_eq!(
            repository
                .find_by_id(&7)
                .await
                .expect("find updated record"),
            Some(updated_first)
        );
        assert!(repository
            .save_all(Vec::new())
            .await
            .expect("save empty batch")
            .is_empty());
    }

    #[tokio::test]
    async fn memory_repository_deletes_batches_and_counts_unique_existing_ids() {
        let repository = InMemoryRepository::<Record, u64>::new();
        let records = vec![
            Record {
                id: 7,
                label: "first".to_owned(),
            },
            Record {
                id: 8,
                label: "second".to_owned(),
            },
        ];
        repository.save_all(records).await.expect("seed records");

        assert_eq!(
            repository
                .delete_all_by_id(vec![7, 8, 7, 99])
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
    }

    #[tokio::test]
    async fn memory_repository_deletes_all_records_atomically() {
        let repository = InMemoryRepository::<Record, u64>::new();
        repository
            .save_all(vec![
                Record {
                    id: 7,
                    label: "first".to_owned(),
                },
                Record {
                    id: 8,
                    label: "second".to_owned(),
                },
            ])
            .await
            .expect("seed records");

        assert_eq!(repository.delete_all().await.expect("delete all"), 2);
        assert!(repository.is_empty());
        assert_eq!(repository.delete_all().await.expect("delete empty"), 0);
    }

    #[tokio::test]
    async fn memory_repository_finds_and_checks_batches_in_input_order() {
        let repository = InMemoryRepository::<Record, u64>::new();
        let first = Record {
            id: 7,
            label: "first".to_owned(),
        };
        let second = Record {
            id: 8,
            label: "second".to_owned(),
        };
        repository
            .save_all(vec![first.clone(), second.clone()])
            .await
            .expect("seed records");

        assert_eq!(
            repository
                .find_all_by_id(vec![8, 99, 7, 8])
                .await
                .expect("find batch"),
            vec![second.clone(), first.clone(), second]
        );
        assert!(repository
            .find_all_by_id(Vec::new())
            .await
            .expect("find empty batch")
            .is_empty());
        assert_eq!(
            repository
                .exists_all_by_id(vec![8, 99, 7, 8])
                .await
                .expect("check batch"),
            vec![true, false, true, true]
        );
        assert!(repository
            .exists_all_by_id(Vec::new())
            .await
            .expect("check empty batch")
            .is_empty());
        assert!(repository
            .exists_any_by_id(vec![99, 8, 7])
            .await
            .expect("check whether any ID exists"));
        assert!(!repository
            .exists_any_by_id(vec![99])
            .await
            .expect("check missing IDs"));
        assert!(!repository
            .exists_any_by_id(Vec::new())
            .await
            .expect("check empty ID list"));
    }

    #[test]
    fn page_requests_reject_zero_limits() {
        assert_eq!(PageRequest::new(0, 0), Err(PageRequestError::ZeroLimit));
    }

    #[tokio::test]
    async fn memory_repository_pages_results_and_reports_navigation() {
        let repository = InMemoryRepository::<Record, u64>::new();
        for id in [11, 22, 33] {
            repository
                .save(Record {
                    id,
                    label: id.to_string(),
                })
                .await
                .expect("seed record");
        }
        let all = repository.find_all().await.expect("list all records");

        let first = repository
            .find_page(PageRequest::new(0, 2).expect("first page"))
            .await
            .expect("read first page");
        assert_eq!(first.items, all.iter().take(2).cloned().collect::<Vec<_>>());
        assert_eq!(first.total, 3);
        assert_eq!(first.offset, 0);
        assert_eq!(first.limit, 2);
        assert!(first.has_next());
        assert!(!first.has_previous());

        let second = repository
            .find_page(PageRequest::new(2, 2).expect("second page"))
            .await
            .expect("read second page");
        assert_eq!(
            second.items,
            all.iter().skip(2).cloned().collect::<Vec<_>>()
        );
        assert_eq!(second.total, 3);
        assert_eq!(second.offset, 2);
        assert_eq!(second.limit, 2);
        assert!(!second.has_next());
        assert!(second.has_previous());

        let outside = repository
            .find_page(PageRequest::new(9, 2).expect("outside page"))
            .await
            .expect("read outside page");
        assert!(outside.items.is_empty());
        assert_eq!(outside.total, 3);
        assert!(!outside.has_next());
        assert!(outside.has_previous());
    }

    #[tokio::test]
    async fn repository_handle_forwards_operations_and_shares_cloned_state() {
        let repository = RepositoryHandle::new(InMemoryRepository::<Record, u64>::new());
        let cloned = repository.clone();
        let record = Record {
            id: 11,
            label: "type-erased".to_owned(),
        };

        assert_eq!(repository.save(record.clone()).await.expect("save"), record);
        assert_eq!(
            cloned
                .save_all(vec![record.clone()])
                .await
                .expect("save batch through handle"),
            vec![record.clone()]
        );
        assert_eq!(
            cloned.find_by_id(&11).await.expect("find"),
            Some(record.clone())
        );
        assert!(cloned
            .exists_by_id(&11)
            .await
            .expect("check through handle"));
        assert_eq!(
            cloned
                .exists_all_by_id(vec![11, 99, 11])
                .await
                .expect("check batch through handle"),
            vec![true, false, true]
        );
        assert!(cloned
            .exists_any_by_id(vec![99, 11])
            .await
            .expect("check any ID through handle"));
        assert!(!cloned
            .exists_any_by_id(Vec::new())
            .await
            .expect("check empty ID list through handle"));
        assert_eq!(
            cloned
                .find_all_by_id(vec![11, 99, 11])
                .await
                .expect("find batch through handle"),
            vec![record.clone(), record.clone()]
        );
        assert_eq!(cloned.count().await.expect("count through handle"), 1);
        assert_eq!(cloned.find_all().await.expect("list"), vec![record.clone()]);
        let page = cloned
            .find_page(PageRequest::new(0, 1).expect("one-record page"))
            .await
            .expect("list through repository handle");
        assert_eq!(page.items, vec![record.clone()]);
        assert_eq!(page.total, 1);
        let transient = Record {
            id: 12,
            label: "batch-delete".to_owned(),
        };
        assert_eq!(
            cloned
                .save_all(vec![transient.clone()])
                .await
                .expect("save transient record"),
            vec![transient]
        );
        assert_eq!(
            cloned
                .delete_all_by_id(vec![12, 12])
                .await
                .expect("delete batch through handle"),
            1
        );
        assert_eq!(
            cloned
                .delete_all()
                .await
                .expect("delete all through handle"),
            1
        );
        assert_eq!(
            cloned
                .delete_all()
                .await
                .expect("delete empty through handle"),
            0
        );
        assert_eq!(repository.find_by_id(&11).await.expect("deleted"), None);
    }
}
