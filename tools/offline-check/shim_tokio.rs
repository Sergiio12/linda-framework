//! A stand-in for the parts of `tokio` that `linda-core/src/schedule.rs` uses.
//!
//! This is deliberately the smallest shim in the harness, and the one that
//! promises the least: **nothing here ever runs a task**. `Handle::try_current`
//! always answers "no runtime", so `JobScheduler::start` takes its documented
//! `NoRuntime` path, and the futures (`Sleep`, `YieldNow`) are never polled —
//! there is no executor to poll them. The signatures are copied from the real
//! crate so the module compiles unchanged and a call that would need a runtime
//! fails the same way offline as it does in a process without one.
//!
//! What that buys: `schedule.rs` is type-checked and its runtime-free half —
//! registration, zones, overrides, reports — is executed. What it does **not**
//! cover: any timing, spawning, draining, or abort behaviour. Those tests live in
//! `schedule.rs` behind `#[tokio::test]` and run with `cargo test`, where the real
//! runtime is available; compiling this module as a test crate here would drag
//! them in and fail, which is why the scheduler binary in `run.sh` is a plain
//! runner and not a `--test` binary.
//!
//! The re-export below mirrors the real crate's `macros` feature: `tokio`
//! re-exports `tokio_macros::main`, which is what `#[tokio::main]` (and the
//! `#[::linda::tokio::main]` that `#[linda_application]` injects) resolves
//! to. The double it points at is `shim_tokio_macros.rs` — a poll-once
//! stand-in, see its documentation.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

/// The runtime handle type; every call reports "no runtime".
pub mod runtime {
    /// Handle to the runtime a task is running on.
    #[derive(Debug)]
    pub struct Handle;

    /// Error of [`Handle::try_current`] when there is no runtime.
    #[derive(Debug)]
    pub struct TryCurrentError;

    impl Handle {
        /// Always `Err`: this shim is never inside a runtime.
        pub fn try_current() -> Result<Handle, TryCurrentError> {
            Err(TryCurrentError)
        }
    }
}

/// Task handles and cooperative yielding.
pub mod task {
    pub use crate::{AbortHandle, JoinError, JoinHandle, YieldNow};

    /// Yields once, in the real crate; here the future is never polled.
    pub fn yield_now() -> YieldNow {
        YieldNow
    }
}

/// Timers; there is no clock behind them.
pub mod time {
    pub use crate::{Elapsed, Sleep, Timeout};

    /// A future that would resolve after `duration`; never polled here.
    pub fn sleep(duration: std::time::Duration) -> Sleep {
        Sleep {
            _duration: duration,
        }
    }

    /// Wraps `future` so it would fail after `duration`; never polled here.
    ///
    /// The signature mirrors the real crate so a job that sets a per-attempt
    /// timeout compiles, and its `Output` is the same `Result<_, Elapsed>` the
    /// scheduler matches on — a shim that resolved to the inner output would not
    /// compile the same code.
    pub fn timeout<F>(_duration: std::time::Duration, future: F) -> Timeout<F>
    where
        F: crate::Future,
    {
        Timeout { _future: future }
    }
}

/// Spawns a task on the current runtime; panics, because there is none.
///
/// The signature mirrors the real crate so the call site type-checks. The body
/// panics loudly rather than pretending to run anything: a check that reached
/// here would be a check this harness cannot answer.
pub fn spawn<F>(_future: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    panic!(
        "the offline tokio shim has no runtime: spawning ({}) needs the real crate",
        std::any::type_name::<F>()
    )
}

/// Handle of a spawned task; only its abort handle is ever used.
pub struct JoinHandle<T> {
    _output: PhantomData<T>,
}

impl<T> JoinHandle<T> {
    /// Handle that cancels the task.
    pub fn abort_handle(&self) -> AbortHandle {
        AbortHandle
    }
}

impl<T> Future for JoinHandle<T> {
    /// `Result`, like the real crate: a test that awaits a spawned task expects a
    /// `JoinError` when it fails, and a shim that resolved to `T` would not compile
    /// the same code.
    type Output = Result<T, JoinError>;

    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Self::Output> {
        panic!("the offline tokio shim never joins a task")
    }
}

/// The future [`time::timeout`] returns; never polled here.
pub struct Timeout<F> {
    _future: F,
}

impl<F> Future for Timeout<F>
where
    F: Future,
{
    type Output = Result<F::Output, Elapsed>;

    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Self::Output> {
        panic!("the offline tokio shim never polls a timeout")
    }
}

/// Why a run did not finish inside its limit; never constructed here.
#[derive(Debug, Clone)]
pub struct Elapsed;

impl std::fmt::Display for Elapsed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the offline tokio shim never polls a timeout")
    }
}

impl std::error::Error for Elapsed {}

/// Why a joined task ended without a value; never constructed here.
#[derive(Debug, Clone)]
pub struct JoinError;

impl std::fmt::Display for JoinError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the offline tokio shim never joins a task")
    }
}

impl std::error::Error for JoinError {}

/// Cancels a task by handle.
#[derive(Debug, Clone)]
pub struct AbortHandle;

impl AbortHandle {
    /// Cancels the task the handle points at. Nothing to cancel here, so this is
    /// a no-op instead of a panic: the scheduler calls it on its stopping path,
    /// where "the task is gone" is the outcome either way.
    pub fn abort(&self) {}
}

/// Future returned by `time::sleep`; never ready.
pub struct Sleep {
    _duration: std::time::Duration,
}

impl Future for Sleep {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<()> {
        panic!("the offline tokio shim has no timer: a `sleep` would never resolve")
    }
}

/// Future returned by `task::yield_now`; never ready.
pub struct YieldNow;

impl Future for YieldNow {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<()> {
        panic!("the offline tokio shim has no executor: a yield would never resolve")
    }
}

/// The `macros` feature re-export: the real crate does `pub use
/// tokio_macros::main` behind it, and generated mains reach the macro as
/// `#[::linda::tokio::main]` because the facade re-exports this crate as
/// `pub use tokio`. The double lives in `shim_tokio_macros.rs`.
pub use tokio_macros::main;
