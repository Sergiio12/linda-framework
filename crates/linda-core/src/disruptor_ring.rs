//! LMAX Disruptor-Style **Bounded Power-of-Two MPMC Sequence Ring Buffer**
//! (`linda_core::disruptor_ring`).
//!
//! Pre-allocated power-of-two ring buffer eliminating per-message heap link allocations
//! with selectable overflow policy (`RejectBackpressure` vs `DropOldestTelemetry`) and
//! amortized batch draining (`try_drain_batch`).

use crate::architecture::DomainError;
use std::sync::Mutex;

/// Overflow discipline when the bounded ring reaches `capacity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingOverflowStrategy {
    RejectBackpressure,
    DropOldestTelemetry,
}

/// Telemetry snapshot for [`BoundedMpmcRing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingMetricsSnapshot {
    pub capacity: usize,
    pub len: usize,
    pub high_watermark: usize,
    pub published_seq: u64,
    pub rejected_or_dropped: u64,
}

/// Clean Architecture port for bounded high-throughput intra-process event rings.
pub trait RingChannelPort<T>: Send + Sync {
    fn try_publish(&self, item: T) -> Result<u64, DomainError>;
    fn try_drain_batch(&self, max_items: usize) -> Vec<T>;
}

struct RingInner<T> {
    slots: Vec<Option<T>>,
    read_cursor: u64,
    write_cursor: u64,
    len: usize,
    high_watermark: usize,
    rejected_or_dropped: u64,
}

/// Pre-allocated power-of-two (`8..=65536`) sequence-indexed MPMC ring buffer.
pub struct BoundedMpmcRing<T> {
    capacity: usize,
    slot_mask: usize,
    strategy: RingOverflowStrategy,
    inner: Mutex<RingInner<T>>,
}

impl<T> BoundedMpmcRing<T> {
    pub fn new(capacity: usize, strategy: RingOverflowStrategy) -> Result<Self, DomainError> {
        if !(8..=65_536).contains(&capacity) || !capacity.is_power_of_two() {
            return Err(DomainError::validation(
                "ring.invalid_capacity",
                "BoundedMpmcRing capacity must be a power of two in 8..=65536",
            ));
        }
        let mut slots = Vec::with_capacity(capacity);
        for _ in 0..capacity {
            slots.push(None);
        }
        Ok(Self {
            capacity,
            slot_mask: capacity - 1,
            strategy,
            inner: Mutex::new(RingInner {
                slots,
                read_cursor: 0,
                write_cursor: 0,
                len: 0,
                high_watermark: 0,
                rejected_or_dropped: 0,
            }),
        })
    }

    pub fn try_publish(&self, item: T) -> Result<u64, DomainError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.len == self.capacity {
            match self.strategy {
                RingOverflowStrategy::RejectBackpressure => {
                    guard.rejected_or_dropped += 1;
                    return Err(DomainError::rate_limited(
                        "BoundedMpmcRing full; upstream backpressure engaged",
                    ));
                }
                RingOverflowStrategy::DropOldestTelemetry => {
                    let old_idx = (guard.read_cursor as usize) & self.slot_mask;
                    guard.slots[old_idx] = None;
                    guard.read_cursor += 1;
                    guard.len -= 1;
                    guard.rejected_or_dropped += 1;
                }
            }
        }
        let write_idx = (guard.write_cursor as usize) & self.slot_mask;
        guard.slots[write_idx] = Some(item);
        guard.write_cursor += 1;
        guard.len += 1;
        if guard.len > guard.high_watermark {
            guard.high_watermark = guard.len;
        }
        Ok(guard.write_cursor)
    }

    #[must_use]
    pub fn try_drain_batch(&self, max_items: usize) -> Vec<T> {
        if max_items == 0 {
            return Vec::new();
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let to_take = guard.len.min(max_items);
        let mut out = Vec::with_capacity(to_take);
        for _ in 0..to_take {
            let idx = (guard.read_cursor as usize) & self.slot_mask;
            guard.read_cursor += 1;
            guard.len -= 1;
            if let Some(val) = guard.slots[idx].take() {
                out.push(val);
            }
        }
        out
    }

    #[must_use]
    pub fn metrics(&self) -> RingMetricsSnapshot {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        RingMetricsSnapshot {
            capacity: self.capacity,
            len: guard.len,
            high_watermark: guard.high_watermark,
            published_seq: guard.write_cursor,
            rejected_or_dropped: guard.rejected_or_dropped,
        }
    }
}

impl<T: Send + Sync> RingChannelPort<T> for BoundedMpmcRing<T> {
    fn try_publish(&self, item: T) -> Result<u64, DomainError> {
        Self::try_publish(self, item)
    }

    fn try_drain_batch(&self, max_items: usize) -> Vec<T> {
        Self::try_drain_batch(self, max_items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_enforces_backpressure_and_preserves_fifo_sequence_across_wraparound() {
        let ring = BoundedMpmcRing::new(8, RingOverflowStrategy::RejectBackpressure)
            .expect("valid power-of-two ring");
        for i in 0..8u32 {
            assert_eq!(ring.try_publish(i).unwrap(), u64::from(i) + 1);
        }
        assert!(ring.try_publish(99).is_err());

        let first_half = ring.try_drain_batch(5);
        assert_eq!(first_half, vec![0, 1, 2, 3, 4]);

        for i in 8..13u32 {
            ring.try_publish(i).unwrap();
        }
        let rest = ring.try_drain_batch(16);
        assert_eq!(rest, vec![5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(ring.metrics().high_watermark, 8);
        assert_eq!(ring.metrics().rejected_or_dropped, 1);
    }

    #[test]
    fn ring_buffer_drop_oldest_mode_evicts_stale_telemetry_and_validates_power_of_two() {
        let ring = BoundedMpmcRing::new(8, RingOverflowStrategy::DropOldestTelemetry).unwrap();
        for i in 1..=11u32 {
            ring.try_publish(i).unwrap();
        }
        let drained = ring.try_drain_batch(16);
        assert_eq!(drained, vec![4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(ring.metrics().rejected_or_dropped, 3);
        assert!(BoundedMpmcRing::<u8>::new(10, RingOverflowStrategy::RejectBackpressure).is_err());
    }
}
