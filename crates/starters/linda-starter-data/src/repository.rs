use async_trait::async_trait;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::hash::Hash;
use std::marker::PhantomData;
use std::sync::Arc;
use thiserror::Error;

/// An entity with a stable repository identifier.
pub trait Entity<Id> {
    /// Returns a copy of this entity's identifier.
    fn id(&self) -> Id;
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

    /// Returns all entities in this repository.
    async fn find_all(&self) -> Result<Vec<T>, RepositoryError>;

    /// Inserts or replaces an entity and returns the stored value.
    async fn save(&self, entity: T) -> Result<T, RepositoryError>;

    /// Removes an entity, returning whether a row existed.
    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError>;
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

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        self.repository.find_all().await
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        self.repository.save(entity).await
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        self.repository.delete_by_id(id).await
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

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        Ok(self.entries.read().values().cloned().collect())
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        self.entries.write().insert(entity.id(), entity.clone());
        Ok(entity)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        Ok(self.entries.write().remove(id).is_some())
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

    #[tokio::test]
    async fn memory_repository_performs_crud_operations() {
        let repository = InMemoryRepository::<Record, u64>::new();
        let record = Record {
            id: 7,
            label: "Linda".to_owned(),
        };
        assert_eq!(repository.save(record.clone()).await.expect("save"), record);
        assert_eq!(
            repository.find_by_id(&7).await.expect("find"),
            Some(record.clone())
        );
        assert_eq!(repository.find_all().await.expect("list"), vec![record]);
        assert!(repository.delete_by_id(&7).await.expect("delete"));
        assert!(!repository.delete_by_id(&7).await.expect("delete absent"));
        assert!(repository.is_empty());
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
            cloned.find_by_id(&11).await.expect("find"),
            Some(record.clone())
        );
        assert_eq!(cloned.find_all().await.expect("list"), vec![record.clone()]);
        assert!(cloned.delete_by_id(&11).await.expect("delete"));
        assert_eq!(repository.find_by_id(&11).await.expect("deleted"), None);
    }
}
