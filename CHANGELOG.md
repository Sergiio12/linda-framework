# Changelog

All notable changes to the Linda framework are documented here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the versioning
follows the workspace manifest, and every release tag is `v<version>`.

## [Unreleased]

### Added

- The offline check harness compiles the **real** `linda-macros` and
  `linda-autoconfigure-macros` and typechecks their expansions the way the
  generated projects use them: `macro_contract_tests` (7 tests) drives
  `#[derive(Repository)]`, `#[transactional]`, `#[profile]`, `#[scheduled]`
  and `#[configuration_properties]` against the real core, autoconfigure and
  data rlibs through a facade stand-in, and `macro_application_runner`
  executes the `#[linda_application]` path on an async `main`. The five
  proc-macro toolchain crates those macros need (`unicode-ident`,
  `proc-macro2`, `quote`, `syn`, `async-trait`) are vendored under
  `tools/offline-check/vendor/` with their licences, so a template drifting
  from the macros' output no longer waits for CI to surface. The SQLx
  databases, serde derives and the web/actuator surface stay covered by the
  workspace build.
- The offline harness also compiles the **real** facade crate
  (`--no-default-features --features data`) against its real rlib chain, and
  `facade_surface_tests` exercises it the way consuming code does: the 292
  top-level data re-exports, `linda::core::*`, the auto-configuration module
  and the macros, with the repository roundtrip and **both branches** of the
  `#[transactional]` wrapper (commit and rollback) actually executed through
  a single poll. The harness totals move to 21 binaries and 1877 tests.
- A **real generated main** now runs in the offline harness.
  `render_generated_mains.py` rebuilds the `worker` variant from the same
  `project.rs` template literals `cargo linda new` writes — together with the
  `application.toml` pair the command drops next to it — and
  `generated_main_tests` `include!`s that exact text, compiles it against the
  real facade and executes it: the poll-once `tokio::main` double (now
  re-exported by the `tokio` stand-in the way the real crate re-exports
  tokio-macros) runs the whole boot — profiles, logging, the generated
  `from_environment` binding, the context start — inside the generated
  directory, and a worker with no scheduled jobs needs no runtime, so the
  main ends in the same `Ok(())` a real runtime produces. The variants that
  need registry crates (`web`, `sqlx`, `actuator`) stay covered by the
  workspace build. The harness totals move to 22 binaries and 1879 tests.

### Changed

- The starter and feature lists that summarize the generator — the README, the
  install guide, `docs/cli.md`, `docs/funcionalidades.md`,
  `docs/configuracion.md` and `docs/macros.md` — name all six database
  engines (`data-mariadb`, `data-mssql`, `data-oracle` and their `actuator-*`
  variants included). The CLI, the facade features and `#[transactional]`
  already accepted them and the per-engine reference tables already
  documented them; only the summary lists lagged behind, and the
  `#[transactional]` doc comment in `linda-macros` said "three engines".
- CI and release workflows pin `ubuntu-24.04` instead of the floating
  `ubuntu-latest` label. GitHub repoints that label to Ubuntu 26.04 over
  2026-10-19 → 2026-11-19 (actions/runner-images#14748), and during the
  window reruns land on different images; the pinned one is the image the
  last green runs were validated on. Moving to Ubuntu 26.04 will be a
  deliberate, tested change once the runner image is exercised on purpose.
- `tools/offline-check/bootstrap-rust.sh` now assembles Clippy 1.88
  (`clippy-driver`/`cargo-clippy`) into the offline sysroot too, and
  completes sysroots that predate the change; the offline-check README
  documents the registry-free Clippy pass (`RUSTC=clippy-driver run.sh`),
  which compiles, lints and runs the whole harness in one sweep.

## [0.1.0] — 2026-11-05

First public release: twelve crates, a project generator and a fullstack
reference example, with the CI pipeline that gates them (Linux, macOS and
Windows builds, MSRV 1.88, starter-project generation and compilation, live
PostgreSQL/MySQL integration tests, Clippy with warnings denied and macro
expansion inspection).

### Added — framework

- `linda-core`: `ApplicationContext` with explicit singleton registration and
  dependency-graph validation, profiles, TOML/`.env`/environment property
  sources, typed `#[configuration_properties]` binding, hierarchical runtime
  logging with file rotation, a named in-memory cache with TTL/LRU/single-flight
  and typed statistics, a tagged metrics registry, a typed application-event
  bus, and a background scheduler — fixed-rate, fixed-delay and five/six-field
  cron expressions (`L`, `?`, ranges, steps, lists, names) in UTC or a fixed
  zone, calendar-aligned first runs, per-attempt timeouts, retries with growing
  backoff, hot `pause`/`resume`/`run_now` over HTTP or code, per-job
  environment overrides (`scheduling.jobs.<name>.*`), graceful draining and an
  eight-run history per job.
- `linda-macros`: `#[application]`, `#[component]` (required, optional and
  collection `Arc<T>` fields via `#[inject]`), `#[configuration]`,
  `#[configuration_properties]`, `#[controller]` with route attributes,
  `#[scheduled]`, `#[event_listener]`, `#[transactional]`, `#[repository]`,
  validation derives and test scaffolding.
- `linda-autoconfigure` + `linda-autoconfigure-macros`: runtime property and
  missing-bean conditions with a condition report, compile-time gates, and the
  shipped `Cache`, `Logging` and `Metrics` auto-configurations.
- `linda-starter-web`: Axum application builder, typed controllers, route
  metadata and an OpenAPI document endpoint.
- `linda-starter-data`: the `Repository<T, Id>` contract with an in-memory
  implementation; SQLx pools, migrations, `#[transactional]` and JSON
  repositories for SQLite, PostgreSQL and MySQL; relational mapping for SQLite;
  dialect-aware query building across six engines (SQLite, PostgreSQL, MySQL,
  MariaDB, SQL Server, Oracle); and a SQL catalog of 2PC/XA coordination
  (`PREPARE TRANSACTION`/`COMMIT PREPARED`/`ROLLBACK PREPARED` on PostgreSQL,
  `XA` on MySQL, savepoints elsewhere) with a durable coordinator log and an
  indoubt-transaction recovery scan — driven end to end by tests against a real
  PostgreSQL.
- `linda-starter-security`: HS256 JWT bearer authentication, RBAC role checks,
  Argon2 password hashing, OAuth2 Authorization Code with PKCE, and a CORS
  allow-list.
- `linda-starter-actuator`: health and configurable health groups
  (liveness/readiness), `/actuator/info`, beans, configprops, env, events, jobs,
  loggers, caches, a bounded HTTP-exchange record, a route map, a startup
  timeline, tagged metrics with `?tag=` filters, a Prometheus endpoint, and
  selective endpoint exposure (`management.endpoints.web.*`); optional SQLx
  health checks for the three engines.
- `linda-starter-validation`: payload validation with RFC 9457 Problem Details
  responses.
- `linda-starter-test`: in-process web client and test context.
- `linda`: the feature-gated facade crate.
- `cargo-linda`: project generator (`web`, `data`, `data-sqlx`,
  `data-postgres`, `data-mysql`, `security`, `actuator`, `actuator-sqlx`,
  `actuator-postgres`, `actuator-mysql`, `validation`, `test`, Clean
  Architecture layouts, DBeaver workspaces, `.agents` knowledge graphs),
  restart-on-change development runner with QR codes for the announced address,
  effective-configuration inspection (`config show/get/export`), slice codegen
  and migration helpers.

### Added — quality guarantees

- Deterministic fuzz corpora for the configuration surface (cron, durations,
  booleans, base paths, `.env`, header masking, QR) and for thirty network wire
  codecs (SOME/IP, RESP, WebSocket, QUIC, RTPS, HSMS, ST 2110, SCTE-35, DICOM,
  JUMBF, Arrow IPC, WKB, ITCH, WAL, IPFIX, DNS, STUN, HL7, WebAuthn and more):
  every decoder must answer `Ok` or `Err` on arbitrary bytes and single-bit
  mutations of valid frames, and ten encoders must round-trip their own output.
- Two-phase commit, transactional rollback and multi-engine connectivity
  verified against live PostgreSQL and MySQL services in CI, not only rendered
  SQL.
- A dependency-free offline test harness (eighteen binaries, 1863 tests) that
  compiles the real sources with bare `rustc` where no cargo registry is
  reachable.
- Installers for Unix and Windows that verify the published SHA-256 before
  putting anything on `PATH`, plus a Windows 10 toolchain doctor that prints
  the exact install command for what is missing.

### Notes

- The MSRV is Rust 1.88. On Windows the toolchain links with MSVC; the
  repository documents the exact Visual Studio Build Tools components.
- Linda is an early-stage framework, not a drop-in Spring replacement: Rust has
  no general runtime field injection or compile-time type discovery, so
  registration stays explicit and conditional assembly is split between
  build-time gates and runtime conditions.

[0.1.0]: https://github.com/Sergiio12/linda-framework/releases/tag/v0.1.0
