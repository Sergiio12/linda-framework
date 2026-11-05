//! Linda's ergonomic attribute macros.
//!
//! The attributes preserve Rust's ordinary type system while generating only
//! explicit helpers: `#[component]` builds a context-backed constructor and
//! `#[configuration]` generates registration for declared `#[bean]` factories.

mod component;
mod configuration;
mod configuration_properties;
mod controller;
mod event_listener;
mod profile;
mod relational_record;
mod repository;
mod scheduled;
mod shared;
mod testing;
mod transactional;
mod validation;

use proc_macro::TokenStream;

/// Marks an async `main` function as a Tokio application entry point.
///
/// Non-main functions and synchronous functions are preserved unchanged.
#[proc_macro_attribute]
pub fn linda_application(_attributes: TokenStream, item: TokenStream) -> TokenStream {
    testing::application(_attributes, item)
}

/// Derives the Linda `Entity<Id>` contract from a struct's `id` field.
///
/// For tuple structs, the first field is the default identifier. A field marked
/// `#[id]` takes precedence. Generic identifier types must implement `Clone`.
/// The facade's `data` feature must be enabled.
#[proc_macro_derive(Repository, attributes(id))]
pub fn repository_derive(input: TokenStream) -> TokenStream {
    repository::expand(input)
}

/// Derives `linda::data::RelationalRecordContract` for column-mapped SQL persistence
/// across PostgreSQL, MySQL, MariaDB, Microsoft SQL Server, Oracle, and SQLite.
///
/// Supports `#[relational(table = "...")]` on the struct, `#[id]` on the primary-key
/// field, and `#[column(name = "...")]` on individual fields.
#[proc_macro_derive(RelationalRecord, attributes(relational, id, column))]
pub fn relational_record_derive(input: TokenStream) -> TokenStream {
    relational_record::expand(input)
}

/// Derives field-level validation from `#[validate(...)]` constraints.
///
/// Supported constraints are `required`, `email`, `length(min = N, max = N)`,
/// and numeric `range(min = N, max = N)`. The facade's `validation` feature must
/// be enabled when the generated implementation is used.
#[proc_macro_derive(Validate, attributes(validate))]
pub fn validation_derive(input: TokenStream) -> TokenStream {
    validation::expand(input)
}

/// Marks a component and generates `from_context` for its injected fields.
///
/// Named, tuple, and unit structs are supported. Injected fields use `Arc<T>`;
/// `Option<Arc<T>>` fields resolve optionally, and `Vec<Arc<T>>` collects all
/// registrations of a type in stable name order. `#[inject(name = "bean")]`
/// selects a named registration for required or optional fields. Other fields
/// become `from_context` arguments.
#[proc_macro_attribute]
pub fn component(_attributes: TokenStream, item: TokenStream) -> TokenStream {
    component::expand(item)
}

/// Adds controller metadata and routes to a struct or inherent `impl` block.
///
/// Applied to a struct, it consumes `#[inject]` fields and generates
/// `from_context` (including name-selected injections). Applied to an inherent impl,
/// it consumes `#[get]`, `#[post]`,
/// `#[put]`, `#[patch]`, and `#[delete]` method attributes and generates
/// `linda_register_routes` for those routes. Methods may use
/// `#[pre_authorize("role1,role2")]` when the facade's
/// `security` feature is enabled.
#[proc_macro_attribute]
pub fn rest_controller(attributes: TokenStream, item: TokenStream) -> TokenStream {
    controller::expand(attributes, item)
}

/// Marks a controller method as a GET endpoint; an annotated controller impl registers it.
#[proc_macro_attribute]
pub fn get(attributes: TokenStream, item: TokenStream) -> TokenStream {
    controller::validate_optional_path(attributes, item)
}

/// Marks a controller method as a POST endpoint; an annotated controller impl registers it.
#[proc_macro_attribute]
pub fn post(attributes: TokenStream, item: TokenStream) -> TokenStream {
    controller::validate_optional_path(attributes, item)
}

/// Marks a controller method as a PUT endpoint; an annotated controller impl registers it.
#[proc_macro_attribute]
pub fn put(attributes: TokenStream, item: TokenStream) -> TokenStream {
    controller::validate_optional_path(attributes, item)
}

/// Marks a controller method as a PATCH endpoint; an annotated controller impl registers it.
#[proc_macro_attribute]
pub fn patch(attributes: TokenStream, item: TokenStream) -> TokenStream {
    controller::validate_optional_path(attributes, item)
}

/// Marks a controller method as a DELETE endpoint; an annotated controller impl registers it.
#[proc_macro_attribute]
pub fn delete(attributes: TokenStream, item: TokenStream) -> TokenStream {
    controller::validate_optional_path(attributes, item)
}

/// Generates explicit bean registration for an inherent configuration `impl`.
///
/// Each method marked `#[bean]` is registered when the generated
/// `register_beans` method is called. Factory methods may be synchronous or
/// asynchronous, may accept `&ApplicationContext`, and may return either a
/// value or `Result<T, E>` where `E` implements `Error + Send + Sync + 'static`.
///
/// The generated method is asynchronous when any factory is asynchronous.
#[proc_macro_attribute]
pub fn configuration(attributes: TokenStream, item: TokenStream) -> TokenStream {
    configuration::expand(attributes, item)
}

/// Marks a factory method inside an inherent `#[configuration]` implementation.
///
/// By default, the bean name is the factory method name. Optional arguments are
/// `name = "..."` and `depends_on = "bean-a,bean-b"`. Dependencies are checked
/// by `ApplicationContext::start`.
#[proc_macro_attribute]
pub fn bean(_attributes: TokenStream, _item: TokenStream) -> TokenStream {
    syn::Error::new(
        proc_macro2::Span::call_site(),
        "#[bean] must be used on a method inside a #[configuration] impl",
    )
    .to_compile_error()
    .into()
}

/// Binds externalized configuration into a struct with named fields.
///
/// `#[configuration_properties(prefix = "app.pet")]` implements
/// `linda::core::ConfigurationProperties` and adds a `from_environment`
/// constructor, so `app.pet.name` binds to `name`, nested structs consume
/// `app.pet.<field>.<child>`, `Vec<T>` fields read comma-separated values, and
/// `Option<T>` fields are optional. `String`, `bool`, integer, and float fields
/// parse through `FromStr`; `bool` accepts Linda's relaxed spellings.
///
/// Field options are `#[property(name = "segment")]` to rename one property and
/// `#[property(default = "value")]` to supply a literal default for a required
/// field. Binding reports `MissingProperty`, `InvalidValue`, or `ExpectedObject`
/// with the fully qualified key, and the generated code only depends on
/// `linda::core`, so no feature flag is required.
#[proc_macro_attribute]
pub fn configuration_properties(attributes: TokenStream, item: TokenStream) -> TokenStream {
    configuration_properties::expand(attributes, item)
}

/// Wraps an async method in an explicit database transaction.
///
/// The method must accept exactly one `&SqliteDatabase`, `&PostgresDatabase`,
/// `&MySqlDatabase`, `&MariaDbDatabase`, `&MssqlDatabase`, or `&OracleDatabase`
/// and return `Result<T, E>`, where `E: From<sqlx::Error>`.
/// Linda's `RepositoryError` converts raw `sqlx::Error` values as well as the
/// adapters' `SqlxError` wrapper, so it can be used directly.
///
/// The body can use the generated `transaction` binding with repository
/// `*_in_transaction` methods; the transaction commits on success and rolls
/// back on error. The expansion only calls `begin`, `commit`, and `rollback` on
/// the annotated parameter, so the same macro serves all six engines and
/// works in any crate that exposes the adapter types.
///
/// Use `#[transactional(transaction = "tx")]` to choose a different binding.
/// The matching `data-sqlx`, `data-postgres`, or `data-mysql` feature must be
/// enabled.
#[proc_macro_attribute]
pub fn transactional(attributes: TokenStream, item: TokenStream) -> TokenStream {
    transactional::expand(attributes, item)
}

/// Marks an item as conditional on active profiles.
///
/// ```ignore
/// #[profile("dev", "!prod")]
/// #[component]
/// struct DevSeeder;
///
/// let seeder = DevSeeder::from_context(&context)?;
/// context.register_named_arc_if_profile(
///     DevSeeder::BEAN_NAME,
///     DevSeeder::PROFILES,
///     std::sync::Arc::new(seeder),
///     Vec::new(),
/// )?;
/// ```
///
/// Expressions are string literals evaluated with OR semantics: `"dev"` matches
/// when that profile is active, `"!prod"` matches when it is not, and
/// `"default"` matches when no profile is active. The generated inherent impl
/// carries `PROFILES`, the snake-cased `BEAN_NAME`, and
/// `matches_active_profile(&Environment)`. Use
/// `Environment::matches_all_profiles` (or `ProfileCondition::all`) when every
/// expression must hold.
#[proc_macro_attribute]
pub fn profile(attributes: TokenStream, item: TokenStream) -> TokenStream {
    profile::expand(attributes, item)
}

/// Subscribes a free function to application events.
///
/// The function must take exactly one shared reference to the event type, must
/// not be `async`, generic, or return a value, and the macro keeps it while
/// adding a `register_<name>` companion that subscribes it to an
/// `ApplicationContext`:
///
/// ```ignore
/// #[event_listener]
/// fn on_pet_created(event: &PetCreated) {
///     println!("created {}", event.name);
/// }
///
/// let _subscription = register_on_pet_created(&context);
/// ```
#[proc_macro_attribute]
pub fn event_listener(attributes: TokenStream, item: TokenStream) -> TokenStream {
    event_listener::expand(attributes, item)
}

/// Declares a comma-separated role policy for routes inside `#[rest_controller]` impls.
///
/// Outside those impls this attribute preserves the item unchanged.
/// Marks an async free function as a background job and generates its
/// `register_<name>` companion.
///
/// ```ignore
/// #[scheduled(fixed_rate = "30s", initial_delay = "5s", name = "inventory")]
/// async fn pet_inventory() {
///     println!("counting pets");
/// }
///
/// register_pet_inventory(&context.scheduler())?;
/// ```
///
/// ```ignore
/// // …or on the calendar, with a cron expression:
/// #[scheduled(cron = "0 30 8 * * MON-FRI", name = "morning_round")]
/// async fn morning_round() -> Result<(), String> {
///     println!("good morning");
///     Ok(())
/// }
///
/// // …on another clock, when the deployment is not in UTC:
/// #[scheduled(cron = "0 30 8 * * MON-FRI", zone = "+02:00", name = "local_morning")]
/// async fn local_morning() {
///     println!("still good morning");
/// }
/// ```
///
/// ```ignore
/// // …and with a limit per attempt plus another chance when a run fails:
/// #[scheduled(
///     fixed_rate = "1m",
///     timeout = "30s",
///     retry = 3,
///     backoff = "10s",
///     backoff_multiplier = 2
/// )]
/// async fn inventory() -> Result<(), String> {
///     sync_inventory().await
/// }
/// ```
///
/// ```ignore
/// // …or parked from the moment it is registered, for a job an operator starts by
/// // hand — it is listed and counted like any other, and `resume` (or
/// // `scheduling.jobs.<name>.paused = false`) is the way back to its cadence:
/// #[scheduled(fixed_rate = "1h", name = "report", paused = true)]
/// async fn report() {
///     rebuild_report().await;
/// }
/// ```
///
/// Exactly one of `fixed_rate`, `fixed_delay`, or `cron` is required. The two
/// durations are strings such as `"250ms"`, `"30s"` or `"2m"`, validated while
/// expanding, so a typo fails the build; the cron expression is a string such as
/// `"0 0 3 * * *"` (five or six fields, with `L` for the last day of the month)
/// that is read when the job is registered, because there is exactly one cron
/// parser and it lives in `linda-core` — a bad expression therefore fails the
/// startup with the field that broke, and never disagrees with the one the
/// scheduler uses. `zone = "+02:00"` reads the same fields on another clock and
/// only applies to `cron`; the offset travels to the core's zone parser, so a
/// named zone is rejected with that reason instead of being guessed. Jobs must be
/// async, take no arguments, and return either `()` or `Result<(), E: Display>`;
/// use `JobScheduler::schedule` (or `schedule_cron`) directly when a job needs
/// captured dependencies.
///
/// `paused = true` registers the job parked: visible in `/actuator/jobs` as
/// `paused` with its counters, not cycling until `JobScheduler::resume` hands it
/// back its cadence. `paused = false` says what a job does without the option, so it
/// is refused rather than read as a decision nobody made.
///
/// `timeout = "30s"` limits one attempt: a run that outlives it is cut and counted
/// as a failure (`timed out after 30s`), which is what feeds the retry policy —
/// the limit is per attempt, so three attempts of thirty seconds may take ninety.
/// `retry = 3` attempts a failing run up to three times, waiting `backoff`
/// (`"10s"`, `"500ms"`, …) before the second attempt and multiplying that wait by
/// `backoff_multiplier` after every further failure; both wait options need
/// `retry` above one, because a job that attempts once has nothing to wait for,
/// and the job must return `Result<(), E>` so there is a failure to retry.
/// Every attempt counts as a run in `/actuator/jobs`, and the same policy can be
/// written in configuration with `scheduling.jobs.<name>.timeout`,
/// `.max-attempts`, `.backoff`, and `.backoff-multiplier`.
#[proc_macro_attribute]
pub fn scheduled(attributes: TokenStream, item: TokenStream) -> TokenStream {
    scheduled::expand(attributes, item)
}

#[proc_macro_attribute]
pub fn pre_authorize(_attributes: TokenStream, item: TokenStream) -> TokenStream {
    item
}

/// Converts an async function into a Tokio test.
#[proc_macro_attribute]
pub fn linda_web_test(attributes: TokenStream, item: TokenStream) -> TokenStream {
    testing::tokio_test_attribute(attributes, item)
}

/// Converts an async function into a Tokio data test.
#[proc_macro_attribute]
pub fn linda_data_test(attributes: TokenStream, item: TokenStream) -> TokenStream {
    testing::tokio_test_attribute(attributes, item)
}
