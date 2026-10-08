//! Runs the real configuration modules of `linda-core` without cargo.
//!
//! `property_sources.rs`, `configuration.rs`, `dotenv.rs` and `environment.rs`
//! are compiled as they are; the crate root only re-exports the few names they
//! expect from it (`crate::parse_boolean`, `crate::PropertySources`, and the
//! property-source constants). That is what makes this binary different from the
//! other harnesses: nothing about configuration is re-implemented here, so its
//! tests fail when the real modules fail.
//!
//! The only stand-ins are the crates those modules link: `thiserror` (the
//! hand-written derive in `shim_thiserror.rs`) and `tempfile`.

#[path = "../../crates/linda-core/src/configuration.rs"]
mod configuration;
#[path = "../../crates/linda-core/src/dotenv.rs"]
mod dotenv;
#[path = "../../crates/linda-core/src/environment.rs"]
mod environment;
#[path = "../../crates/linda-core/src/property_sources.rs"]
mod property_sources;

pub use configuration::parse_boolean;
pub use dotenv::DotEnvError;
pub use environment::{Environment, EnvironmentBuilder, EnvironmentError};
pub use property_sources::*;

#[cfg(test)]
mod harness {
    use super::*;

    #[test]
    fn the_real_modules_carry_their_own_tests() {
        // Every module above was compiled from `crates/linda-core/src`, so the
        // tests that ran next to this one are the crate's own.
        assert_eq!(property_sources::ENVIRONMENT_SOURCE, "linda.environment");
        assert_eq!(property_sources::DOTENV_SOURCE, ".env");
        assert!(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/linda-core/src/environment.rs"
        ))
        .is_file());
    }
}
