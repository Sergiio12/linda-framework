//! The real facade crate, compiled and exercised offline.
//!
//! `macro_contract_tests` links the facade *stand-in* because the
//! `#[linda_application]` main-path needs a `tokio::main` the inert double
//! cannot provide. This target compiles the **real** `crates/linda/src/lib.rs`
//! (as `--no-default-features --features data`, the configuration every
//! data-only project uses) against the harness's real rlib chain, so its
//! whole re-export surface — the 292 top-level data names, `linda::core::*`,
//! the auto-configuration module and the macros — has to resolve, and then
//! exercises it the way consuming code does.
//!
//! Futures here get one poll on a never-waking waker: everything these tests
//! drive is ready on the first poll (the in-memory repository's locks are
//! synchronous, the transactional wrapper's `begin`/`commit` doubles return
//! immediately), so the expansions **run**, not just compile.

use linda::core::{ConfigurationProperties, Environment};
use linda::data::Repository;
use linda::linda_application;
use linda::{build_keyset_select, KeysetPageRequest, SeekCursor, SortDirection, SqlDialect};
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

/// One poll: ready bodies run to completion, and a `None` here means the
/// future under test suspended — a failure, because everything these tests
/// drive is immediate.
fn poll_once<F: Future>(future: F) -> Option<F::Output> {
    struct NoWake;
    impl std::task::Wake for NoWake {
        fn wake(self: Arc<Self>) {}
    }
    let mut future = Box::pin(future);
    let waker: Waker = Arc::new(NoWake).into();
    let mut context = Context::from_waker(&waker);
    match future.as_mut().poll(&mut context) {
        Poll::Ready(output) => Some(output),
        Poll::Pending => None,
    }
}

/// The consuming code's record: the derive through the facade's own
/// re-export, on a struct whose first field is the identifier.
#[derive(Clone, linda::Repository)]
struct FacadeRecord {
    id: i64,
    name: String,
}

#[test]
fn repository_roundtrip_runs_through_the_real_facade() {
    let repository: linda::data::InMemoryRepository<FacadeRecord, i64> =
        linda::data::InMemoryRepository::new();
    let saved = poll_once(repository.save_all(vec![
        FacadeRecord {
            id: 1,
            name: String::from("leia"),
        },
        FacadeRecord {
            id: 2,
            name: String::from("luke"),
        },
    ]))
    .expect("save_all is immediate")
    .expect("saved");
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].name, "leia");
    let all = poll_once(repository.find_all())
        .expect("find_all is immediate")
        .expect("listed");
    assert_eq!(all.len(), 2);
    assert_eq!(
        linda::data::Entity::<i64>::id(&all[0]),
        all[0].id,
        "the derive's Entity impl keys on the id field"
    );
    let removed = poll_once(repository.delete_all_by_id(vec![1]))
        .expect("delete_all_by_id is immediate")
        .expect("deleted");
    assert_eq!(removed, 1);
    assert_eq!(repository.len(), 1);
}

/// The `#[transactional]` wrapper's database double: the engine name the
/// macro's parameter check accepts, with the `begin`/`into_inner`/`commit`/
/// `rollback` shape every real engine exposes. The SQLx-backed originals are
/// registry-bound and stay in CI; here both branches of the generated
/// wrapper — commit on success, rollback on error — actually execute.
struct SqliteDatabase;

struct SqliteTransaction;

struct SqliteBeginError(linda::data::RepositoryError);

impl SqliteBeginError {
    fn into_inner(self) -> linda::data::RepositoryError {
        self.0
    }
}

impl SqliteDatabase {
    async fn begin(&self) -> Result<SqliteTransaction, SqliteBeginError> {
        Ok(SqliteTransaction)
    }
}

impl SqliteTransaction {
    async fn commit(self) -> Result<(), linda::data::RepositoryError> {
        Ok(())
    }

    async fn rollback(self) -> Result<(), linda::data::RepositoryError> {
        Ok(())
    }
}

struct FacadeStore {
    repository: linda::data::InMemoryRepository<FacadeRecord, i64>,
}

impl FacadeStore {
    #[linda::transactional]
    async fn replace_all(
        &self,
        database: &SqliteDatabase,
        records: Vec<FacadeRecord>,
    ) -> Result<Vec<FacadeRecord>, linda::data::RepositoryError> {
        let ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
        self.repository.delete_all_by_id(ids).await?;
        self.repository.save_all(records).await
    }

    #[linda::transactional]
    async fn replace_all_and_fail(
        &self,
        database: &SqliteDatabase,
        records: Vec<FacadeRecord>,
    ) -> Result<Vec<FacadeRecord>, linda::data::RepositoryError> {
        let ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
        self.repository.delete_all_by_id(ids).await?;
        // The error branch: the wrapper must roll back and return it.
        Err(linda::data::RepositoryError::NotFound(String::from(
            "rollback",
        )))
    }
}

#[test]
fn transactional_wrapper_commits_and_rolls_back() {
    let store = FacadeStore {
        repository: linda::data::InMemoryRepository::new(),
    };
    let committed = poll_once(store.replace_all(
        &SqliteDatabase,
        vec![FacadeRecord {
            id: 1,
            name: String::from("leia"),
        }],
    ))
    .expect("the wrapped path is immediate")
    .expect("committed");
    assert_eq!(committed.len(), 1);
    assert_eq!(store.repository.len(), 1);

    let outcome = poll_once(store.replace_all_and_fail(
        &SqliteDatabase,
        vec![FacadeRecord {
            id: 2,
            name: String::from("luke"),
        }],
    ))
    .expect("the failing path is immediate");
    match outcome {
        Err(linda::data::RepositoryError::NotFound(key)) => assert_eq!(key, "rollback"),
        Err(other) => panic!("expected NotFound, got {other:?}"),
        Ok(_) => panic!("the error branch must return the failure"),
    }
    // The store still holds the committed record: the failing replacement
    // deleted nothing — its records were never saved — and the wrapper
    // rolled the transaction back.
    assert_eq!(store.repository.len(), 1);
}

/// One of the 292 top-level data re-exports, called the way consuming code
/// does: the keyset pagination query, on the PostgreSQL dialect.
#[test]
fn top_level_keyset_reexport_builds_a_postgres_query() {
    let cursor = SeekCursor::new("2026-10-29T08:00:00Z", "inv-0042").expect("cursor");
    let request = KeysetPageRequest::new(25, SortDirection::Desc)
        .expect("request")
        .after(cursor);
    let query = build_keyset_select(
        SqlDialect::Postgres,
        "invoices",
        &["id", "created_at", "total_cents"],
        "created_at",
        "id",
        &request,
    )
    .expect("built query");
    assert_eq!(query.dialect, SqlDialect::Postgres);
    assert!(
        query.sql.contains("\"invoices\""),
        "the PostgreSQL dialect quotes identifiers: {}",
        query.sql
    );
}

/// The configuration binding, the context and the standard
/// auto-configurations, all through the real facade's re-exports.
#[linda::configuration_properties(prefix = "application")]
struct ApplicationProperties {
    name: String,
}

#[test]
fn context_autoconfigures_through_the_facade() {
    let directory =
        std::env::temp_dir().join(format!("linda-facade-surface-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("temporary directory");
    std::fs::write(
        directory.join("application.toml"),
        "[application]\nname = \"petclinic\"\n",
    )
    .expect("application.toml");
    let environment = Environment::from_directory_with_variables(
        &directory,
        Vec::<String>::new(),
        Vec::<(String, String)>::new(),
    )
    .expect("environment");
    let properties = ApplicationProperties::bind(&environment).expect("bound");
    assert_eq!(properties.name, "petclinic");

    let context = linda::core::ApplicationContext::new(environment);
    let registered = context
        .register_configuration_properties::<ApplicationProperties>()
        .expect("registered");
    assert_eq!(registered.name, "petclinic");
    linda::autoconfigure::apply_all(&linda::autoconfigure::standard(), &context)
        .expect("standard auto-configurations applied");
    linda::log_info!(target: "app", "facade surface exercised");
    // The shutdown the generated mains call after `serve`. With no started
    // scheduler behind it, it is ready on the first poll; either way the
    // call shape through the facade is the contract.
    poll_once(context.shutdown());
}

/// The calendar registrar through the facade's macro re-export, with the
/// zoned cron shape the Angular dashboard documents.
#[linda::scheduled(cron = "0 30 8 * * MON-FRI", zone = "+02:00", name = "morning_round")]
async fn morning_round() {
    linda::log_debug!(target: "app::jobs", "morning round");
}

#[test]
fn zoned_calendar_registrar_registers_through_the_facade() {
    let scheduler = linda::core::JobScheduler::new();
    register_morning_round(&scheduler).expect("morning round registered");
    let description = scheduler
        .description_of("morning_round")
        .expect("on the calendar");
    assert_eq!(description.name, "morning_round");
    assert!(
        description.timing.cron_expression().is_some(),
        "the morning round is a calendar job"
    );
    assert_eq!(scheduler.job_count(), 1);
}

/// `#[linda_application]` on a non-main function passes through unchanged,
/// and the pass-through stays callable through the facade.
#[linda_application]
async fn facade_helper() -> u16 {
    7
}

#[test]
fn application_macro_passes_non_main_through() {
    assert_eq!(poll_once(facade_helper()).expect("immediate"), 7);
}
