//! Runs the real `cache` module of `linda-core` against the shims in
//! `cache_shims.rs`, so its tests can run where crates.io is unreachable.
//!
//! The module is a crate of its own here: `crate::Environment`,
//! `crate::parse_duration` and the rest resolve to the re-exports below, which
//! is exactly the shape the real crate root gives them.

#[path = "cache_shims.rs"]
mod shims;

pub use shims::{
    parse_boolean, parse_duration, ConfigurationProperties, ConfigurationPropertiesError,
    Environment, EnvironmentBuilder,
};

#[path = "../../crates/linda-core/src/cache.rs"]
pub mod cache;
