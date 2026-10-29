//! Chandy & Lamport (TOCS 1985) Asynchronous Distributed Global Snapshot & Stream Barrier Aligner.
//!
//! Captures causally consistent global state cuts across $K$ upstream channels without pausing
//! normal message processing, buffering in-flight pre-marker channel events until all $K$ barriers arrive.

use crate::architecture::DomainError;
use crate::webhook::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

/// Captured pre-marker message in transit on an open upstream channel during an active cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InFlightChannelRecord {
    pub channel_id: String,
    pub payload: Vec<u8>,
}

/// Finalized Chandy-Lamport consistent global cut receipt with cryptographic `SHA-256` digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalSnapshotReceipt {
    pub epoch: u64,
    pub local_state_bytes: Vec<u8>,
    pub in_flight_messages: Vec<InFlightChannelRecord>,
    pub cut_digest_sha256_hex: String,
}

struct ActiveCut {
    local_state_bytes: Vec<u8>,
    closed_channels: BTreeSet<String>,
    in_flight_messages: Vec<InFlightChannelRecord>,
}

struct CoordinatorInner {
    active_cuts: BTreeMap<u64, ActiveCut>,
    completed_cuts: BTreeMap<u64, GlobalSnapshotReceipt>,
}

/// Thread-safe Chandy-Lamport distributed snapshot cut & stream barrier coordinator.
pub struct SnapshotCutCoordinator {
    channels: BTreeSet<String>,
    inner: Mutex<CoordinatorInner>,
}

impl SnapshotCutCoordinator {
    pub fn new(upstream_channels: &[String]) -> Result<Self, DomainError> {
        let mut set = BTreeSet::new();
        for ch in upstream_channels {
            let trimmed = ch.trim();
            if trimmed.is_empty() {
                return Err(DomainError::validation(
                    "snapshot_cut.channel",
                    "Upstream channel identifier cannot be empty",
                ));
            }
            set.insert(trimmed.to_owned());
        }
        if set.is_empty() || set.len() > 1_024 {
            return Err(DomainError::validation(
                "snapshot_cut.channels",
                "SnapshotCutCoordinator requires 1..=1024 unique upstream channels",
            ));
        }
        Ok(Self {
            channels: set,
            inner: Mutex::new(CoordinatorInner {
                active_cuts: BTreeMap::new(),
                completed_cuts: BTreeMap::new(),
            }),
        })
    }

    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    /// Initiates cut `epoch` locally (before any upstream marker has arrived), opening recording on all $K$ channels.
    pub fn initiate_cut(&self, epoch: u64, local_state: Vec<u8>) -> Result<(), DomainError> {
        if epoch == 0 {
            return Err(DomainError::validation(
                "snapshot_cut.epoch",
                "Snapshot epoch must be >= 1",
            ));
        }
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.active_cuts.contains_key(&epoch) || guard.completed_cuts.contains_key(&epoch) {
            return Err(DomainError::conflict(
                "snapshot_cut.epoch",
                format!("Snapshot cut epoch {epoch} already exists"),
            ));
        }
        guard.active_cuts.insert(
            epoch,
            ActiveCut {
                local_state_bytes: local_state,
                closed_channels: BTreeSet::new(),
                in_flight_messages: Vec::new(),
            },
        );
        Ok(())
    }

    /// Processes Chandy-Lamport `Marker(epoch)` arriving on `channel_id`.
    /// Returns `Some(GlobalSnapshotReceipt)` once all $K$ upstream channels have delivered their marker.
    pub fn on_marker_received(
        &self,
        epoch: u64,
        channel_id: &str,
        local_state_if_first: &[u8],
    ) -> Result<Option<GlobalSnapshotReceipt>, DomainError> {
        if epoch == 0 {
            return Err(DomainError::validation(
                "snapshot_cut.epoch",
                "Snapshot epoch must be >= 1",
            ));
        }
        let ch = channel_id.trim();
        if !self.channels.contains(ch) {
            return Err(DomainError::not_found(
                "snapshot_cut.channel",
                ch.to_owned(),
            ));
        }

        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(done) = guard.completed_cuts.get(&epoch) {
            return Ok(Some(done.clone()));
        }

        let cut = guard.active_cuts.entry(epoch).or_insert_with(|| ActiveCut {
            local_state_bytes: local_state_if_first.to_vec(),
            closed_channels: BTreeSet::new(),
            in_flight_messages: Vec::new(),
        });
        cut.closed_channels.insert(ch.to_owned());

        if cut.closed_channels.len() < self.channels.len() {
            return Ok(None);
        }

        let finished = guard
            .active_cuts
            .remove(&epoch)
            .expect("active cut present");
        let digest = compute_cut_sha256_hex(
            epoch,
            &finished.local_state_bytes,
            &finished.in_flight_messages,
        );
        let receipt = GlobalSnapshotReceipt {
            epoch,
            local_state_bytes: finished.local_state_bytes,
            in_flight_messages: finished.in_flight_messages,
            cut_digest_sha256_hex: digest,
        };
        if guard.completed_cuts.len() >= 256 {
            if let Some(oldest) = guard.completed_cuts.keys().next().copied() {
                guard.completed_cuts.remove(&oldest);
            }
        }
        guard.completed_cuts.insert(epoch, receipt.clone());
        Ok(Some(receipt))
    }

    /// Buffers an in-flight pre-marker message on `channel_id` if `epoch` is currently active and `channel_id` is open.
    pub fn record_in_flight_message(
        &self,
        epoch: u64,
        channel_id: &str,
        payload: Vec<u8>,
    ) -> Result<bool, DomainError> {
        if epoch == 0 {
            return Err(DomainError::validation(
                "snapshot_cut.epoch",
                "Snapshot epoch must be >= 1",
            ));
        }
        let ch = channel_id.trim();
        if !self.channels.contains(ch) {
            return Err(DomainError::not_found(
                "snapshot_cut.channel",
                ch.to_owned(),
            ));
        }
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(cut) = guard.active_cuts.get_mut(&epoch) else {
            return Ok(false);
        };
        if cut.closed_channels.contains(ch) {
            return Ok(false);
        }
        cut.in_flight_messages.push(InFlightChannelRecord {
            channel_id: ch.to_owned(),
            payload,
        });
        Ok(true)
    }

    pub fn completed_receipt(&self, epoch: u64) -> Option<GlobalSnapshotReceipt> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .completed_cuts
            .get(&epoch)
            .cloned()
    }
}

fn compute_cut_sha256_hex(
    epoch: u64,
    local_state: &[u8],
    in_flight: &[InFlightChannelRecord],
) -> String {
    let mut canonical = Vec::with_capacity(64 + local_state.len());
    canonical.extend_from_slice(b"chandy-lamport-v1|");
    canonical.extend_from_slice(&epoch.to_be_bytes());
    canonical.extend_from_slice(&(local_state.len() as u64).to_be_bytes());
    canonical.extend_from_slice(local_state);
    canonical.extend_from_slice(&(in_flight.len() as u64).to_be_bytes());
    for rec in in_flight {
        canonical.extend_from_slice(&(rec.channel_id.len() as u32).to_be_bytes());
        canonical.extend_from_slice(rec.channel_id.as_bytes());
        canonical.extend_from_slice(&(rec.payload.len() as u64).to_be_bytes());
        canonical.extend_from_slice(&rec.payload);
    }
    let digest = sha256(&canonical);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chandy_lamport_records_pre_marker_channel_flight_and_seals_consistent_cut() {
        let channels = vec![
            "ch-ingress-0".to_owned(),
            "ch-ingress-1".to_owned(),
            "ch-ingress-2".to_owned(),
        ];
        let coord = SnapshotCutCoordinator::new(&channels).expect("3-channel coordinator");
        assert_eq!(coord.channel_count(), 3);

        // First marker arrives on ch-ingress-0 -> captures local state, closes ch-ingress-0, opens recording on ch-1 & ch-2
        assert!(coord
            .on_marker_received(42, "ch-ingress-0", b"ledger_balance=9500")
            .expect("marker ch-0")
            .is_none());

        // Message on already-closed ch-ingress-0 is post-marker -> NOT recorded in cut 42
        assert!(!coord
            .record_in_flight_message(42, "ch-ingress-0", b"post-cut-tx".to_vec())
            .expect("closed channel ignored"));

        // Message on still-open ch-ingress-1 IS pre-marker -> recorded in cut 42!
        assert!(coord
            .record_in_flight_message(42, "ch-ingress-1", b"in-flight-transfer:500".to_vec())
            .expect("open channel buffered"));

        // Marker on ch-ingress-1 closes ch-1, still waiting on ch-2
        assert!(coord
            .on_marker_received(42, "ch-ingress-1", b"ignored-subsequent-state")
            .expect("marker ch-1")
            .is_none());

        // Final marker on ch-ingress-2 completes the cut!
        let receipt = coord
            .on_marker_received(42, "ch-ingress-2", b"ignored")
            .expect("marker ch-2")
            .expect("completed Chandy-Lamport cut 42");
        assert_eq!(receipt.epoch, 42);
        assert_eq!(receipt.local_state_bytes, b"ledger_balance=9500");
        assert_eq!(receipt.in_flight_messages.len(), 1);
        assert_eq!(receipt.in_flight_messages[0].channel_id, "ch-ingress-1");
        assert_eq!(receipt.cut_digest_sha256_hex.len(), 64);
        assert_eq!(coord.completed_receipt(42), Some(receipt));
    }

    #[test]
    fn snapshot_coordinator_validates_channels_epochs_and_unknown_channel_ids() {
        assert!(SnapshotCutCoordinator::new(&[]).is_err());
        let coord = SnapshotCutCoordinator::new(&["ch-a".to_owned(), "ch-b".to_owned()])
            .expect("2-channel coordinator");
        assert!(coord.initiate_cut(0, b"bad".to_vec()).is_err());
        coord
            .initiate_cut(10, b"state-v10".to_vec())
            .expect("initiate cut 10");
        assert!(coord.on_marker_received(10, "unknown-ch", b"").is_err());
    }
}
