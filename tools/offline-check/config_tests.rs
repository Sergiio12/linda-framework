//! Runs the real `config` module of `linda-cli` against the stand-in core in
//! `linda_core_shim.rs`, so its tests can run where crates.io is unreachable.
//!
//! `run.sh` builds this file with `--test`.

#[path = "../../crates/linda-cli/src/error.rs"]
mod error;

#[path = "../../crates/linda-cli/src/config.rs"]
mod config;
