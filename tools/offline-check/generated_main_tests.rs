//! A real generated main — included, compiled and executed offline.
//!
//! `render_generated_mains.py` drops the rendered `worker` variant (the pure
//! one: environment, logging, the generated `from_environment` binding, a
//! context start — no web, no SQLx, no serde) where `run.sh` points
//! `LINDA_GENERATED_MAIN_DIR`, together with the `application.toml` pair the
//! same command writes, and this target `include!`s that exact main: every
//! template literal, in the order `cargo linda new` writes them, has to type
//! check against the **real** facade rlib — not just parse, which is all the
//! syntax check can promise.
//!
//! The `#[linda_application]` on the included `async fn main` still injects
//! `#[::linda::tokio::main]`, the poll-once double: it emits the body as
//! `pub async fn __linda_main_body` (so a test can poll it and assert on the
//! outcome) next to the `pub fn main()` that runs it once — the same code
//! path a real binary takes.
//!
//! Both tests run inside the generated directory — the harness holds the
//! process directory in place while they do — so `from_directory(".")` reads
//! the same `application.toml` a scaffolded project ships. The worker
//! registers no scheduled jobs, so its startup never needs the runtime and
//! one poll runs the whole boot: profiles load, logging wires up (its output
//! shows in the captured test log), `application.name` binds through the
//! generated `from_environment`, the context starts, and the main returns
//! `Ok(())` — the same result a real runtime produces, exercised here
//! without one. The boundary where the runtime stops being optional — a
//! context that *does* have jobs to schedule — is `context_tests`' line, and
//! this file deliberately stays on the boot side of it.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::task::{Context, Poll, Waker};

mod worker_main {
    include!(concat!(env!("LINDA_GENERATED_MAIN_DIR"), "/worker.rs"));
}

/// Serialises the two tests and pins the process directory to the generated
/// project while they run; the guard restores it on the way out, panics
/// included, because a test binary's directory belongs to every test.
struct Project {
    _lock: MutexGuard<'static, ()>,
    previous: std::path::PathBuf,
}

fn enter_project() -> Project {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let lock = LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(
        // A poisoned lock means the other test panicked mid-run; the directory
        // still has to be restorable, so take it over instead of failing here.
        |poison| poison.into_inner(),
    );
    let previous = std::env::current_dir().expect("the harness runs from a directory");
    std::env::set_current_dir(concat!(env!("LINDA_GENERATED_MAIN_DIR")))
        .expect("the render step created the generated project directory");
    Project {
        _lock: lock,
        previous,
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        std::env::set_current_dir(&self.previous).ok();
    }
}

/// One poll on a waker that never wakes: everything the worker main does is
/// ready on the first poll, so it runs to completion.
fn poll_once<F: Future>(future: F) -> Option<F::Output> {
    struct NoWake;
    impl std::task::Wake for NoWake {
        fn wake(self: Arc<Self>) {}
    }
    let mut future = Box::pin(future);
    let waker: Waker = Arc::new(NoWake).into();
    let mut context = Context::from_waker(&waker);
    match future.as_mut().poll(&mut context) {
        Poll::Ready(output) => Some(output),
        Poll::Pending => None,
    }
}

/// The binary path: the `pub fn main` the doubled attribute emits runs the
/// body once and returns — exactly what a real binary executes at startup,
/// with the generated project's configuration behind it.
#[test]
fn generated_worker_main_entry_point_runs() {
    let _project = enter_project();
    worker_main::main();
}

/// The whole boot, asserted: the generated `application.toml` pair loads, the
/// generated `from_environment` binding reads `application.name` (it fails
/// loudly when the property is missing, which is how the harness knows the
/// right file was read), logging wires up, and the jobless context starts
/// without a runtime — the main ends where a real runtime ends it, in
/// `Ok(())`.
#[test]
fn generated_worker_main_boots_the_application() {
    let _project = enter_project();
    let outcome = poll_once(worker_main::__linda_main_body())
        .expect("the worker main awaits nothing, so one poll runs it");
    outcome.expect("a worker registers no jobs, so its boot needs no runtime");
}
