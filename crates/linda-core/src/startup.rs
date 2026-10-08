//! Startup timeline: what the application did while it was starting, and how long
//! each step took.
//!
//! Spring Boot has the same idea behind `/actuator/startup` and
//! `BufferingApplicationStartup`: the application records named steps with their
//! durations and the Actuator serves them, so "the service takes four seconds to
//! come up" stops being a guess. This module owns the record; the endpoint and the
//! application that fills it live elsewhere.
//!
//! Nothing is recorded automatically. A step is recorded where the application
//! knows the boundaries of its own work — building the environment, applying the
//! auto-configurations, opening the database, binding the address — because only
//! the application knows what is worth timing. A step is also not a lock on the
//! whole process: it is a name, a duration and some details, which makes recording
//! one a cheap operation that never fails.

use crate::exchange::{duration_iso8601, duration_micros, now_millis};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// How many steps a recorder keeps when the caller does not say.
pub const DEFAULT_STARTUP_CAPACITY: usize = 64;

/// One step of the startup timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupStep {
    /// Name of the step, as the application calls it (`environment`, `database`…).
    pub name: String,
    /// When the step was recorded, in milliseconds since the Unix epoch.
    pub timestamp_millis: u64,
    /// How long the step took, in microseconds.
    pub duration_micros: u64,
    /// Extra key/value facts, in the order they were added.
    pub details: Vec<(String, String)>,
}

impl StartupStep {
    /// A step named `name` that took `micros`, timestamped now.
    pub fn new(name: impl Into<String>, duration_micros: u64) -> Self {
        Self::at(name, now_millis(), duration_micros)
    }

    /// A step with an explicit timestamp, for a timeline built after the fact.
    pub fn at(name: impl Into<String>, timestamp_millis: u64, duration_micros: u64) -> Self {
        Self {
            name: name.into(),
            timestamp_millis,
            duration_micros,
            details: Vec::new(),
        }
    }

    /// A step that took `duration`, timestamped now.
    pub fn timed(name: impl Into<String>, duration: Duration) -> Self {
        Self::new(name, duration_micros(duration))
    }

    /// Adds one key/value detail, in insertion order.
    pub fn with_detail(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.details.push((key.into(), value.into()));
        self
    }

    /// Duration in milliseconds, with the fraction the microseconds carry.
    pub fn duration_millis(&self) -> f64 {
        self.duration_micros as f64 / 1_000.0
    }

    /// Duration as an ISO-8601 duration (`PT0.0015S`).
    pub fn duration_iso8601(&self) -> String {
        duration_iso8601(self.duration_micros)
    }

    /// One detail by key.
    pub fn detail(&self, key: &str) -> Option<&str> {
        self.details
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug)]
struct State {
    steps: Mutex<VecDeque<StartupStep>>,
    capacity: usize,
    dropped: AtomicU64,
    started_at_millis: AtomicU64,
}

/// Keeps the startup timeline, bounded and shareable.
///
/// Like [`ExchangeRecorder`](crate::ExchangeRecorder), the buffer is a ring with a
/// fixed capacity: when it is full the oldest step makes room for the new one and
/// `dropped` goes up, so a long startup can never grow without limit. An explicit
/// `record` of a step that does not fit is **not** stored partially — the timeline
/// is either the step or the previous one.
///
/// Cloning shares the same buffer, so the application holds one clone, the Actuator
/// holds another, and both see the same steps. `Default` keeps
/// [`DEFAULT_STARTUP_CAPACITY`] steps.
#[derive(Debug, Clone)]
pub struct StartupRecorder {
    state: Arc<State>,
}

impl Default for StartupRecorder {
    fn default() -> Self {
        Self::new(DEFAULT_STARTUP_CAPACITY)
    }
}

impl StartupRecorder {
    /// A recorder that keeps the last `capacity` steps.
    ///
    /// A capacity of zero records nothing at all — no steps, no drops — which is
    /// how an application turns the timeline off without touching its call sites.
    pub fn new(capacity: usize) -> Self {
        Self {
            state: Arc::new(State {
                steps: Mutex::new(VecDeque::with_capacity(capacity.min(1024))),
                capacity,
                dropped: AtomicU64::new(0),
                started_at_millis: AtomicU64::new(now_millis()),
            }),
        }
    }

    /// Records a step.
    pub fn record(&self, step: StartupStep) {
        if self.state.capacity == 0 {
            return;
        }
        let mut steps = self.state.steps.lock();
        if steps.len() == self.state.capacity {
            steps.pop_front();
            self.state.dropped.fetch_add(1, Ordering::Relaxed);
        }
        steps.push_back(step);
    }

    /// Records a step named `name` that took `duration`.
    pub fn record_step(&self, name: impl Into<String>, duration: Duration) {
        self.record(StartupStep::timed(name, duration));
    }

    /// Records a step named `name` that took `micros` microseconds.
    pub fn record_micros(&self, name: impl Into<String>, micros: u64) {
        self.record(StartupStep::new(name, micros));
    }

    /// The timeline, oldest first: a startup reads forward.
    pub fn steps(&self) -> Vec<StartupStep> {
        self.state.steps.lock().iter().cloned().collect()
    }

    /// The last `limit` steps, still oldest first.
    ///
    /// The tail of a startup is where the interesting steps usually are — the ones
    /// that decided how long it took — so the endpoint reads from the end and keeps
    /// the order a reader expects.
    pub fn last(&self, limit: usize) -> Vec<StartupStep> {
        let steps = self.state.steps.lock();
        let skip = steps.len().saturating_sub(limit);
        steps.iter().skip(skip).cloned().collect()
    }

    /// The step that took longest, if any was recorded.
    pub fn slowest(&self) -> Option<StartupStep> {
        self.state
            .steps
            .lock()
            .iter()
            .max_by_key(|step| step.duration_micros)
            .cloned()
    }

    /// How many steps are kept right now.
    pub fn len(&self) -> usize {
        self.state.steps.lock().len()
    }

    /// Whether nothing has been recorded.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many steps fit before the oldest one is dropped.
    pub fn capacity(&self) -> usize {
        self.state.capacity
    }

    /// How many steps were dropped to make room, cumulatively.
    pub fn dropped(&self) -> u64 {
        self.state.dropped.load(Ordering::Relaxed)
    }

    /// When the recorder was created, in milliseconds since the Unix epoch.
    ///
    /// The application creates it at the earliest point it can, so this is the
    /// closest thing to "when the startup began" that the timeline has.
    pub fn started_at_millis(&self) -> u64 {
        self.state.started_at_millis.load(Ordering::Relaxed)
    }

    /// Empties the timeline without touching the drop counter.
    pub fn clear(&self) {
        self.state.steps.lock().clear();
    }

    /// The sum of every kept step, in microseconds.
    ///
    /// It is the time the recorded work took, which is not the same as the time the
    /// startup took: the steps an application does not record are the difference.
    /// Reported as `totalDurationMicros` next to `recorded`, so nobody reads it as
    /// the whole startup.
    pub fn total_duration_micros(&self) -> u64 {
        self.state
            .steps
            .lock()
            .iter()
            .map(|step| step.duration_micros)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(name: &str, micros: u64) -> StartupStep {
        StartupStep::at(name, 1_700_000_000_000, micros)
    }

    #[test]
    fn a_step_is_plain_data() {
        let step = step("environment", 1_500).with_detail("profiles", "dev");

        assert_eq!(step.name, "environment");
        assert_eq!(step.duration_micros, 1_500);
        assert_eq!(step.duration_millis(), 1.5);
        assert_eq!(step.duration_iso8601(), "PT0.0015S");
        assert_eq!(step.timestamp_millis, 1_700_000_000_000);
        assert_eq!(step.detail("profiles"), Some("dev"));
        assert_eq!(step.detail("missing"), None);
    }

    #[test]
    fn a_step_timestamps_itself_and_keeps_details_in_order() {
        let before = crate::exchange::now_millis();
        let step = StartupStep::timed("database", Duration::from_micros(2_000))
            .with_detail("engine", "sqlite")
            .with_detail("migrations", "3");
        let after = crate::exchange::now_millis();

        assert!((before..=after).contains(&step.timestamp_millis));
        assert_eq!(step.duration_micros, 2_000);
        assert_eq!(
            step.details
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            vec!["engine", "migrations"]
        );
    }

    #[test]
    fn the_timeline_reads_forward() {
        let recorder = StartupRecorder::new(8);
        for (name, micros) in [("environment", 100), ("context", 200), ("router", 50)] {
            recorder.record(step(name, micros));
        }

        assert_eq!(
            recorder
                .steps()
                .iter()
                .map(|step| step.name.as_str())
                .collect::<Vec<_>>(),
            vec!["environment", "context", "router"],
            "oldest first, the order they happened in"
        );
    }

    #[test]
    fn the_last_steps_keep_the_order_a_reader_expects() {
        let recorder = StartupRecorder::new(8);
        for index in 0..5 {
            recorder.record(step(&format!("step-{index}"), 100));
        }

        assert_eq!(
            recorder
                .last(2)
                .iter()
                .map(|step| step.name.as_str())
                .collect::<Vec<_>>(),
            vec!["step-3", "step-4"],
            "the most recent ones, still oldest first"
        );
        assert_eq!(
            recorder.last(99).len(),
            5,
            "asking for more is not an error"
        );
        assert!(recorder.last(0).is_empty());
    }

    #[test]
    fn a_full_timeline_drops_the_oldest_and_counts_it() {
        let recorder = StartupRecorder::new(2);
        recorder.record(step("first", 1));
        recorder.record(step("second", 1));
        recorder.record(step("third", 1));

        assert_eq!(recorder.len(), 2);
        assert_eq!(recorder.dropped(), 1);
        assert_eq!(
            recorder
                .steps()
                .iter()
                .map(|step| step.name.as_str())
                .collect::<Vec<_>>(),
            vec!["second", "third"],
            "the oldest made room"
        );
    }

    #[test]
    fn zero_capacity_records_nothing_at_all() {
        let recorder = StartupRecorder::new(0);
        recorder.record(step("environment", 100));
        recorder.record_micros("context", 200);
        recorder.record_step("router", Duration::from_millis(1));

        assert!(recorder.is_empty());
        assert_eq!(recorder.dropped(), 0, "a disabled recorder drops nothing");
        assert_eq!(recorder.total_duration_micros(), 0);
    }

    #[test]
    fn clearing_keeps_the_counters_honest() {
        let recorder = StartupRecorder::new(2);
        recorder.record(step("a", 1));
        recorder.record(step("b", 1));
        recorder.record(step("c", 1));
        recorder.clear();

        assert!(recorder.is_empty());
        assert_eq!(recorder.dropped(), 1, "what was dropped stays dropped");
        assert_eq!(recorder.capacity(), 2);
    }

    #[test]
    fn cloning_shares_one_timeline() {
        let recorder = StartupRecorder::new(4);
        let clone = recorder.clone();
        clone.record(step("environment", 100));

        assert_eq!(recorder.len(), 1);
        assert_eq!(recorder.steps(), clone.steps());
        assert_eq!(recorder.dropped(), clone.dropped());
    }

    #[test]
    fn the_total_sums_what_was_recorded() {
        let recorder = StartupRecorder::new(8);
        recorder.record(step("environment", 1_500));
        recorder.record(step("database", 2_500));

        assert_eq!(recorder.total_duration_micros(), 4_000);
        assert_eq!(StartupRecorder::new(1).total_duration_micros(), 0);
    }

    #[test]
    fn the_slowest_step_is_the_one_worth_looking_at() {
        let recorder = StartupRecorder::new(8);
        assert_eq!(recorder.slowest(), None);

        recorder.record(step("environment", 1_500));
        recorder.record(step("database", 9_000));
        recorder.record(step("router", 300));

        let slowest = recorder.slowest().expect("a slowest step");
        assert_eq!(slowest.name, "database");
        assert_eq!(slowest.duration_micros, 9_000);
    }

    #[test]
    fn the_recorder_remembers_when_it_was_created() {
        let before = crate::exchange::now_millis();
        let recorder = StartupRecorder::new(4);
        let after = crate::exchange::now_millis();

        assert!((before..=after).contains(&recorder.started_at_millis()));
        assert_eq!(
            recorder.clone().started_at_millis(),
            recorder.started_at_millis(),
            "the start does not move when the recorder is shared"
        );
    }

    #[test]
    fn the_default_recorder_keeps_a_startup_worth_of_steps() {
        let recorder = StartupRecorder::default();

        assert_eq!(recorder.capacity(), DEFAULT_STARTUP_CAPACITY);
        assert!(recorder.is_empty());
        for index in 0..DEFAULT_STARTUP_CAPACITY + 5 {
            recorder.record_micros(format!("step-{index}"), 10);
        }
        assert_eq!(recorder.len(), DEFAULT_STARTUP_CAPACITY);
        assert_eq!(recorder.dropped(), 5);
    }

    #[test]
    fn a_step_that_does_not_fit_never_lands_partially() {
        let recorder = StartupRecorder::new(1);
        recorder.record(step("first", 10));
        recorder.record(step("second", 20));
        recorder.record(step("third", 30));

        let steps = recorder.steps();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].name, "third", "a whole step, not half of two");
        assert_eq!(recorder.dropped(), 2);
    }
}
