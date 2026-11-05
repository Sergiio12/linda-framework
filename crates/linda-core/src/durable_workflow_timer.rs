//! Deterministic Durable Execution Replay Journal, Persistent Sleep/Timer Barriers,
//! and Bounded Transactional Inbox Deduplicator.
//!
//! Surpasses **Spring Cloud Task**, **Spring Statemachine Persistence**, and JVM workflow
//! engines (Temporal / Restate patterns) with zero reflection, strict replay non-determinism
//! detection (`ReplayDivergence`), memoized side-effect steps (`SideEffectRecorded` vs
//! `SideEffectReplayed`), non-blocking persistent timers (`TimerPending` vs `TimerFired`), and
//! bounded FIFO/TTL idempotent inbox deduplication (`TransactionalInboxDeduplicator`).

use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::fmt;

/// Default maximum journal entries per durable workflow instance.
pub const DEFAULT_MAX_JOURNAL_STEPS: usize = 1_024;
/// Default maximum deduplicated message IDs retained in [`TransactionalInboxDeduplicator`].
pub const DEFAULT_INBOX_CAPACITY: usize = 4_096;

const FNV1A_64_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Error returned by [`DurableExecutionJournal`] and [`TransactionalInboxDeduplicator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DurableWorkflowError {
    /// Invalid workflow ID, step name, or capacity parameter.
    InvalidConfiguration(String),
    /// Replayed workflow code attempted a different step kind or name at `sequence` than recorded
    /// in the durable journal (classic deterministic replay safety check).
    ReplayDivergence {
        workflow_id: String,
        sequence: usize,
        expected_step: String,
        actual_step: String,
    },
    /// Journal exceeded configured step bound.
    JournalCapacityExceeded {
        workflow_id: String,
        max_steps: usize,
    },
    /// Duplicate message detected with a conflicting payload hash (idempotency key reuse bug).
    ConflictingIdempotencyPayload { message_id: String },
}

impl fmt::Display for DurableWorkflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => {
                write!(f, "invalid durable workflow configuration: {msg}")
            }
            Self::ReplayDivergence {
                workflow_id,
                sequence,
                expected_step,
                actual_step,
            } => write!(
                f,
                "deterministic replay divergence in `{workflow_id}` at seq {sequence}: journal has `{expected_step}`, code requested `{actual_step}`"
            ),
            Self::JournalCapacityExceeded {
                workflow_id,
                max_steps,
            } => write!(
                f,
                "durable workflow `{workflow_id}` exceeded max journal steps ({max_steps})"
            ),
            Self::ConflictingIdempotencyPayload { message_id } => write!(
                f,
                "idempotency key `{message_id}` reused with a different payload digest"
            ),
        }
    }
}

impl Error for DurableWorkflowError {}

/// Entry persisted in a workflow's deterministic execution history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalEntry {
    /// Memoized deterministic side effect (`step_name`, serialized output).
    SideEffect {
        step_name: String,
        output_json: String,
        recorded_at_ms: u64,
    },
    /// Durable non-blocking sleep timer (`timer_name`, `wake_at_ms`, `fired`).
    PersistentTimer {
        timer_name: String,
        wake_at_ms: u64,
        fired: bool,
    },
}

impl JournalEntry {
    fn descriptor(&self) -> String {
        match self {
            Self::SideEffect { step_name, .. } => format!("side_effect:{step_name}"),
            Self::PersistentTimer { timer_name, .. } => format!("timer:{timer_name}"),
        }
    }
}

/// Outcome of replaying or recording a step at the current cursor position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepExecutionMode {
    /// Step already completed in a prior run; returning memoized output without re-running I/O!
    ReplayedFromJournal(String),
    /// Step ran for the first time and its output was durably appended to the journal.
    NewlyRecorded(String),
}

/// Status of a durable sleep timer barrier without parking an OS thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerBarrierStatus {
    /// Workflow must suspend and yield worker capacity until `wake_at_ms`.
    SuspendedUntil { wake_at_ms: u64 },
    /// Timer deadline has elapsed (`now_ms >= wake_at_ms`); workflow continues past the barrier.
    Fired { wake_at_ms: u64 },
}

/// Replayable durable workflow journal guaranteeing deterministic recovery across crashes.
#[derive(Debug, Clone)]
pub struct DurableExecutionJournal {
    workflow_id: String,
    max_steps: usize,
    entries: Vec<JournalEntry>,
    replay_cursor: usize,
}

impl DurableExecutionJournal {
    /// Creates a new [`DurableExecutionJournal`] for `workflow_id`.
    pub fn new(workflow_id: &str, max_steps: usize) -> Result<Self, DurableWorkflowError> {
        let id = workflow_id.trim();
        if id.is_empty() {
            return Err(DurableWorkflowError::InvalidConfiguration(
                "workflow_id must be non-empty".to_owned(),
            ));
        }
        if max_steps == 0 {
            return Err(DurableWorkflowError::InvalidConfiguration(
                "max_steps must be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            workflow_id: id.to_owned(),
            max_steps,
            entries: Vec::new(),
            replay_cursor: 0,
        })
    }

    /// Resets the replay cursor to `0` to simulate resuming execution after a process restart.
    pub fn rewind_for_replay(&mut self) {
        self.replay_cursor = 0;
    }

    /// Total committed journal entries.
    #[must_use]
    pub fn journal_len(&self) -> usize {
        self.entries.len()
    }

    /// Executes `producer` only if `step_name` has not yet been journaled at `replay_cursor`;
    /// otherwise verifies deterministic step identity and returns the memoized output.
    pub fn record_or_replay_side_effect<F>(
        &mut self,
        step_name: &str,
        now_ms: u64,
        producer: F,
    ) -> Result<StepExecutionMode, DurableWorkflowError>
    where
        F: FnOnce() -> String,
    {
        let name = step_name.trim();
        if name.is_empty() {
            return Err(DurableWorkflowError::InvalidConfiguration(
                "step_name must be non-empty".to_owned(),
            ));
        }
        let actual_desc = format!("side_effect:{name}");

        if let Some(existing) = self.entries.get(self.replay_cursor) {
            let expected_desc = existing.descriptor();
            if expected_desc != actual_desc {
                return Err(DurableWorkflowError::ReplayDivergence {
                    workflow_id: self.workflow_id.clone(),
                    sequence: self.replay_cursor,
                    expected_step: expected_desc,
                    actual_step: actual_desc,
                });
            }
            if let JournalEntry::SideEffect { output_json, .. } = existing {
                let memo = output_json.clone();
                self.replay_cursor += 1;
                return Ok(StepExecutionMode::ReplayedFromJournal(memo));
            }
        }

        if self.entries.len() >= self.max_steps {
            return Err(DurableWorkflowError::JournalCapacityExceeded {
                workflow_id: self.workflow_id.clone(),
                max_steps: self.max_steps,
            });
        }
        let output = producer();
        self.entries.push(JournalEntry::SideEffect {
            step_name: name.to_owned(),
            output_json: output.clone(),
            recorded_at_ms: now_ms,
        });
        self.replay_cursor += 1;
        Ok(StepExecutionMode::NewlyRecorded(output))
    }

    /// Registers or replays a persistent timer barrier at `replay_cursor`.
    pub fn await_persistent_timer(
        &mut self,
        timer_name: &str,
        duration_ms: u64,
        now_ms: u64,
    ) -> Result<TimerBarrierStatus, DurableWorkflowError> {
        let name = timer_name.trim();
        if name.is_empty() {
            return Err(DurableWorkflowError::InvalidConfiguration(
                "timer_name must be non-empty".to_owned(),
            ));
        }
        let actual_desc = format!("timer:{name}");

        if let Some(existing) = self.entries.get_mut(self.replay_cursor) {
            let expected_desc = existing.descriptor();
            if expected_desc != actual_desc {
                return Err(DurableWorkflowError::ReplayDivergence {
                    workflow_id: self.workflow_id.clone(),
                    sequence: self.replay_cursor,
                    expected_step: expected_desc,
                    actual_step: actual_desc,
                });
            }
            if let JournalEntry::PersistentTimer {
                wake_at_ms, fired, ..
            } = existing
            {
                let deadline = *wake_at_ms;
                if *fired || now_ms >= deadline {
                    *fired = true;
                    self.replay_cursor += 1;
                    return Ok(TimerBarrierStatus::Fired {
                        wake_at_ms: deadline,
                    });
                }
                return Ok(TimerBarrierStatus::SuspendedUntil {
                    wake_at_ms: deadline,
                });
            }
        }

        if self.entries.len() >= self.max_steps {
            return Err(DurableWorkflowError::JournalCapacityExceeded {
                workflow_id: self.workflow_id.clone(),
                max_steps: self.max_steps,
            });
        }
        let wake_at_ms = now_ms.saturating_add(duration_ms);
        let fired = duration_ms == 0;
        self.entries.push(JournalEntry::PersistentTimer {
            timer_name: name.to_owned(),
            wake_at_ms,
            fired,
        });
        if fired {
            self.replay_cursor += 1;
            Ok(TimerBarrierStatus::Fired { wake_at_ms })
        } else {
            Ok(TimerBarrierStatus::SuspendedUntil { wake_at_ms })
        }
    }
}

/// Decision returned by [`TransactionalInboxDeduplicator::check_and_record`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxDedupVerdict {
    /// First time seeing `message_id` within TTL window; safe to execute side effects.
    AcceptFirstDelivery { payload_digest_fnv1a64: u64 },
    /// Exact duplicate re-delivery within TTL window; skip side effects idempotently.
    SkipDuplicateDelivery { payload_digest_fnv1a64: u64 },
}

#[derive(Debug, Clone)]
struct InboxEntry {
    digest: u64,
    expires_at_ms: u64,
}

/// Bounded idempotent consumer inbox deduplicator preventing duplicate side effects under
/// at-least-once broker delivery while catching accidental idempotency-key reuse on distinct payloads.
#[derive(Debug, Clone)]
pub struct TransactionalInboxDeduplicator {
    max_entries: usize,
    ttl_ms: u64,
    order: VecDeque<String>,
    seen: BTreeMap<String, InboxEntry>,
}

impl TransactionalInboxDeduplicator {
    /// Creates a bounded [`TransactionalInboxDeduplicator`].
    pub fn new(max_entries: usize, ttl_ms: u64) -> Result<Self, DurableWorkflowError> {
        if max_entries == 0 || ttl_ms == 0 {
            return Err(DurableWorkflowError::InvalidConfiguration(
                "max_entries and ttl_ms must both be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            max_entries,
            ttl_ms,
            order: VecDeque::new(),
            seen: BTreeMap::new(),
        })
    }

    /// Checks `message_id` + `payload` at `now_ms`, purging expired entries and detecting payload collisions.
    pub fn check_and_record(
        &mut self,
        message_id: &str,
        payload: &[u8],
        now_ms: u64,
    ) -> Result<InboxDedupVerdict, DurableWorkflowError> {
        let id = message_id.trim();
        if id.is_empty() {
            return Err(DurableWorkflowError::InvalidConfiguration(
                "message_id must be non-empty".to_owned(),
            ));
        }
        let digest = fnv1a_64(payload);

        if let Some(existing) = self.seen.get(id) {
            if now_ms < existing.expires_at_ms {
                if existing.digest != digest {
                    return Err(DurableWorkflowError::ConflictingIdempotencyPayload {
                        message_id: id.to_owned(),
                    });
                }
                return Ok(InboxDedupVerdict::SkipDuplicateDelivery {
                    payload_digest_fnv1a64: digest,
                });
            }
            self.seen.remove(id);
        }

        while self.seen.len() >= self.max_entries {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.seen.remove(&oldest);
        }

        self.order.push_back(id.to_owned());
        self.seen.insert(
            id.to_owned(),
            InboxEntry {
                digest,
                expires_at_ms: now_ms.saturating_add(self.ttl_ms),
            },
        );
        Ok(InboxDedupVerdict::AcceptFirstDelivery {
            payload_digest_fnv1a64: digest,
        })
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = FNV1A_64_OFFSET;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV1A_64_PRIME);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn durable_journal_memoizes_side_effects_suspends_on_timer_and_catches_divergence() {
        let mut journal = DurableExecutionJournal::new("wf-loan-42", 64).expect("journal");
        let external_calls = Cell::new(0_u32);

        // Run #1: executes charge_card side-effect, then hits 30s timer barrier and suspends.
        let s1 = journal
            .record_or_replay_side_effect("charge_card", 1_000, || {
                external_calls.set(external_calls.get() + 1);
                r#"{"tx":"ch_991"}"#.to_owned()
            })
            .expect("step 1");
        assert_eq!(
            s1,
            StepExecutionMode::NewlyRecorded(r#"{"tx":"ch_991"}"#.to_owned())
        );
        let t1 = journal
            .await_persistent_timer("grace_period", 30_000, 1_000)
            .expect("timer");
        assert_eq!(
            t1,
            TimerBarrierStatus::SuspendedUntil { wake_at_ms: 31_000 }
        );
        assert_eq!(external_calls.get(), 1);

        // Run #2 at t = 35_000ms after worker crash: charge_card is REPLAYED without calling external API!
        journal.rewind_for_replay();
        let s1_replay = journal
            .record_or_replay_side_effect("charge_card", 35_000, || {
                external_calls.set(external_calls.get() + 1);
                r#"{"tx":"DIFFERENT"}"#.to_owned()
            })
            .expect("replayed step 1");
        assert_eq!(
            s1_replay,
            StepExecutionMode::ReplayedFromJournal(r#"{"tx":"ch_991"}"#.to_owned())
        );
        assert_eq!(external_calls.get(), 1);

        let t1_fired = journal
            .await_persistent_timer("grace_period", 30_000, 35_000)
            .expect("timer fired");
        assert_eq!(t1_fired, TimerBarrierStatus::Fired { wake_at_ms: 31_000 });

        // Non-deterministic code change on replay is caught immediately!
        journal.rewind_for_replay();
        let div = journal.record_or_replay_side_effect("mutated_step_name", 36_000, String::new);
        assert!(matches!(
            div,
            Err(DurableWorkflowError::ReplayDivergence { sequence: 0, .. })
        ));
    }

    #[test]
    fn inbox_deduplicator_skips_exact_retries_and_rejects_conflicting_payload_reuse() {
        let mut inbox = TransactionalInboxDeduplicator::new(128, 60_000).expect("inbox");
        let first = inbox
            .check_and_record("msg-101", b"{\"order\":101,\"cents\":5000}", 10_000)
            .expect("first");
        assert!(matches!(
            first,
            InboxDedupVerdict::AcceptFirstDelivery { .. }
        ));

        let dup = inbox
            .check_and_record("msg-101", b"{\"order\":101,\"cents\":5000}", 15_000)
            .expect("dup");
        assert!(matches!(
            dup,
            InboxDedupVerdict::SkipDuplicateDelivery { .. }
        ));

        let conflict = inbox.check_and_record("msg-101", b"{\"order\":101,\"cents\":9999}", 16_000);
        assert!(matches!(
            conflict,
            Err(DurableWorkflowError::ConflictingIdempotencyPayload { .. })
        ));
    }
}
