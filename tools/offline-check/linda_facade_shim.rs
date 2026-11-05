//! The `linda` facade as the offline harness can build it: the real
//! `linda-core`, `linda-autoconfigure`, `linda-starter-data` and the real
//! macro crates, with the registry crates each of them names replaced by the
//! harness stand-ins (`tokio` here is the inert double, so `tokio::main` is
//! the type-check double from `shim_tokio_macros.rs`).
//!
//! It exists so the expansions the macros generate — which always speak in
//! `::linda::…` paths — resolve against the same surface the real facade
//! re-exports, letting `macro_contract_tests.rs` compile the generated
//! mains' macro usage the way `cargo linda new` writes it.
//!
//! What this stand-in deliberately lacks, because the registry supplies it in
//! the workspace build: the `web` and actuator starters (Axum), the SQLx
//! database adapters, and serde.

pub use linda_autoconfigure as autoconfigure;
pub use linda_autoconfigure_macros::{conditional_on_missing_component, conditional_on_property};
pub use linda_core as core;
pub use linda_core::*;
pub use linda_core::{log_debug, log_error, log_info, log_trace, log_warn};
pub use linda_macros::{
    configuration_properties, linda_application, profile, scheduled, transactional, Repository,
};
pub use linda_starter_data as data;
pub use linda_starter_data::{Entity, InMemoryRepository, Repository, RepositoryError};

/// The facade's Tokio re-export, doubled: everything the `tokio` stand-in
/// carries, plus the `main` attribute `#[linda_application]` injects.
pub mod tokio {
    pub use ::tokio::*;
    pub use ::tokio_macros::main;
}
