//! Bi-temporal (`valid_time` + `tx_time`) entity audit & retroactive correction ledger.
//!
//! Surpasses **Hibernate Envers** / **Spring Data Envers** (which only track single-axis
//! system transaction revisions) by maintaining two orthogonal time dimensions:
//! - **Valid Time** (`[valid_from_secs, valid_to_secs)`): when a business fact was true in reality.
//! - **Transaction Time** (`[tx_recorded_secs, tx_superseded_secs)`): when the system knew that fact.
//!
//! Enables exact regulatory `AS OF (valid_at, system_at)` time-travel queries without ever
//! mutating or erasing historical system belief states.

use std::collections::BTreeMap;
use std::fmt;

/// Sentinel timestamp representing `+infinity` (`u64::MAX`) for open-ended intervals.
pub const BITEMPORAL_OPEN_END_SECS: u64 = u64::MAX;
/// Default maximum revisions retained across all entities in an in-memory `BitemporalLedger`.
pub const DEFAULT_MAX_BITEMPORAL_REVISIONS: usize = 32_768;

/// Errors returned by `BitemporalLedger`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitemporalError {
    /// Entity ID or actor identifier is empty.
    EmptyIdentifier { field: &'static str },
    /// `valid_from_secs >= valid_to_secs`.
    InvalidValidInterval {
        valid_from_secs: u64,
        valid_to_secs: u64,
    },
    /// System transaction timestamp moved backwards relative to latest recorded revision.
    NonMonotonicTransactionTime {
        provided_tx_secs: u64,
        latest_tx_secs: u64,
    },
    /// Ledger revision capacity exceeded.
    CapacityExceeded { max_revisions: usize },
}

impl fmt::Display for BitemporalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier { field } => {
                write!(f, "bitemporal identifier `{field}` must not be empty")
            }
            Self::InvalidValidInterval {
                valid_from_secs,
                valid_to_secs,
            } => write!(
                f,
                "invalid valid-time interval [{valid_from_secs}, {valid_to_secs})"
            ),
            Self::NonMonotonicTransactionTime {
                provided_tx_secs,
                latest_tx_secs,
            } => write!(
                f,
                "non-monotonic system transaction time {provided_tx_secs} < latest {latest_tx_secs}"
            ),
            Self::CapacityExceeded { max_revisions } => {
                write!(f, "bitemporal ledger capacity exceeded ({max_revisions})")
            }
        }
    }
}

impl std::error::Error for BitemporalError {}

/// Immutable bi-temporal revision row for an entity `V`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitemporalRevision<V> {
    /// Monotonic global revision number starting at `1`.
    pub revision_seq: u64,
    /// Canonical entity identifier.
    pub entity_id: String,
    /// Business validity start (inclusive).
    pub valid_from_secs: u64,
    /// Business validity end (exclusive; `BITEMPORAL_OPEN_END_SECS` if open-ended).
    pub valid_to_secs: u64,
    /// System transaction timestamp when this row became active (inclusive).
    pub tx_recorded_secs: u64,
    /// System transaction timestamp when superseded (`BITEMPORAL_OPEN_END_SECS` if current).
    pub tx_superseded_secs: u64,
    /// Actor or subsystem that recorded this revision.
    pub recorded_by: String,
    /// Stored domain snapshot value.
    pub value: V,
}

impl<V> BitemporalRevision<V> {
    /// Returns `true` when this row matches `AS OF (valid_at_secs, system_at_secs)`.
    #[must_use]
    pub const fn is_visible_as_of(&self, valid_at_secs: u64, system_at_secs: u64) -> bool {
        self.valid_from_secs <= valid_at_secs
            && valid_at_secs < self.valid_to_secs
            && self.tx_recorded_secs <= system_at_secs
            && system_at_secs < self.tx_superseded_secs
    }
}

/// Bounded bi-temporal audit ledger supporting retroactive valid-time amendments without
/// losing prior transaction-time belief history.
#[derive(Debug, Clone)]
pub struct BitemporalLedger<V> {
    max_revisions: usize,
    next_seq: u64,
    latest_tx_secs: u64,
    total_revisions: usize,
    by_entity: BTreeMap<String, Vec<BitemporalRevision<V>>>,
}

impl<V: Clone> BitemporalLedger<V> {
    /// Creates a bounded bi-temporal ledger.
    pub fn new(max_revisions: usize) -> Result<Self, BitemporalError> {
        if max_revisions == 0 {
            return Err(BitemporalError::CapacityExceeded { max_revisions: 0 });
        }
        Ok(Self {
            max_revisions,
            next_seq: 1,
            latest_tx_secs: 0,
            total_revisions: 0,
            by_entity: BTreeMap::new(),
        })
    }

    /// Records a fact valid over `[valid_from_secs, valid_to_secs)` at system time `tx_now_secs`,
    /// automatically splitting/superseding overlapping currently-active valid-time slices!
    pub fn record_fact(
        &mut self,
        entity_id: &str,
        valid_from_secs: u64,
        valid_to_secs: u64,
        tx_now_secs: u64,
        recorded_by: &str,
        value: V,
    ) -> Result<u64, BitemporalError> {
        let id = entity_id.trim();
        if id.is_empty() {
            return Err(BitemporalError::EmptyIdentifier { field: "entity_id" });
        }
        let actor = recorded_by.trim();
        if actor.is_empty() {
            return Err(BitemporalError::EmptyIdentifier {
                field: "recorded_by",
            });
        }
        if valid_from_secs >= valid_to_secs {
            return Err(BitemporalError::InvalidValidInterval {
                valid_from_secs,
                valid_to_secs,
            });
        }
        if tx_now_secs < self.latest_tx_secs {
            return Err(BitemporalError::NonMonotonicTransactionTime {
                provided_tx_secs: tx_now_secs,
                latest_tx_secs: self.latest_tx_secs,
            });
        }
        // Up to 3 new revisions may be appended (prefix remainder + suffix remainder + new fact).
        if self.total_revisions.saturating_add(3) > self.max_revisions {
            return Err(BitemporalError::CapacityExceeded {
                max_revisions: self.max_revisions,
            });
        }

        self.latest_tx_secs = tx_now_secs;
        let timeline = self.by_entity.entry(id.to_owned()).or_default();
        let mut remainder_slices: Vec<(u64, u64, String, V)> = Vec::new();

        for rev in timeline.iter_mut() {
            if rev.tx_superseded_secs == BITEMPORAL_OPEN_END_SECS
                && rev.valid_from_secs < valid_to_secs
                && valid_from_secs < rev.valid_to_secs
            {
                rev.tx_superseded_secs = tx_now_secs;
                if rev.valid_from_secs < valid_from_secs {
                    remainder_slices.push((
                        rev.valid_from_secs,
                        valid_from_secs,
                        rev.recorded_by.clone(),
                        rev.value.clone(),
                    ));
                }
                if valid_to_secs < rev.valid_to_secs {
                    remainder_slices.push((
                        valid_to_secs,
                        rev.valid_to_secs,
                        rev.recorded_by.clone(),
                        rev.value.clone(),
                    ));
                }
            }
        }

        for (rem_from, rem_to, rem_actor, rem_val) in remainder_slices {
            let seq = self.next_seq;
            self.next_seq += 1;
            self.total_revisions += 1;
            timeline.push(BitemporalRevision {
                revision_seq: seq,
                entity_id: id.to_owned(),
                valid_from_secs: rem_from,
                valid_to_secs: rem_to,
                tx_recorded_secs: tx_now_secs,
                tx_superseded_secs: BITEMPORAL_OPEN_END_SECS,
                recorded_by: rem_actor,
                value: rem_val,
            });
        }

        let assigned_seq = self.next_seq;
        self.next_seq += 1;
        self.total_revisions += 1;
        timeline.push(BitemporalRevision {
            revision_seq: assigned_seq,
            entity_id: id.to_owned(),
            valid_from_secs,
            valid_to_secs,
            tx_recorded_secs: tx_now_secs,
            tx_superseded_secs: BITEMPORAL_OPEN_END_SECS,
            recorded_by: actor.to_owned(),
            value,
        });
        Ok(assigned_seq)
    }

    /// Evaluates `SELECT ... FOR VALID_TIME AS OF valid_at FOR SYSTEM_TIME AS OF system_at`.
    #[must_use]
    pub fn query_as_of(
        &self,
        entity_id: &str,
        valid_at_secs: u64,
        system_at_secs: u64,
    ) -> Option<&BitemporalRevision<V>> {
        self.by_entity
            .get(entity_id.trim())?
            .iter()
            .rev()
            .find(|rev| rev.is_visible_as_of(valid_at_secs, system_at_secs))
    }

    /// Returns the full immutable revision history for `entity_id`.
    #[must_use]
    pub fn audit_timeline(&self, entity_id: &str) -> &[BitemporalRevision<V>] {
        self.by_entity
            .get(entity_id.trim())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Total immutable revisions stored across all entities.
    #[must_use]
    pub const fn total_revisions(&self) -> usize {
        self.total_revisions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_retroactive_amendments_across_both_valid_and_system_time() {
        let mut ledger = BitemporalLedger::<i64>::new(128).expect("ledger");

        // At tx=100, contract rate 500 bps is recorded effective from valid=1_000..+inf
        ledger
            .record_fact(
                "contract-42",
                1_000,
                BITEMPORAL_OPEN_END_SECS,
                100,
                "pricing-svc",
                500,
            )
            .expect("initial rate");

        // At tx=200, a retroactive amendment changes rate to 425 bps starting valid=1_500..+inf
        ledger
            .record_fact(
                "contract-42",
                1_500,
                BITEMPORAL_OPEN_END_SECS,
                200,
                "compliance-officer",
                425,
            )
            .expect("retroactive amendment");

        // 1) What did the system believe at tx=150 (before amendment) for valid=1_600? -> 500 bps!
        let before_amendment = ledger
            .query_as_of("contract-42", 1_600, 150)
            .expect("visible at (1600, 150)");
        assert_eq!(before_amendment.value, 500);

        // 2) What does the system believe at tx=250 (after amendment) for valid=1_600? -> 425 bps!
        let after_amendment = ledger
            .query_as_of("contract-42", 1_600, 250)
            .expect("visible at (1600, 250)");
        assert_eq!(after_amendment.value, 425);

        // 3) Preserved prefix slice: at tx=250 for valid=1_200 (before valid=1_500), rate is still 500!
        let preserved_prefix = ledger
            .query_as_of("contract-42", 1_200, 250)
            .expect("visible at (1200, 250)");
        assert_eq!(preserved_prefix.value, 500);
        assert_eq!(ledger.audit_timeline("contract-42").len(), 3);
    }

    #[test]
    fn rejects_invalid_intervals_and_non_monotonic_system_clock() {
        let mut ledger = BitemporalLedger::<&str>::new(16).expect("ledger");
        assert!(matches!(
            ledger.record_fact("e1", 500, 500, 10, "sys", "v1"),
            Err(BitemporalError::InvalidValidInterval { .. })
        ));
        ledger
            .record_fact("e1", 100, 900, 50, "sys", "v1")
            .expect("valid fact");
        assert!(matches!(
            ledger.record_fact("e1", 200, 800, 49, "sys", "v2"),
            Err(BitemporalError::NonMonotonicTransactionTime { .. })
        ));
    }
}
