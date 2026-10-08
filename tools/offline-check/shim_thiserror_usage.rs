//! Exercises the `thiserror` stand-in with every shape the workspace derives.
//!
//! The shim is a proc-macro, so a mistake in it would show up as a confusing
//! error inside `environment.rs` instead of here. This file derives one error of
//! each supported shape and checks the rendered message, the `source` chain and
//! the generated `From` implementation.

use thiserror::Error;

#[derive(Debug, Error)]
enum Sample {
    /// A unit variant with a message that interpolates nothing.
    #[error("the context has stopped")]
    Stopped,
    /// Named fields, one of them rendered with `{value:?}`.
    #[error("property `{key}` must be `{expected}` but was `{value}`")]
    Invalid {
        key: String,
        value: String,
        expected: &'static str,
    },
    /// Positional field rendered as `{0}`.
    #[error("a job named `{0}` is already registered")]
    Duplicate(String),
    /// Positional field rendered with a debug spec.
    #[error("circular bean dependency detected: {0:?}")]
    Cycle(Vec<String>),
    /// A source field that is not a `#[from]`.
    #[error("failed to read `{path:?}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// A transparent wrapper with a generated `From`.
    #[error(transparent)]
    Other(#[from] std::io::Error),
}

#[test]
fn renders_every_message_shape() {
    assert_eq!(Sample::Stopped.to_string(), "the context has stopped");
    assert_eq!(
        Sample::Invalid {
            key: "server.port".to_owned(),
            value: "eighty".to_owned(),
            expected: "u16",
        }
        .to_string(),
        "property `server.port` must be `u16` but was `eighty`"
    );
    assert_eq!(
        Sample::Duplicate("nightly-sweep".to_owned()).to_string(),
        "a job named `nightly-sweep` is already registered"
    );
    assert_eq!(
        Sample::Cycle(vec!["service".to_owned(), "repository".to_owned()]).to_string(),
        "circular bean dependency detected: [\"service\", \"repository\"]"
    );
}

#[test]
fn reports_the_source_of_the_field_that_has_one() {
    use std::error::Error as _;

    let error = Sample::Io {
        path: "application.toml".to_owned(),
        source: std::io::Error::other("no such file"),
    };
    let source = error.source().expect("the source is reported");
    assert_eq!(source.to_string(), "no such file");
    // The message carries the file and the source, like the real derive.
    assert_eq!(
        error.to_string(),
        "failed to read `\"application.toml\"`: no such file"
    );
    assert!(Sample::Stopped.source().is_none());
}

#[test]
fn a_transparent_variant_delegates_and_converts() {
    use std::error::Error as _;

    let error = Sample::from(std::io::Error::other("boom"));
    assert!(
        matches!(error, Sample::Other(_)),
        "the From lands in the wrapper"
    );
    assert_eq!(error.to_string(), "boom");
    // A transparent wrapper is not part of the chain: the inner error has no
    // source of its own, so neither does the wrapper.
    assert!(error.source().is_none());
}
