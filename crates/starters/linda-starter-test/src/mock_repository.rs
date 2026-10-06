use async_trait::async_trait;
use linda_starter_data::{Entity, Repository, RepositoryError};
use parking_lot::RwLock;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

/// Repository methods whose calls can be counted or configured to fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RepositoryOperation {
    /// `find_by_id` calls.
    FindById,
    /// `find_all_by_id` calls.
    FindAllById,
    /// `exists_by_id` calls.
    ExistsById,
    /// `exists_all_by_id` calls.
    ExistsAllById,
    /// `exists_any_by_id` calls.
    ExistsAnyById,
    /// `find_all` calls.
    FindAll,
    /// `count` calls.
    Count,
    /// `save` calls.
    Save,
    /// `save_all` calls.
    SaveAll,
    /// `delete_by_id` calls.
    DeleteById,
    /// `delete_all` calls.
    DeleteAll,
    /// `delete_all_by_id` calls.
    DeleteAllById,
}

struct MockRepositoryState<T, Id> {
    entities: HashMap<Id, T>,
    calls: HashMap<RepositoryOperation, usize>,
    failures: HashMap<RepositoryOperation, VecDeque<RepositoryError>>,
}

impl<T, Id> Default for MockRepositoryState<T, Id> {
    fn default() -> Self {
        Self {
            entities: HashMap::new(),
            calls: HashMap::new(),
            failures: HashMap::new(),
        }
    }
}

impl<T, Id> MockRepositoryState<T, Id>
where
    Id: Eq + Hash,
{
    fn begin_call(&mut self, operation: RepositoryOperation) -> Result<(), RepositoryError> {
        *self.calls.entry(operation).or_default() += 1;
        match self
            .failures
            .get_mut(&operation)
            .and_then(VecDeque::pop_front)
        {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

/// A scripted in-memory repository for service and slice tests.
///
/// Seed records with [`MockRepository::seed`], queue one-shot failures with
/// [`MockRepository::expect_failure`], and inspect invocation counts with
/// [`MockRepository::call_count`]. Calls are recorded even when they fail.
pub struct MockRepository<T, Id>
where
    Id: Eq + Hash,
{
    state: RwLock<MockRepositoryState<T, Id>>,
}

impl<T, Id> Default for MockRepository<T, Id>
where
    Id: Eq + Hash,
{
    fn default() -> Self {
        Self {
            state: RwLock::new(MockRepositoryState::default()),
        }
    }
}

impl<T, Id> MockRepository<T, Id>
where
    Id: Eq + Hash,
{
    /// Creates an empty mock repository.
    pub fn new() -> Self {
        Self::default()
    }

    /// Seeds or replaces a record without counting a repository operation.
    pub fn seed(&self, entity: T)
    where
        T: Entity<Id>,
    {
        let _ = self.state.write().entities.insert(entity.id(), entity);
    }

    /// Queues a one-shot failure for the next call to the selected operation.
    pub fn expect_failure(&self, operation: RepositoryOperation, error: RepositoryError) {
        self.state
            .write()
            .failures
            .entry(operation)
            .or_default()
            .push_back(error);
    }

    /// Returns the number of times an operation has been called.
    pub fn call_count(&self, operation: RepositoryOperation) -> usize {
        self.state
            .read()
            .calls
            .get(&operation)
            .copied()
            .unwrap_or_default()
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for MockRepository<T, Id>
where
    T: Entity<Id> + Clone + Send + Sync + 'static,
    Id: Clone + Eq + Hash + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::FindById)?;
        Ok(state.entities.get(id).cloned())
    }

    async fn find_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<T>, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::FindAllById)?;
        Ok(ids
            .into_iter()
            .filter_map(|id| state.entities.get(&id).cloned())
            .collect())
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::ExistsById)?;
        Ok(state.entities.contains_key(id))
    }

    async fn exists_all_by_id(&self, ids: Vec<Id>) -> Result<Vec<bool>, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::ExistsAllById)?;
        Ok(ids
            .into_iter()
            .map(|id| state.entities.contains_key(&id))
            .collect())
    }

    async fn exists_any_by_id(&self, ids: Vec<Id>) -> Result<bool, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::ExistsAnyById)?;
        Ok(ids
            .into_iter()
            .any(|id| state.entities.contains_key(&id)))
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::FindAll)?;
        Ok(state.entities.values().cloned().collect())
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::Count)?;
        Ok(state.entities.len())
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::Save)?;
        let _ = state.entities.insert(entity.id(), entity.clone());
        Ok(entity)
    }

    async fn save_all(&self, entities: Vec<T>) -> Result<Vec<T>, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::SaveAll)?;
        for entity in &entities {
            let _ = state.entities.insert(entity.id(), entity.clone());
        }
        Ok(entities)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::DeleteById)?;
        Ok(state.entities.remove(id).is_some())
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::DeleteAll)?;
        let deleted = state.entities.len();
        state.entities.clear();
        Ok(deleted)
    }

    async fn delete_all_by_id(&self, ids: Vec<Id>) -> Result<usize, RepositoryError> {
        let mut state = self.state.write();
        state.begin_call(RepositoryOperation::DeleteAllById)?;
        let mut deleted = 0;
        for id in ids {
            if state.entities.remove(&id).is_some() {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Record {
        id: u64,
        value: &'static str,
    }

    impl Entity<u64> for Record {
        fn id(&self) -> u64 {
            self.id
        }
    }

    #[tokio::test]
    async fn tracks_calls_and_returns_scripted_failures_once() {
        let repository = MockRepository::<Record, u64>::new();
        let record = Record {
            id: 7,
            value: "seeded",
        };
        repository.seed(record.clone());
        repository.expect_failure(
            RepositoryOperation::FindAll,
            RepositoryError::Storage("planned failure".to_owned()),
        );

        assert_eq!(
            repository.find_by_id(&7).await.expect("find"),
            Some(record.clone())
        );
        assert_eq!(
            repository.find_all().await,
            Err(RepositoryError::Storage("planned failure".to_owned()))
        );
        assert_eq!(repository.find_all().await.expect("retry"), vec![record]);
        assert_eq!(repository.call_count(RepositoryOperation::FindById), 1);
        assert_eq!(repository.call_count(RepositoryOperation::FindAll), 2);
    }

    #[tokio::test]
    async fn find_all_by_id_tracks_one_ordered_operation_and_failure() {
        let repository = MockRepository::<Record, u64>::new();
        let first = Record {
            id: 7,
            value: "first",
        };
        let second = Record {
            id: 8,
            value: "second",
        };
        repository.seed(first.clone());
        repository.seed(second.clone());
        let failure = RepositoryError::Storage("planned batch find failure".to_owned());
        repository.expect_failure(RepositoryOperation::FindAllById, failure.clone());

        assert_eq!(repository.find_all_by_id(vec![8, 7]).await, Err(failure));
        assert_eq!(repository.count().await.expect("count after failure"), 2);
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
        assert_eq!(repository.call_count(RepositoryOperation::FindAllById), 3);
        assert_eq!(repository.call_count(RepositoryOperation::FindById), 0);
    }

    #[tokio::test]
    async fn exists_by_id_tracks_calls_and_consumes_scripted_failures() {
        let repository = MockRepository::<Record, u64>::new();
        repository.seed(Record {
            id: 7,
            value: "seeded",
        });
        let failure = RepositoryError::Storage("planned existence failure".to_owned());
        repository.expect_failure(RepositoryOperation::ExistsById, failure.clone());

        assert_eq!(repository.exists_by_id(&7).await, Err(failure));
        assert!(repository.exists_by_id(&7).await.expect("existing record"));
        assert!(!repository.exists_by_id(&8).await.expect("missing record"));
        assert_eq!(repository.call_count(RepositoryOperation::ExistsById), 3);
        assert_eq!(repository.call_count(RepositoryOperation::FindById), 0);
    }

    #[tokio::test]
    async fn exists_all_by_id_tracks_one_ordered_operation_and_failure() {
        let repository = MockRepository::<Record, u64>::new();
        repository.seed(Record {
            id: 7,
            value: "first",
        });
        repository.seed(Record {
            id: 8,
            value: "second",
        });
        let failure = RepositoryError::Storage("planned batch existence failure".to_owned());
        repository.expect_failure(RepositoryOperation::ExistsAllById, failure.clone());

        assert_eq!(repository.exists_all_by_id(vec![8, 7]).await, Err(failure));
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
        assert_eq!(repository.call_count(RepositoryOperation::ExistsAllById), 3);
        assert_eq!(repository.call_count(RepositoryOperation::ExistsById), 0);
    }

    #[tokio::test]
    async fn exists_any_by_id_tracks_one_operation_and_failure() {
        let repository = MockRepository::<Record, u64>::new();
        repository.seed(Record {
            id: 7,
            value: "first",
        });
        repository.seed(Record {
            id: 8,
            value: "second",
        });
        let failure = RepositoryError::Storage("planned any-existence failure".to_owned());
        repository.expect_failure(RepositoryOperation::ExistsAnyById, failure.clone());

        assert_eq!(repository.exists_any_by_id(vec![8, 7]).await, Err(failure));
        assert!(repository
            .exists_any_by_id(vec![99, 8, 7])
            .await
            .expect("at least one ID exists"));
        assert!(!repository
            .exists_any_by_id(vec![99])
            .await
            .expect("no ID exists"));
        assert!(!repository
            .exists_any_by_id(Vec::new())
            .await
            .expect("empty ID list"));
        assert_eq!(repository.call_count(RepositoryOperation::ExistsAnyById), 4);
        assert_eq!(repository.call_count(RepositoryOperation::ExistsById), 0);
    }

    #[tokio::test]
    async fn count_tracks_calls_and_consumes_scripted_failures() {
        let repository = MockRepository::<Record, u64>::new();
        repository.seed(Record {
            id: 7,
            value: "first",
        });
        repository.seed(Record {
            id: 8,
            value: "second",
        });
        let failure = RepositoryError::Storage("planned count failure".to_owned());
        repository.expect_failure(RepositoryOperation::Count, failure.clone());

        assert_eq!(repository.count().await, Err(failure));
        assert_eq!(repository.count().await.expect("count records"), 2);
        assert_eq!(repository.call_count(RepositoryOperation::Count), 2);
        assert_eq!(repository.call_count(RepositoryOperation::FindAll), 0);
    }

    #[tokio::test]
    async fn save_all_tracks_one_atomic_operation_and_failure() {
        let repository = MockRepository::<Record, u64>::new();
        let records = vec![
            Record {
                id: 7,
                value: "first",
            },
            Record {
                id: 8,
                value: "second",
            },
        ];
        let failure = RepositoryError::Storage("planned batch failure".to_owned());
        repository.expect_failure(RepositoryOperation::SaveAll, failure.clone());

        assert_eq!(repository.save_all(records.clone()).await, Err(failure));
        assert_eq!(repository.count().await.expect("count after failure"), 0);
        assert_eq!(
            repository
                .save_all(records.clone())
                .await
                .expect("retry batch"),
            records
        );
        assert_eq!(repository.call_count(RepositoryOperation::SaveAll), 2);
        assert_eq!(repository.call_count(RepositoryOperation::Save), 0);
    }

    #[tokio::test]
    async fn delete_all_by_id_tracks_one_atomic_operation_and_failure() {
        let repository = MockRepository::<Record, u64>::new();
        repository.seed(Record {
            id: 7,
            value: "first",
        });
        repository.seed(Record {
            id: 8,
            value: "second",
        });
        let failure = RepositoryError::Storage("planned batch delete failure".to_owned());
        repository.expect_failure(RepositoryOperation::DeleteAllById, failure.clone());

        assert_eq!(repository.delete_all_by_id(vec![7, 8]).await, Err(failure));
        assert_eq!(repository.count().await.expect("count after failure"), 2);
        assert_eq!(
            repository
                .delete_all_by_id(vec![7, 7, 8, 99])
                .await
                .expect("delete batch"),
            2
        );
        assert_eq!(
            repository
                .delete_all_by_id(Vec::new())
                .await
                .expect("delete empty batch"),
            0
        );
        assert_eq!(repository.call_count(RepositoryOperation::DeleteAllById), 3);
        assert_eq!(repository.call_count(RepositoryOperation::DeleteById), 0);
        assert_eq!(repository.count().await.expect("count after deletes"), 0);
    }

    #[tokio::test]
    async fn delete_all_tracks_one_atomic_operation_and_failure() {
        let repository = MockRepository::<Record, u64>::new();
        repository.seed(Record {
            id: 7,
            value: "first",
        });
        repository.seed(Record {
            id: 8,
            value: "second",
        });
        let failure = RepositoryError::Storage("planned delete-all failure".to_owned());
        repository.expect_failure(RepositoryOperation::DeleteAll, failure.clone());

        assert_eq!(repository.delete_all().await, Err(failure));
        assert_eq!(repository.count().await.expect("count after failure"), 2);
        assert_eq!(repository.delete_all().await.expect("delete all"), 2);
        assert_eq!(repository.delete_all().await.expect("delete empty"), 0);
        assert_eq!(repository.call_count(RepositoryOperation::DeleteAll), 3);
        assert_eq!(repository.call_count(RepositoryOperation::DeleteById), 0);
        assert_eq!(repository.call_count(RepositoryOperation::DeleteAllById), 0);
        assert_eq!(repository.count().await.expect("count after deletes"), 0);
    }

    #[tokio::test]
    async fn save_and_delete_failures_leave_records_unchanged() {
        let repository = MockRepository::<Record, u64>::new();
        let record = Record {
            id: 9,
            value: "saved",
        };
        let save_error = RepositoryError::Storage("planned save failure".to_owned());
        repository.expect_failure(RepositoryOperation::Save, save_error.clone());
        assert_eq!(repository.save(record.clone()).await, Err(save_error));
        assert_eq!(repository.find_by_id(&9).await.expect("missing"), None);
        assert_eq!(
            repository.save(record.clone()).await.expect("save retry"),
            record
        );

        let delete_error = RepositoryError::Storage("planned delete failure".to_owned());
        repository.expect_failure(RepositoryOperation::DeleteById, delete_error.clone());
        assert_eq!(repository.delete_by_id(&9).await, Err(delete_error));
        assert_eq!(
            repository.find_by_id(&9).await.expect("record remains"),
            Some(record)
        );
        assert!(repository.delete_by_id(&9).await.expect("delete"));
        assert!(!repository.delete_by_id(&9).await.expect("already deleted"));

        assert_eq!(repository.call_count(RepositoryOperation::Save), 2);
        assert_eq!(repository.call_count(RepositoryOperation::FindById), 2);
        assert_eq!(repository.call_count(RepositoryOperation::DeleteById), 3);
    }
}
