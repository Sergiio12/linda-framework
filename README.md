# Linda Framework

Linda is a modular Rust backend framework inspired by Spring Boot. This repository contains a working starter ecosystem: an IoC container and environment, a typed application-event bus, a background job scheduler with graceful draining, profile-conditional beans, runtime-configurable logging, procedural-macro helpers, conditional auto-configuration, an Axum-based web starter, repository abstractions, security primitives, actuator endpoints, test utilities, a project generator, and a Petclinic example.

> **Project status:** Linda is an early-stage framework (0.1.0), not a drop-in Spring replacement. Rust does not permit general runtime field injection or arbitrary compile-time discovery of types. Linda makes registration explicit; `#[component]` provides context-backed constructors for required, optional, and collection `Arc<T>` fields marked `#[inject]`. Conditional proc-macro attributes are build-environment gates, while runtime conditions use `linda-autoconfigure`.

## Linda Studio · interactive website

[**Linda Studio**](examples/linda-studio/README.md) is a complete Spanish-language website with framework guides, a module catalog, architecture diagrams, search, and an API playground. Its independent Rust backend uses Linda's IoC, controller macros, repository, validation, OpenAPI, and Actuator. An explicitly labeled Node demo is available for environments without Rust; it is not the framework backend. See the [architecture analysis](docs/linda-studio-analisis.md) for integration decisions and verification limits.

## Workspace

| Crate | Purpose |
| --- | --- |
| `linda-core` | `ApplicationContext`, singleton beans, dependency graph, profiles and TOML environment |
| `linda-macros` | Application, component, configuration, configuration-properties binding, controller, route and test attributes |
| `linda-autoconfigure` | Runtime property / missing-bean conditions |
| `linda-autoconfigure-macros` | Compile-time property / component-presence gates |
| `linda-starter-web` | Axum app builder, typed handlers, route metadata and OpenAPI document endpoint |
| `linda-starter-data` | Async repository contract, in-memory repository, SQLx pools for SQLite/PostgreSQL/MySQL, JSON repositories for all three engines, and SQLite relational mapping |
| `linda-starter-security` | HS256 JWT, OAuth2 Authorization Code with PKCE, Argon2 password hashing, role checks and CORS policy |
| `linda-starter-actuator` | Health, configurable health groups with liveness/readiness probes, `/actuator/info`, beans/configprops/env/events/jobs/loggers/caches introspection, an endpoint index with selectable exposure (`management.endpoints.web.*`), a bounded record of the served HTTP exchanges (`/actuator/httpexchanges`), a route map of the application and the framework (`/actuator/mappings`), a startup timeline (`/actuator/startup`), Spring Boot-style tagged `/actuator/metrics` JSON with `?tag=key:value` filters, Prometheus metrics, HTTP instrumentation, tracing, and optional SQLx health checks for SQLite/PostgreSQL/MySQL |
| `linda-starter-test` | In-process web client and test context |
| `linda-starter-validation` | Request validation and RFC 9457 Problem Details responses |
| `linda` | Feature-gated facade |
| `cargo-linda` | Project generator and restart-on-change development runner |

## Quick start

There are three ways to get the CLI, and the framework itself is published as crates on crates.io.

Install the prebuilt binary — no Rust toolchain needed to run it:

```sh
# Linux and macOS
curl -fsSL https://raw.githubusercontent.com/Sergiio12/linda-framework/main/install-release.sh | sh
```

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/Sergiio12/linda-framework/main/install-release.ps1 | iex
```

```sh
cargo linda new hello-linda --starters web,actuator
cd hello-linda
cargo run
```

Both installers check the SHA-256 published with the archive before putting the binary on your `PATH`, and install nothing when it does not match. `cargo install cargo-linda` compiles the same tool from crates.io, and to develop the framework itself install Rust (stable, 1.88 or newer) plus a C compiler (needed when checking the optional SQLite adapter) and run the checkout installer:

```sh
./install.sh
```

Generated projects are Rust applications and need a toolchain to build. With no Linda checkout next to it, the binary writes `linda = { version = "0.1.0", ... }` into the generated `Cargo.toml`, so that version has to exist on crates.io; with the checkout at hand the dependency is a local path instead. See [Distribution and releases](docs/distribucion.md) for what each archive contains, how it is verified and how a release is cut.

For graphical project creation, run `cargo linda ui` and open `http://127.0.0.1:8787`; Linda Initializr lets you configure the project name, Rust edition, numeric semantic version, optional description, starters, and HTTP port, then previews `Cargo.toml` and `application.toml` before downloading a ZIP. The server binds to loopback by default.

The generator supports `web`, `data`, `data-sqlx`, `data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, `data-oracle`, `security`, `actuator`, `actuator-sqlx`, `actuator-postgres`, `actuator-mysql`, `actuator-mariadb`, `actuator-mssql`, `actuator-oracle`, `validation`, and `test`. `data-sqlx` uses embedded SQLite; `data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, and `data-oracle` generate server pools, migrations, and a sample JSON repository using Serde, with matching `actuator-*` health checks. SQLite can be in-memory or file-backed; the server-database starters generate `compose.yaml` for local development and accept an external URL through `LINDA_DATABASE_URL`. The `data` starter includes an in-memory repository example. Generated applications load `application.toml`, then a `.env` file if the checkout has one, then `LINDA_*` environment variables, and default to the `dev` profile: a local value wins over the repository's files and an exported variable wins over `.env` (`cargo linda run` forwards the file to the application). Every generated project ships a `.env.example` with the names it reads and keeps the real `.env` out of Git. It writes an isolated Cargo workspace; when `cargo-linda` is built from this checkout, keep the checkout available while building the generated project. The generated project defaults to `0.0.0.0:8080`. `cargo linda config show` prints the effective configuration with the source of every value (the terminal counterpart of `/actuator/env`), `cargo linda config show --json` prints that same payload, and `cargo linda config get <key>` reports the winning value with the values it overrode, and `cargo linda config export` freezes the effective configuration as a `.env` (`--format toml` for a flat document) that the application reads back, masking credentials unless `--include-secrets` is given. The development command `cargo linda run` watches Rust sources, TOML configuration, SQL migrations, and `Cargo.lock`, then restarts `cargo run` after changes; Ctrl-C stops the watcher and its application process tree. Use `cargo linda run --no-watch` for a single run. `cargo linda run --qr` (and `cargo linda ui --qr`) prints a scannable QR code for the address the application announces, rewritten to this machine's network address when the application listens on loopback, so the application can be opened on a phone; `--ec L|M|Q|H`, `--qr-ascii`, and `--qr-invert` tune the code without any third-party dependency.

The framework is the library and the demo is a consumer of it: `crates/` is the Cargo workspace that gets published, and `examples/petclinic-rust` lives outside it with its own manifest, asking for `linda` by version (`version = "0.1.0"`, plus a `path` shortcut while the checkout is at hand) exactly like an application that depends on the published crates:

```sh
cd examples/petclinic-rust
cargo run
```

The example runs its SQLx migration from `migrations/` and persists relational pet records to `petclinic.db`; `/actuator/health` also checks the SQLite pool. It exposes `GET /api/v1/pets`, `GET /api/v1/pets/{id}`, `POST /api/v1/pets`, `PUT /api/v1/pets/{id}`, `PATCH /api/v1/pets/{id}`, and `DELETE /api/v1/pets/{id}` (Axum 0.7 route syntax is `:id`). A fullstack Angular SPA in [`examples/petclinic-angular`](examples/petclinic-angular/README.md) consumes the API for listing, searching, viewing, creating, editing, and deleting pets. Run it alongside the backend using the [integration guide](docs/angular-integration.md); its footer shows the identity, active profiles and uptime from `/actuator/info`, the event total from `/actuator/events`, the `linda_http_requests_total` counter from `/actuator/metrics` (the footer names its labels in a tooltip, because that counter can be narrowed by tag), and one chip per health probe the backend announces (green, coral, or grey when a probe answered nothing at all). Frontend checks run independently through npm.

## Using the facade

```toml
[dependencies]
linda = { version = "0.1", default-features = false, features = ["web", "data", "actuator"] }
```

Available facade features are `web` (enabled by default), `data`, `data-sqlx`, `data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, `data-oracle`, `security`, `actuator`, `actuator-sqlx`, `actuator-postgres`, `actuator-mysql`, `actuator-mariadb`, `actuator-mssql`, `actuator-oracle`, `validation`, `test`, and `all`. Database drivers are optional and are not enabled by `all`; activate one explicitly.

SQLite provides `SqliteJsonRepository<T, Id>` for JSON documents and `SqliteRepository<T, Id>` for relational mappings. The server engines — PostgreSQL, MySQL, MariaDB, SQL Server, and Oracle — each provide a JSON `Repository<T, Id>` adapter (`PostgresJsonRepository`, `MySqlJsonRepository`, `MariaDbJsonRepository`, `MssqlJsonRepository`, `OracleJsonRepository`) alongside a connection pool, migrations, transactions, ping, and direct SQL through `linda::data::sqlx`. The JSON adapters create a key/payload table on construction and use a stable, unique `ToString` ID; external SQL IDs are limited to 512 UTF-8 bytes. Server pools connect to local containers or managed external servers. `actuator-*` enables the matching database health check.

`SqliteRepository` requires an explicit `SqliteRecord<Id>` mapping and application-owned migrations; `SqliteRecord::COLUMNS` must match the order of `sqlite_values`, while `from_sqlite_row` decodes selected columns. The relational adapter does not create a schema implicitly and is not an ORM. Repository adapters provide generic find/list/save/delete operations; batch saves and selected deletes are atomic for SQLx JSON adapters. The SQLite relational adapter also exposes transaction-scoped variants; SQLite save uses upsert semantics.

The actuator exposes `/actuator/health`, `/actuator/health/liveness`, `/actuator/health/readiness`, `/actuator/info`, `/actuator/beans`, `/actuator/configprops`, `/actuator/metrics`, `/actuator/metrics/{name}`, and `/actuator/prometheus`. `Actuator::with_application_context(context)` attaches an `ApplicationContext`: `/actuator/beans` then lists registered beans with their type, scope, and dependencies, and `/actuator/configprops` lists every bound configuration prefix with its environment values, masking keys that look like credentials (`password`, `secret`, `token`, `credential`, `api-key`, `private-key`) as `****`. Both endpoints answer with empty collections when no context is attached, and the context is read per request. `/actuator/info` serves nested JSON built with `Actuator::with_info("app.name", ...)`: dotted keys create objects, and the generated CLI projects register `app.name` and `app.version`. The response always includes a `spring` section with `uptime` (seconds), `start-time` (epoch milliseconds), and `profiles` (from `Actuator::with_active_profiles`). `Actuator::with_uptime_health_check()` registers the built-in always-`UP` `uptime` component. Histograms in `/actuator/prometheus` carry the OpenMetrics `<name>_created` line. `/actuator/metrics` lists metric names and `/actuator/metrics/{name}` returns a Spring Boot-style snapshot (`COUNT`, `VALUE`, `TOTAL_TIME`, `MAX`, plus cumulative histogram buckets where the last bucket has no `le` and represents `+Inf`); unknown names return `404` with `{"error":"unknown metric","name":"..."}`. A metric is one series per label set, the way Micrometer stores it: the aggregating read sums the series and publishes the labels they carry in `availableTags`, and `?tag=key:value` — once per key, percent escapes and `+` decoded, the value split at the first colon — narrows it to the series carrying every one of them. A filter that cannot be read is answered with `400` and the complaint instead of being ignored, and a filter matching no series is the same `404` an unknown name gets. `management.metrics.tags.*` adds common tags to every measurement (an explicit tag of the same key wins) and `management.metrics.web.server.max-uri-tags` bounds how many distinct route templates the `uri` label of the HTTP metrics distinguishes (default 100, `0` drops the label); both are read by `Actuator::with_metric_environment(&environment)`, and a malformed key or value fails the startup with the property that carried it. `MetricsAutoConfiguration`, part of `linda::autoconfigure::standard()`, registers a `MetricsRegistry` carrying those common tags, and `Actuator::with_application_context` adopts that bean, so a measurement the application takes with `context.get::<MetricsRegistry>()?.increment(...)` is the series the endpoints serve and the Prometheus document renders; `Actuator::with_metrics_registry(registry)` serves a registry of your own instead. Health checks run concurrently with a five-second per-check timeout, configurable with `.with_health_timeout(Duration)`. The aggregate and readiness endpoints return `503` if a check fails; liveness is independent of dependencies. Health groups give each probe its own question and its own route: `liveness` and `readiness` exist by default, `[management.endpoint.health.group.database] include = "sqlite"` — read by `Actuator::with_health_environment(&environment)` — registers `/actuator/health/database` over just that indicator, `exclude` wins over `include`, `*` means every indicator, an empty `include` means none, a group written in configuration extends the default of its name, and a malformed group fails the startup with the key that carried it. `show-details` decides whether a report says why a component failed (per group too, through `HealthGroup::with_show_details`) and `show-components = false` leaves a report as `{"status":"UP"}`; the aggregate also announces the names of the probes under it in `groups`, which is what the dashboard footer turns into chips. Health-check details are hidden by default; call `.expose_health_details(true)` only when access to the endpoint is restricted to trusted clients. With `actuator-sqlx`, register `linda::SqliteHealthCheck::new(database)` as a health indicator; it probes the pool with `SELECT 1` and uses a generic failure detail. `MetricsRegistry::observe` records Prometheus histograms with cumulative default buckets; call `register_histogram` first to configure finite, strictly increasing custom buckets. The registry rejects non-finite samples and metric names that would collide with histogram-generated samples. `Actuator::instrument_router(router)` can wrap a fully assembled Axum router once to record `linda_http_requests_total` and `linda_http_request_duration_seconds`; merge the actuator routes first if they should be counted too. These metric names are reserved by the middleware. `Actuator::with_configuration_sources(sources)` enables `POST /actuator/refresh`, which re-reads those configuration files and the `.env` they sit next to, reports what changed (with `previous`, `current`, and `origin` per key, secrets masked), re-binds registered configuration properties, publishes `EnvironmentChangeEvent`, and counts every reload in `linda_config_refresh_total`; a failed reload answers `500` leaving the running environment untouched, and without sources the endpoint answers `501`. `/actuator/env` attributes the effective configuration to its origin: every source applied (`application.toml`, `application-<profile>.toml`, `linda.environment` for `LINDA_*` variables, and `linda.programmatic` for values set in code) is listed with the highest precedence first, each value carries its `origin`, overridden values stay visible in the source that provided them, and credential-shaped values are masked like `configprops` does, and `/actuator/events` (a Linda extension) lists every event type seen by the context bus with live listener counts and cumulative publications. `/actuator/jobs`, another extension, describes the context scheduler: timing kind (`fixedRate`, `fixedDelay`, or `cron`), the period or the calendar expression with the clock it is read in (`zone`, `null` for UTC) and its next occurrence, whether the cadence in force came from configuration rather than the registration (`overridden`), how many attempts a failing run gets, the wait between them, and the cap on each attempt (`maxAttempts`, `backoffMillis`, `backoffMultiplier`, `timeoutMillis`), initial delay, state (`scheduled`/`running`/`paused`/`draining`/`stopped`), whether an attempt is executing right now (`inFlight`), the recent runs with their duration and error (`runs`), executions, failures, and the last error. `GET /actuator/jobs/{name}` reads one job with the same row, and `POST /actuator/jobs/{name}/run`, `/pause`, and `/resume` control it at runtime — park a cadence without losing its counters, hand it back, or run it once out of cadence — and answer with the job as it stands.

The management endpoints are configured, not hard-coded: `management.endpoints.web.base-path` moves them all under another prefix (root with `"/"`), and `management.endpoints.web.exposure.include` / `exclude` decide which ones are served — a `*` stands for every endpoint, exclude wins, and an excluded endpoint is not registered at all, so it answers `404`. The index at the base path (`GET /actuator`) is always served and lists every known endpoint with its path, methods, one-line description, and `enabled` flag, including the ones the exposure policy turned off; `Actuator::with_management_environment(&environment)` reads the three properties and fails the startup on a base path that cannot prefix a route.

`/actuator/httpexchanges`, one more extension shaped like Spring Boot's endpoint, lists the requests the process served. Recording is opt-in: `Actuator::with_exchange_recording(capacity)` installs a bounded recorder and `Actuator::record_exchanges(router)` wraps the router with the layer that captures each exchange — without a recorder the router comes back untouched, so applying it is always safe — and the endpoint answers `404` explaining how to turn it on when nothing is recording. The layer sees the request before it is routed, so a `404` from the router is recorded too, and it times the whole exchange, which is what a client actually waits for. Every exchange carries the method, the URI, the response status, `timeTaken` as an ISO-8601 duration (`PT0.0015S`) together with `durationMillis` and `durationMicros`, and its headers as **ordered** `{"name","value"}` pairs — HTTP allows the same name twice — with credential-shaped values (`authorization`, `cookie`, `set-cookie`, `x-api-key`, …) already masked before they reach the buffer. The payload also reports the recorder's own state: `capacity`, `recorded`, `dropped` (a full buffer drops the oldest and counts it, never storing a partial exchange), and the `successes`/`errors` split, where anything outside `2xx`/`3xx` counts as an error. Newest first, and `?limit=<n>` bounds the answer (50 by default). The Angular dashboard shows it in its **Peticiones** panel, and the index in its **Endpoints** panel.

`Actuator::with_routes(routes)` turns on `/actuator/mappings`, the table of every path the server answers: one row per path and publisher — `application` for the routes the application registers (a controller's `linda_route_descriptions()` metadata is enough), `actuator` for the management endpoints — with the methods each one accepts, grouped by exact path so `/pets` and `/pets/:id` are different rows. The framework's own rows come from `ACTUATOR_ENDPOINTS`, so an endpoint the exposure policy turned off is not there (it is not registered either), the index of the base path appears as `index`, and every route carries the id of the endpoint that published it. `?origin=application|actuator` narrows the rows — an unknown origin answers `400` naming the value — while `routesByOrigin` always reports both totals, because filtering tells you what you asked for and the totals tell you what you left out.

`Actuator::with_startup_recording(n)` (or `with_startup_recorder` with the recorder the application writes to) turns on `/actuator/startup`, the timeline of what the application did while it was coming up: each step carries its name, the moment it was recorded, its duration as microseconds, milliseconds, and an ISO-8601 string (`PT0.0015S`), and its details as an object. Steps are read oldest first — a timeline reads forward — `?limit=<n>` takes the tail, and the payload reports `totalDurationMicros` as the sum of the **recorded** steps rather than the time the process took to come up, plus `dropped` for the steps a full buffer lost. Nothing is recorded automatically: the application records a step where it knows the boundaries of its own work, which is why the generated projects create the recorder before they read the configuration.

### External PostgreSQL/MySQL connections

`data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, and `data-oracle` enable SQLx pools and JSON `Repository<T, Id>` adapters for server databases without pulling them into default builds. Each engine's database type provides bounded pools, `ping`, explicit transactions, direct statement execution, and runtime migrations. Use `linda::data::sqlx` for parameterized queries and driver-specific SQL; the existing column-mapped relational adapter remains SQLite-only.

```sh
cargo linda new orders --starters web,actuator-postgres
cd orders
docker compose up -d db
cargo run
```

The generated `compose.yaml` is for local development only. For a managed database, set `LINDA_DATABASE_URL` to its SQLx URL (including the provider's TLS settings); do not commit production credentials. MySQL is available with `--starters web,actuator-mysql`.

```rust
use linda::data::{sqlx, PostgresDatabase};

let database_url = environment.get_or(
    "database.url",
    "postgres://user:password@db.example:5432/orders",
);
let database = PostgresDatabase::connect(&database_url, 10).await?;
database.run_migrations("migrations").await?;
let _row = sqlx::query("SELECT 1").fetch_one(database.pool()).await?;
```

For document-like data, use the same `Repository<T, Id>` contract as the in-memory and SQLite adapters. Add Serde to the application manifest for its entity types:

```toml
serde = { version = "1", features = ["derive"] }
```

```rust
use linda::data::{PostgresJsonRepository, Repository};

#[derive(linda::Repository, serde::Serialize, serde::Deserialize)]
struct Account {
    id: i64,
    email: String,
}

let accounts = PostgresJsonRepository::<Account, i64>::new(database.clone(), "accounts").await?;
accounts.save(Account { id: 1, email: "ada@example.test".into() }).await?;
let account = accounts.find_by_id(&1).await?;
```

Use `MySqlJsonRepository` for MySQL. These adapters store JSON payloads and automatically create a simple key/payload table; they are not replacements for a relational schema or an ORM. Their bulk saves and selected deletes use transactions, and both expose the same `*_in_transaction` methods as SQLite so a caller can mix reads and writes in one unit of work:

```rust
let mut transaction = database.begin().await?;
repository.save_all_in_transaction(&mut transaction, accounts).await?;
let existing = repository
    .find_all_by_id_in_transaction(&mut transaction, requested_ids)
    .await?;
transaction.commit().await?;
```

High-volume relational queries should still use `linda::data::sqlx` directly.

### IoC and environment

```rust
use linda::core::{ApplicationContext, EnvironmentBuilder};
use std::sync::Arc;

let environment = EnvironmentBuilder::new()
    .profile("dev")
    .property("server.port", "8080")
    .build();
let context = ApplicationContext::new(environment);
context.register_arc(Arc::new(String::from("bean")))?;
context.start()?;
let bean = context.get::<String>()?;
```

`ApplicationContext` supports one type-default bean per concrete Rust type, plus any number of explicitly named beans. `get::<T>()` resolves the type-default bean or the sole named bean of that type; if several named beans match, it reports ambiguity instead of choosing silently. Use `get_named::<T>("name")` for one registration, `get_all::<T>()` to collect every registration in stable name order, or `get_all_named::<T>()` when registration names are needed. `get_optional::<T>()` and `get_optional_named::<T>("name")` provide non-erroring optional lookups. Register dependencies by bean name with `register_with_dependencies`; `start()` validates missing dependencies and rejects cycles before freezing registration. `Environment::from_directory` reads `application.toml`, then `application-{profile}.toml`, then the `.env` file of the same directory; nested TOML tables become dotted keys, strings retain their contents, and arrays are flattened to comma-separated values. The `.env` reader (`linda_core::dotenv`) accepts comments, `export`, quoted values and single-quoted literals, and reports the exact line of anything it cannot read; `.env` values are attributed to the `.env` source in `/actuator/env` and `cargo linda config`. Profile names allow ASCII letters, digits, hyphens, underscores, and dots. Environment variables prefixed with `LINDA_` override file properties (`LINDA_SERVER__PORT` maps to `server.port`). Logging levels come from `logging.level.*` and read back through `/actuator/loggers`; `logging.file.name` (or `logging.file.path`, which writes `linda.log` inside a directory) also writes every accepted record to a file next to the console, rotating it by `logging.file.max-size` and keeping `logging.file.max-files` backups; `GET /actuator/logfile` serves its tail as text or, with `?format=json`, as a document that says how many lines were left out. `Actuator::with_exchange_recording(n)` plus `record_exchanges` make `GET /actuator/httpexchanges` list the last requests with their duration, status, and masked headers, reporting how many were dropped when the buffer filled.

A component can request `Arc<T>` fields from the context:

```rust
use linda::component;
use std::sync::Arc;

#[component]
struct PetService {
    #[inject]
    repository: Arc<PetRepository>,
}

// After registering PetRepository:
// let service = PetService::from_context(&context)?;
```

The macro consumes the field marker and generates `from_context`. Required injected fields use `Arc<T>`; optional fields use `Option<Arc<T>>` and resolve to `None` when no matching bean is available. Collection fields use `Vec<Arc<T>>` and receive every registered bean of that type in stable registration-name order (or an empty vector when none exist). Use `#[inject(name = "pet_repository")]` to select a named bean for a required or optional field; named collection injection is rejected because a collection always resolves all registrations. Bare `#[inject]` uses type lookup. The same syntax works on `#[rest_controller]` structs. Named, tuple, and unit components are supported. `#[rest_controller]` on a struct also generates its `from_context` constructor and base-path constant; on an inherent impl, it registers method routes. Registration remains explicit and visible in application startup code. Put route methods inside an inherent impl annotated with `#[rest_controller("/api/v1/pets")]`; `#[get]`, `#[post]`, `#[put]`, `#[patch]`, and `#[delete]` methods become Axum handlers and are included in generated route metadata:

```rust
#[rest_controller("/api/v1/pets")]
impl PetController {
    #[get("/:id")]
    async fn get_pet(&self, Path(id): Path<i64>) -> Result<Json<Pet>, StatusCode> {
        // controller logic
    }

    #[get("/admin")]
    #[pre_authorize("admin,editor")]
    async fn admin_dashboard(&self) -> &'static str {
        "restricted"
    }
}

let router = PetController::linda_register_routes(Router::new(), Arc::new(controller));
```

Controller base paths and endpoints may include or omit leading and trailing slashes. Generated routes and their metadata are normalized to absolute paths; for example, `api/v1/` plus `pets/` becomes `/api/v1/pets`.

The macro also exposes `linda_route_descriptions()` for OpenAPI output. `#[pre_authorize("admin,editor")]` on a generated route enforces any listed role against JWT claims; enable the facade's `security` feature and install `jwt_auth` so verified claims reach the handler.

### Configuration and beans

Linda deliberately has no runtime classpath scanning. Apply `#[configuration]` to an inherent `impl` and mark its factory methods with `#[bean]`; the macro generates an explicit `register_beans` method:

```rust
use linda::configuration;
use linda::core::{ApplicationContext, ContextError};

struct PetConfiguration;

#[configuration]
impl PetConfiguration {
    // The default bean name is the method name: `pet_label`.
    #[bean]
    fn pet_label(&self) -> String {
        "Milo".to_owned()
    }

    // Factories can resolve earlier registrations and declare graph dependencies.
    #[bean(name = "pet_summary", depends_on = "pet_label")]
    fn pet_summary(context: &ApplicationContext) -> Result<String, ContextError> {
        let label = context.get_named::<String>("pet_label")?;
        Ok(format!("Pet: {}", label.as_str()))
    }
}

let context = ApplicationContext::default();
PetConfiguration
    .register_beans(&context)?;
context.start()?; // validates the declared dependencies and freezes registration
```

Factory methods may be associated functions or take `&self` / `&mut self`; in addition to the receiver, they may accept at most one `&ApplicationContext`. They return either a value or `Result<T, E>` (`E: Error + Send + Sync + 'static`), and may be `async`; if any factory is async, call `register_beans(&context).await`. Factories run in source order, so register dependencies before factories that resolve them. `depends_on` is a comma-separated list of registered bean names used by `ApplicationContext::start` to detect missing dependencies and cycles.

### SQLx transaction boundaries

With any of the facade's `data-sqlx`, `data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, or `data-oracle` features, `#[transactional]` wraps an async inherent method in a database transaction. The method must accept exactly one of the six database references (`&SqliteDatabase`, `&PostgresDatabase`, `&MySqlDatabase`, `&MariaDbDatabase`, `&MssqlDatabase`, or `&OracleDatabase`) and return `Result<T, E>`, where `E: From<sqlx::Error>`; `RepositoryError` converts both raw `sqlx::Error` values and the adapters' `SqlxError` wrapper, so it works out of the box. The generated local is named `transaction` by default; use `#[transactional(transaction = "tx")]` to choose another name. Use transaction-scoped adapter methods in the body—ordinary repository methods still use the pool directly:

```rust
use linda::data::{RepositoryError, SqliteDatabase, SqliteRepository};
use linda::transactional;

impl PetService {
    #[transactional]
    async fn save(
        &self,
        database: &SqliteDatabase,
        pet: Pet,
    ) -> Result<Pet, RepositoryError> {
        self.repository
            .save_in_transaction(&mut transaction, pet)
            .await
    }
}
```

`Ok` commits and `Err` rolls back; begin, commit, and rollback failures are converted into the method's error type, and the generated code only touches `begin`, `commit`, and `rollback` on the annotated parameter, so the same macro covers SQLite, PostgreSQL, and MySQL. Nested transactions and propagation across calls are not supported: open one unit of work per method and use the transaction-scoped adapter methods inside it.

### Data and web

With the `data` feature, `#[derive(linda::Repository)]` implements Linda's `Entity<Id>` contract using a struct's `id` field (or a field marked `#[id]`); tuple structs use their first field by default. Generic identifier types are supported when the selected ID implements `Clone` (the derive adds that bound). Implementations of the async `Repository<T, Id>` contract include a thread-safe in-memory adapter. The `data-sqlx` facade feature adds SQLite pooling, explicit transactions, runtime `.sql` migrations, and two adapters: `SqliteJsonRepository<T, Id>` stores serialized documents, while `SqliteRepository<T, Id>` maps an entity to columns in an existing relational table. The `data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, and `data-oracle` facade features add pools, ping, explicit transactions, direct SQL, runtime migrations, and each engine's JSON document adapter (`PostgresJsonRepository<T, Id>`, `MySqlJsonRepository<T, Id>`, `MariaDbJsonRepository<T, Id>`, `MssqlJsonRepository<T, Id>`, `OracleJsonRepository<T, Id>`). Those adapters create a simple key/payload table; use `linda::data::sqlx` and application-owned migrations for relational schemas. `RepositoryHandle<T, Id>` type-erases any repository behind one stable, cloneable bean type, allowing services to switch adapters or receive a test double without changing their injected type. The SQLite relational adapter leaves schema ownership to application migrations and requires an explicit row/value mapping:

`Repository::exists_by_id` checks for a primary key without returning an entity; SQLx adapters use key-only queries, while the in-memory adapter checks its map directly. `Repository::find_all_by_id` preserves requested order and repeats while omitting missing IDs; SQLite and PostgreSQL/MySQL JSON adapters use bounded batch queries; the generic default performs one lookup per ID. `exists_all_by_id` preserves the requested order and returns `false` for missing IDs; SQLite and PostgreSQL/MySQL JSON adapters use bounded key-only queries, while the generic default checks IDs individually. `exists_any_by_id` returns `true` if any requested ID exists; SQLx adapters query bounded chunks and stop at the first matching chunk, while the default checks IDs sequentially. `count` and `find_page` use SQL queries in all SQLx repositories (the in-memory adapter pages its collection); `find_page` orders by key and applies `LIMIT` / `OFFSET` in the database. `save_all` is atomic for SQLite and the PostgreSQL/MySQL JSON adapters, which issue bounded multi-row upserts (the PostgreSQL/MySQL adapters also collapse repeated IDs per batch); the default implementation saves sequentially. `delete_all` uses one statement in the SQLx adapters, while the default deletes each entity; `delete_all_by_id` is transactional for SQLx adapters, issues bounded multi-key statements in the SQLite and PostgreSQL/MySQL JSON adapters, and repeated or missing IDs do not inflate its count. Every SQLx adapter (`SqliteJsonRepository`, `SqliteRepository`, `PostgresJsonRepository`, `MySqlJsonRepository`) also provides caller-owned transaction variants for its repository operations, including batch reads and deletes. `RepositoryHandle` forwards batch, existence, count, save, delete, and pagination methods to the wrapped adapter so its optimized behavior remains effective.

```rust
use linda::data::{
    Entity, SqliteRecord, SqliteRow, SqliteRowExt, SqliteValue, SqlxError,
};

struct Pet {
    id: i64,
    name: String,
}

impl Entity<i64> for Pet {
    fn id(&self) -> i64 { self.id }
}

impl SqliteRecord<i64> for Pet {
    const TABLE_NAME: &'static str = "pets";
    const COLUMNS: &'static [&'static str] = &["name"];

    fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
        Ok(Self { id: row.try_get("id")?, name: row.try_get("name")? })
    }

    fn sqlite_values(&self) -> Vec<SqliteValue> {
        vec![self.name.clone().into()]
    }
}
```

`COLUMNS` and `sqlite_values` must have matching order and length. The CLI's `data-sqlx` starter includes a sample migration and initializes this relational adapter; `SqliteJsonRepository` remains available for document-like data. `cargo linda migrate add <name>` creates migration files compatible with this API. `cargo linda migrate run` delegates to SQLx CLI; install it with `cargo install sqlx-cli --no-default-features --features sqlite,postgres,mysql` and set `DATABASE_URL` first.

`WebApplication` wraps an Axum router and offers typed `.get`, `.post`, `.put`, `.patch`, and `.delete` builder methods with route metadata. Axum extractors and response types are re-exported. Calling `.with_openapi()` installs an OpenAPI 3.0 document at `/openapi.json`; routes generated from controller impls can be included with `.with_route_descriptions(Controller::linda_route_descriptions())`. Add `OpenApiOperation` metadata before `.with_openapi()` to document summaries, descriptions, tags, JSON request schemas, explicit response codes/schemas, and per-operation JWT bearer requirements with `.bearer_auth()`. If response metadata is provided, it replaces the generic `200` response. Handler request and response types are not inferred automatically; path parameters default to required strings, and JSON schemas are supplied explicitly. `map_router` applies Axum middleware/layers without losing route metadata. `serve` gracefully drains active requests on Ctrl-C or Unix SIGTERM; use `serve_with_shutdown` to connect application-specific shutdown signals. For stateful applications, build an Axum router directly and pass it to `WebApplication::from_router`. See the [Angular integration guide](docs/angular-integration.md) for development proxy, CORS, JWT, OpenAPI, and deployment guidance.

### Security

The security starter provides JWT bearer middleware, combined JWT-plus-RBAC middleware, Argon2 password hashing, explicit any-role authorization policies, and allow-list CORS with exact HTTP(S) origins (wildcards are rejected). Its default method allow-list includes `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, and `OPTIONS`. `TokenService` uses HS256 with a secret of at least 32 bytes and strict expiry validation by default; use `TokenService::new_with_leeway` to allow explicit clock skew. Issued token lifetimes must be at least one whole second. Use `JwtRbacPolicy` with `jwt_rbac_auth` to enforce roles after token verification; an empty RBAC policy denies access. Its OAuth2 helper creates Authorization Code + PKCE S256 requests and exchanges codes asynchronously, with a configurable ten-second default timeout via `.with_token_exchange_timeout(...)`. OAuth provider and redirect URLs must use HTTPS, except for loopback HTTP during local development. Store the returned state and verifier together in the current user's server-side session. Pass the stored state and verifier back on the callback; `exchange_code` compares the callback state in constant time and rejects a mismatch before making a token request. Discard the session values after use:

```rust
let flow = linda::security::OAuth2Flow::new(
    client_id,
    client_secret,
    authorization_endpoint,
    token_endpoint,
    redirect_uri,
)?;
let pending = flow.begin(["profile", "email"]);
// Redirect to pending.authorization_url and persist its state and verifier
// together in the current user's server-side session.

// On callback, load these values from that same session:
let tokens = flow
    .exchange_code(
        &stored_state,
        callback_state,
        authorization_code,
        stored_code_verifier,
    )
    .await?;
```

### Testing

Enable the facade's `test` feature (which includes `web` and `data`) for `TestContext` slice support, the in-process `TestClient` for HTTP integration tests, and async test attributes. Selecting the CLI's `test` starter also creates `tests/generated_app.rs`, a runnable in-process test for a sample route. Use `TestContext::with_environment` to give each slice test explicit profiles and properties without reading application files. `TestClient::request_json(Method, uri, value)` sends JSON through any HTTP verb; `post_json` is a convenience wrapper. `linda::test::MockRepository<T, Id>` implements the data `Repository` contract; seed records, queue one-shot operation failures, and inspect call counts without a database. Wrap it with `RepositoryHandle<T, Id>` to inject the mock into a component using the same bean type as a production adapter. It is a repository mock, not a general-purpose mock-generation system; use explicit fakes for other traits.

### Auto-configuration

Runtime conditions are deterministic and work with `Environment` and `ApplicationContext`: `PropertyCondition` (`equals`, `present`, `match_if_missing`), `ProfileCondition` (`any`, `all`, `not`), and `MissingComponentCondition<T>`. Each one reports its requirement (`description`) and the observed state (`observation`), which is what feeds the condition report.

```rust
use linda::autoconfigure::{apply, AutoConfiguration, DescribedCondition, PropertyCondition};

struct Cache;

impl AutoConfiguration for Cache {
    fn name(&self) -> &'static str {
        "linda.cache"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(PropertyCondition::equals("cache.enabled", "true"))]
    }

    fn configure(&self, context: &linda::core::ApplicationContext) -> Result<(), linda::core::ContextError> {
        context.register(String::from("cache"))?;
        Ok(())
    }
}

let applied = apply(&Cache, &context)?; // every condition must hold
```

`configure_if` / `configure_if_named` evaluate a single condition and record it, and `apply` runs an `AutoConfiguration` whose conditions all matched. Profile-gated beans report the same way: `register_if_profile`, `register_named_if_profile`, and `register_named_arc_if_profile` record each attempt — including the skipped ones. Every evaluation lands on `ApplicationContext::conditions()` as a `ConditionEntry { name, condition, matched, message }`, and `/actuator/conditions` exposes them grouped as `positiveMatches` / `negativeMatches` in Spring Boot's shape. See [Auto-configuration](docs/autoconfiguracion.md).

### Typed configuration binding

`#[configuration_properties(prefix = "clinic")]` implements `linda::core::ConfigurationProperties` and adds `from_environment`, so flattened properties become typed fields: `clinic.name` binds to `name`, nested structs consume `clinic.contact.email`, `Vec<T>` reads comma-separated values, `Option<T>` is optional, and `#[property(name = "...")]` / `#[property(default = "...")]` rename a segment or supply a literal default. `bool` fields accept `true/1/yes/on` and `false/0/no/off`. Binding reports `MissingProperty`, `InvalidValue`, or `ExpectedObject` with the fully qualified key, and `ApplicationContext::register_configuration_properties::<T>()` binds against the context environment and registers the value as a bean:

```rust
#[configuration_properties(prefix = "pet")]
struct PetProperties {
    name: String,
    #[property(default = "10")]
    capacity: u32,
    tags: Vec<String>,
}
```

```rust
let properties = context.register_configuration_properties::<PetProperties>()?;
```

The Petclinic example binds `cors.origins` this way. See [configuration](docs/configuracion.md) for the full type and option rules.

`#[conditional_on_property(name = "LINDA_CACHE_ENABLED", having_value = "true")]` and `#[conditional_on_missing_component(name = "CACHE")]` are compile-time gates. They consult build-process environment variables; they do not parse application TOML. The macros reject duplicate or unknown options and invalid literal types at compile time. `having_value` defaults to `"true"`, and `match_if_missing` defaults to `false`. Use runtime conditions for application-profile configuration.

### Application events

`ApplicationContext` shares a cloneable `EventBus`: `context.on_event::<PetSaved>(|event| ...)` subscribes by exact event type and returns an `EventSubscription` that unsubscribes on drop, while `context.publish_event(PetSaved { .. })` invokes handlers in subscription order and returns how many ran. Any `'static` value is an event; handlers are infallible so a publish cannot fail halfway, and the bus is independent from the registry lock, so listeners may subscribe, publish, or resolve beans while running.

`start()` publishes `ApplicationStarted` (active profiles and instant) and `close()` publishes `ApplicationClosed` once, then clears the handlers while keeping the per-type counters that `/actuator/events` reports. The `#[event_listener]` attribute turns a free function into a listener and generates its `register_<name>` companion:

```rust
use linda::event_listener;

#[event_listener]
fn log_pet_saved(event: &PetSaved) {
    println!("pet saved: {}", event.name);
}

let _listeners = [register_log_pet_saved(&context)];
```

See [Application events](docs/eventos.md) for delivery semantics, lifecycle events, and current limits.

### Logging

`linda_core::LogRegistry` holds a default level plus per-target levels resolved hierarchically — names split on `.`, `:`, and `::`, the most specific configured ancestor wins, and `ROOT` is the default. Levels run from `TRACE` to `OFF`, and a record is accepted when it is at least as severe as the configured level.

The `log_trace!`, `log_debug!`, `log_info!`, `log_warn!`, and `log_error!` macros check the level before formatting and write to the global registry, whose sink is stdout unless you install another with `LogRegistry::install_global` or `with_sink`. `apply_environment` maps `logging.level.root` / `logging.level.<target>` properties (and the short `logging.level`) onto the registry, failing the startup on an unknown level instead of ignoring it. `/actuator/loggers` lists them with `configuredLevel` and `effectiveLevel`, and `POST /actuator/loggers/{name}` changes a level at runtime — a `configuredLevel` body sets it and `null` clears it. See [Logging](docs/logging.md).

### Profile-conditional beans

`Environment::has_profile` accepts `"dev"`, `"!dev"`, and `"default"` (no profile active), with `matches_any_profile` (OR, like Spring's `@Profile`) and `matches_all_profiles` (AND) on top. `#[profile("dev", "!prod")]` keeps the item and appends `PROFILES`, the snake-cased `BEAN_NAME`, and `matches_active_profile(&Environment)`, so it composes with `#[component]`.

Registration is explicit and profile-aware: `context.register_if_profile`, `register_named_if_profile`, and `register_named_arc_if_profile` return `Result<Option<Arc<T>>, ContextError>`, where `None` means the profiles did not match. The check runs before the context-phase check, so a skipped bean is never an error, even on a running context. `linda_autoconfigure::ProfileCondition` (`any`, `all`, `not`) plugs the same rules into `configure_if`.

### Scheduled jobs

`#[scheduled(fixed_rate = "1m", initial_delay = "10s", name = "heartbeat")]` turns an async free function into a background job and generates its `register_<name>` companion; `fixed_delay` waits after each run instead of measuring from its start, and `cron = "0 30 8 * * MON-FRI"` names calendar instants instead of a period. Duration literals (`"250ms"`, `"30s"`, `"2m"`, `"1h"`, `"1d"`, or bare seconds) are validated while the macro expands, so a typo fails the build, and the same is true of a cron literal: the macro validates it with the parser the runtime uses. Cron accepts five or six fields (`second minute hour day-of-month month day-of-week`), `L` for the last day of the month, `?` for "no specific value", ranges, steps, lists, and `JAN`–`DEC`/`SUN`–`SAT` names; both day fields restricted means either one matches, evaluation is UTC unless `zone = "+02:00"` names a fixed offset (a named zone such as `Europe/Madrid` is rejected with that reason, because the framework carries no time zone database), and `next_after` returns the first strictly later occurrence or `None` when the expression can never fire. A job may also retry a failing run: `retry = 3, backoff = "10s", backoff_multiplier = 2` attempts it up to three times, waiting longer before each further attempt, and every attempt counts as a run in `/actuator/jobs`; the same policy is configurable with `scheduling.jobs.<name>.max-attempts`, `.backoff`, and `.backoff-multiplier`. A cap on each attempt is written with `timeout = "30s"` (or `scheduling.jobs.<name>.timeout`): an attempt that outstays it is cut, counted as a failure with a `timed out after` error, and handed to the retry policy like any other failure. A calendar job waits for its first occurrence instead of running at boot, and an expression that can never fire again stops its job with a warning. Jobs are async, take no arguments, and return `()` or `Result<(), E: Display>`; register a closure with `JobScheduler::schedule`, or a cron one with `JobScheduler::schedule_cron`, when a job needs captured dependencies.

`ApplicationContext::start` spawns the registered jobs on the current Tokio runtime before flipping to `Running` — without a runtime it returns `ContextError::Scheduling` and stays configurable — and `close()` aborts them. `scheduling.enabled = false` keeps jobs registered but stopped, while `scheduling.drain-timeout = "2s"` gives a graceful shutdown room to finish; `[scheduling.jobs.<name>]` reprograms a registered job from configuration —`fixed-rate`, `fixed-delay`, `cron`, `zone`, `initial-delay`, `timeout`, `max-attempts`, `backoff`, `backoff-multiplier`, or `enabled = false` to cancel it— field by field, and `context.apply_schedules()` applies it again after a reload, so a deployment moves a cadence without a recompilation: `context.shutdown().await` stops rescheduling, lets the in-flight run complete, aborts only what outlives the deadline, and reports drained versus aborted runs, the same way the web layer already drains HTTP requests on Ctrl-C. Every job counts executions, failures, the last duration, and the last error (cleared by the next success), keeps a bounded ring of its most recent runs (`JobScheduler::RUNS_KEPT`, `JobRun`), and reports whether one of its attempts is in flight. `JobScheduler::pause`, `resume`, and `run_now` control a running scheduler from code; the state a pause leaves is a `paused` job that keeps its counters and its place until it is resumed, and a job can be registered already parked (`JobSettings::with_paused(true)`, `paused = true` on the attribute, or `scheduling.jobs.<name>.paused`). See [Scheduled tasks](docs/tareas-programadas.md).

### Caching

`CacheManager` keeps one typed `Cache<V>` per name: `get` never hands back an expired entry, a full cache evicts the entry used least recently, and `get_or_insert_with` fills a miss without holding a per-key lock, so a computation may run twice and has to stay idempotent. `CacheOptions` bounds a cache with a TTL, a capacity, or both, and `statistics()` counts hits, misses, puts, evictions, expirations, removals, and clears, which is what `/actuator/caches` reports together with `hitRatio`; `DELETE /actuator/caches/{name}` empties one cache and counts the call in `linda_cache_clears_total`.

`CacheProperties` reads the `[cache]` table — `enabled`, `default-ttl`, `max-entries`, `sweep-interval` — and a `[cache.names.<name>]` table overrides `ttl` and `max-entries` for one cache while inheriting the rest. `enabled = false` builds caches that store nothing while still listing their name and type, which turns caching off without touching call sites, and it wins over a per-name capacity. Registering the struct puts the prefix in `/actuator/configprops` and re-binds it on refresh.

`Cache::get_or_insert_with_async` (and `get_or_try_insert_with_async`, which caches only successes) is the same shape for a computation that is a future, which is what a handler has: it holds no lock across the await, a cancelled future frees the key, and an error is never cached. `sync = true` — globally or per name — makes concurrent misses of one key compute once: the first caller computes, the others wait for that same key, and then count a hit instead of repeating a cold query. Keys do not block each other, and a key's gate disappears as soon as nobody waits on it.

`linda_autoconfigure::CacheAutoConfiguration` does the wiring in one line: it applies only when no `CacheManager` is in the context, binds the table, registers the manager, and — when `sweep-interval` is set — schedules `linda.cache-sweep`, a job that calls `purge_expired` so keys nobody looks up stop holding memory. A manager or a job the application registered itself keeps its own place. `LoggingAutoConfiguration` does the same for logging: it applies `logging.level.*` to the global registry and registers it as a bean, unless the application installed one. `standard()` collects both and `apply_all` applies them, explaining each decision in `/actuator/conditions`. See [Caching](docs/cache.md) and [Autoconfiguration](docs/autoconfiguracion.md).

## Verification

The intended local quality gate is:

```sh
cargo fmt --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Verify the Angular application separately from its project directory:

```sh
cd examples/petclinic-angular
npm ci
npm run format:check
npm test -- --watch=false
npm run build
```

The workspace MSRV is Rust 1.88, matching the minimum required by the current dependency set. On Windows, Rust links with MSVC (`link.exe` and its libraries come from the Visual Studio C++ build tools, not from the Windows SDK alone). [`docs/windows.md`](docs/windows.md) lists exactly what to install, where and how (Build Tools for Visual Studio 2022, Rust, Git, Node.js), and [`tools/check-windows-toolchain.ps1`](tools/check-windows-toolchain.ps1), which `install.ps1` runs first from any PowerShell, reproduces the toolchain selection `rustc` makes and prints the command that installs what is missing, instead of a build that dies on `LNK1104: cannot open file 'msvcrt.lib'`. CI checks MSRV compatibility on Rust 1.88 and runs workspace and SQLx tests on Linux, macOS, and Windows; a separate Node job checks Petclinic Angular formatting, tests, and production build. `cargo expand` can be installed with `cargo install cargo-expand`; inspect the component and controller-route expansions with `cargo expand --manifest-path examples/petclinic-rust/Cargo.toml --bin petclinic-rust`. The installer runs formatting, checking, tests and clippy before installing `cargo-linda`, then builds the demo. If a Rust toolchain is unavailable, install Rust via <https://rustup.rs> first.

## Interactive Web Testing Suites

Two standalone web testing suites exercise the entire enterprise framework end-to-end without requiring external registries:

- **Linda Security & Scalability Torture Lab** (`tools/security-scale-portal/`, listening on `0.0.0.0:8088`): a multi-threaded native Rust HTTP server (`16` OS worker threads, zero-dependency socket pool, `EnterpriseEdgeWafHttpGuard` RFC 9112 smuggling/fuzzing firewall, `TenantQuotaManager` noisy-neighbor isolation, `14`-vector OWASP Red-Team suite, `ChaCha20-Poly1305` KMS + Shamir `GF(256)` + `57` Windows 10 kernel/IPC hardening plans, `6`-dialect SQL injection parameterization matrix, and `MultiCoreScalabilityStressEngine` across `S3-FIFO`, `W-TinyLFU`, `Masstree`, `Maglev`, `Disruptor`, `AdaptiveConcurrencyController`, and `DDSketch` `p50/p95/p99/p99.9` tail latency):
  ```sh
  python3 tools/security-scale-portal/run_portal.py --host 0.0.0.0 --port 8088
  python3 tools/security-scale-portal/test_security_and_scalability_e2e.py
  ```
- **Linda Deep Workbench v25.0** (`tools/workbench/`, listening on `0.0.0.0:4321`): interactive `31`-tab enterprise playground covering `63` `enterprise()` auto-configurations, `61` `cargo linda generate` Clean Architecture generators & `6`-dialect SQL catalogs, `60` polyglot OpenAPI 3.1 SDK targets (including bounded model checking `cbmc`), `130` JSON-RPC 2.0 MCP tools, `18` Spring Boot Actuator endpoints, and a `33/33` automated smoke suite:
  ```sh
  python3 tools/workbench/server.py --host 0.0.0.0 --port 4321
  python3 tools/workbench/test_workbench_e2e.py
  ```

