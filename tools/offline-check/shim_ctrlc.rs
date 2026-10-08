//! A `ctrlc` stand-in: a handler slot with no signal wiring behind it.
//!
//! The CLI installs a handler so the dev watcher stops restarting on Ctrl-C, and
//! its tests never send a real signal — they exercise the argument parsing, the
//! signature scan, and the process-group helpers directly. So the shim records the
//! handler and reports success, which is the honest surface for an offline run:
//! nothing here pretends a signal was delivered. Installing twice fails, like the
//! real crate, because the CLI relies on that error path's shape.

use std::fmt;
use std::sync::OnceLock;

/// What went wrong while installing a handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error;

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a Ctrl-C handler is already installed")
    }
}

impl std::error::Error for Error {}

static HANDLER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Records `handler` as the one to run on Ctrl-C.
///
/// Returns [`Error`] when a handler was already installed, which is what the real
/// crate does when the signal slot is taken.
pub fn set_handler<F>(handler: F) -> Result<(), Error>
where
    F: Fn() + Send + Sync + 'static,
{
    HANDLER.set(Box::new(handler)).map_err(|_| Error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_handler_installs_once_and_only_once() {
        // The handler is not invoked here: no signal is ever delivered, and the
        // closure is only checked to have been accepted.
        static CALLED: AtomicBool = AtomicBool::new(false);
        set_handler(|| {
            CALLED.store(true, Ordering::SeqCst);
        })
        .expect("first handler installs");
        assert!(!CALLED.load(Ordering::SeqCst));
        assert_eq!(set_handler(|| {}), Err(Error));
    }
}
