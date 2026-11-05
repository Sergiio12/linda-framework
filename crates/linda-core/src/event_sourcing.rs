//! Clean Architecture Event Sourcing contracts, optimistic concurrency stream
//! assertions (`ExpectedVersion`), and snapshot-accelerated aggregate rehydration.

use crate::architecture::{Clock, DomainError, SystemClock};
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Optimistic concurrency precondition checked when appending to an event stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedVersion {
    /// Appends regardless of current stream version.
    Any,
    /// Requires the stream not to exist yet (`version == 0`).
    NoStream,
    /// Requires the stream's latest committed version to equal the given sequence.
    Exact(u64),
}

/// Immutable event envelope persisted inside an append-only stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEvent<E> {
    pub stream_id: String,
    /// 1-based contiguous sequence number within `stream_id`.
    pub stream_version: u64,
    pub event_type: String,
    pub occurred_at_millis: u64,
    pub correlation_id: String,
    pub payload: E,
}

/// Periodic point-in-time aggregate snapshot accelerating stream rehydration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregateSnapshot<S> {
    pub stream_id: String,
    /// Stream version already folded into `state`.
    pub stream_version: u64,
    pub captured_at_millis: u64,
    pub state: S,
}

/// Pure Domain contract for aggregates reconstructed from immutable domain events.
pub trait EventSourcedAggregate: Default + Clone + Send + Sync {
    /// Domain event enum applied to evolve aggregate state.
    type Event: Clone + Send + Sync;

    /// Deterministic state transition folding one committed event into `self`.
    fn apply(&mut self, event: &Self::Event);
}

/// Rehydrates an [`EventSourcedAggregate`] from an optional snapshot plus trailing
/// events, verifying strictly contiguous `stream_version` sequence numbers.
pub fn rehydrate_aggregate<A: EventSourcedAggregate>(
    snapshot: Option<AggregateSnapshot<A>>,
    trailing_events: &[StoredEvent<A::Event>],
) -> Result<(u64, A), DomainError> {
    let (mut version, mut state) = match snapshot {
        Some(snap) => (snap.stream_version, snap.state),
        None => (0_u64, A::default()),
    };

    for envelope in trailing_events {
        let expected_next = version.checked_add(1).ok_or_else(|| {
            DomainError::invariant("event_stream.version_overflow", "Stream version overflow")
        })?;
        if envelope.stream_version != expected_next {
            return Err(DomainError::concurrency(
                "event_stream.non_contiguous",
                format!(
                    "Expected stream version {expected_next} for `{}`, found {}",
                    envelope.stream_id, envelope.stream_version
                ),
            ));
        }
        state.apply(&envelope.payload);
        version = expected_next;
    }

    Ok((version, state))
}

#[derive(Default)]
struct EventStoreData<E, S> {
    streams: BTreeMap<String, Vec<StoredEvent<E>>>,
    snapshots: BTreeMap<String, AggregateSnapshot<S>>,
}

/// Thread-safe in-memory Event Store + Snapshot Store enforcing [`ExpectedVersion`]
/// optimistic concurrency control (`409 Conflict` via [`DomainError::concurrency`]).
pub struct InMemoryEventStore<E, S = ()> {
    data: RwLock<EventStoreData<E, S>>,
}

impl<E, S> Default for InMemoryEventStore<E, S> {
    fn default() -> Self {
        Self {
            data: RwLock::new(EventStoreData {
                streams: BTreeMap::new(),
                snapshots: BTreeMap::new(),
            }),
        }
    }
}

impl<E: Clone, S: Clone> InMemoryEventStore<E, S> {
    /// Creates an empty in-memory event and snapshot store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Atomically appends `(event_type, payload)` tuples to `stream_id` if `expected`
    /// matches the current stream head, returning the new stream head version.
    pub fn append<I>(
        &self,
        stream_id: &str,
        expected: ExpectedVersion,
        correlation_id: &str,
        events: I,
    ) -> Result<u64, DomainError>
    where
        I: IntoIterator<Item = (String, E)>,
    {
        self.append_with_clock(stream_id, expected, correlation_id, events, &SystemClock)
    }

    /// Atomically appends events using a deterministic [`Clock`].
    pub fn append_with_clock<I>(
        &self,
        stream_id: &str,
        expected: ExpectedVersion,
        correlation_id: &str,
        events: I,
        clock: &dyn Clock,
    ) -> Result<u64, DomainError>
    where
        I: IntoIterator<Item = (String, E)>,
    {
        if stream_id.trim().is_empty() {
            return Err(DomainError::validation(
                "event_stream.invalid_id",
                "Stream ID must not be empty",
            ));
        }

        let mut guard = self.data.write().unwrap_or_else(|e| e.into_inner());
        let current_ver = guard
            .streams
            .get(stream_id)
            .and_then(|list| list.last())
            .map_or(0, |last| last.stream_version);

        match expected {
            ExpectedVersion::Any => {}
            ExpectedVersion::NoStream if current_ver != 0 => {
                return Err(DomainError::concurrency(
                    "event_stream.already_exists",
                    format!("Stream `{stream_id}` already exists at version {current_ver}"),
                ));
            }
            ExpectedVersion::Exact(exp) if exp != current_ver => {
                return Err(DomainError::concurrency(
                    "event_stream.version_conflict",
                    format!(
                        "Optimistic lock failed on `{stream_id}`: expected version {exp}, actual {current_ver}"
                    ),
                ));
            }
            _ => {}
        }

        let now = clock.now_millis();
        let stream = guard.streams.entry(stream_id.to_owned()).or_default();
        let mut next_ver = current_ver;
        for (event_type, payload) in events {
            next_ver = next_ver.checked_add(1).ok_or_else(|| {
                DomainError::invariant("event_stream.version_overflow", "Stream version overflow")
            })?;
            stream.push(StoredEvent {
                stream_id: stream_id.to_owned(),
                stream_version: next_ver,
                event_type,
                occurred_at_millis: now,
                correlation_id: correlation_id.to_owned(),
                payload,
            });
        }
        Ok(next_ver)
    }

    /// Reads committed events in `stream_id` strictly after `after_version` (`0` reads all).
    pub fn load_since(&self, stream_id: &str, after_version: u64) -> Vec<StoredEvent<E>> {
        let guard = self.data.read().unwrap_or_else(|e| e.into_inner());
        guard
            .streams
            .get(stream_id)
            .map(|list| {
                list.iter()
                    .filter(|ev| ev.stream_version > after_version)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Saves a point-in-time aggregate snapshot at `stream_version`.
    pub fn save_snapshot(&self, stream_id: &str, stream_version: u64, state: S) {
        let mut guard = self.data.write().unwrap_or_else(|e| e.into_inner());
        guard.snapshots.insert(
            stream_id.to_owned(),
            AggregateSnapshot {
                stream_id: stream_id.to_owned(),
                stream_version,
                captured_at_millis: SystemClock.now_millis(),
                state,
            },
        );
    }

    /// Retrieves the latest stored snapshot for `stream_id`, if any.
    pub fn latest_snapshot(&self, stream_id: &str) -> Option<AggregateSnapshot<S>> {
        let guard = self.data.read().unwrap_or_else(|e| e.into_inner());
        guard.snapshots.get(stream_id).cloned()
    }
}

impl<A> InMemoryEventStore<A::Event, A>
where
    A: EventSourcedAggregate,
{
    /// Loads the latest snapshot plus delta events and rehydrates `A` in $O(\Delta)$.
    pub fn load_aggregate(&self, stream_id: &str) -> Result<(u64, A), DomainError> {
        let snap = self.latest_snapshot(stream_id);
        let since = snap.as_ref().map_or(0, |s| s.stream_version);
        let delta = self.load_since(stream_id, since);
        rehydrate_aggregate(snap, &delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::DomainErrorKind;

    #[derive(Debug, Default, Clone, PartialEq, Eq)]
    struct WalletAggregate {
        balance_cents: i64,
        closed: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum WalletEvent {
        Credited(i64),
        Debited(i64),
        Closed,
    }

    impl EventSourcedAggregate for WalletAggregate {
        type Event = WalletEvent;

        fn apply(&mut self, event: &Self::Event) {
            match event {
                WalletEvent::Credited(amount) => self.balance_cents += amount,
                WalletEvent::Debited(amount) => self.balance_cents -= amount,
                WalletEvent::Closed => self.closed = true,
            }
        }
    }

    #[test]
    fn event_store_enforces_optimistic_concurrency_and_rehydrates_from_snapshot_delta() {
        let store = InMemoryEventStore::<WalletEvent, WalletAggregate>::new();
        let v2 = store
            .append(
                "wallet-42",
                ExpectedVersion::NoStream,
                "corr-1",
                [
                    ("Credited".to_owned(), WalletEvent::Credited(10_000)),
                    ("Debited".to_owned(), WalletEvent::Debited(2_500)),
                ],
            )
            .expect("initial append");
        assert_eq!(v2, 2);

        // Concurrent writer expecting version 1 must fail with 409 Concurrency error
        let conflict = store
            .append(
                "wallet-42",
                ExpectedVersion::Exact(1),
                "corr-race",
                [("Debited".to_owned(), WalletEvent::Debited(1_000))],
            )
            .expect_err("stale expected version must fail");
        assert_eq!(conflict.kind(), DomainErrorKind::Concurrency);

        // Snapshot at v2, then append v3 & v4 and rehydrate only from delta
        let (ver, snap_state) = store.load_aggregate("wallet-42").expect("load v2");
        assert_eq!(ver, 2);
        assert_eq!(snap_state.balance_cents, 7_500);
        store.save_snapshot("wallet-42", ver, snap_state);

        let v4 = store
            .append(
                "wallet-42",
                ExpectedVersion::Exact(2),
                "corr-2",
                [
                    ("Credited".to_owned(), WalletEvent::Credited(500)),
                    ("Closed".to_owned(), WalletEvent::Closed),
                ],
            )
            .expect("append v3..v4");
        assert_eq!(v4, 4);

        let (final_ver, wallet) = store.load_aggregate("wallet-42").expect("load v4");
        assert_eq!(final_ver, 4);
        assert_eq!(wallet.balance_cents, 8_000);
        assert!(wallet.closed);
    }
}
