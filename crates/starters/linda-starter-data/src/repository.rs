use async_trait::async_trait;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::hash::Hash;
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
}
