//! High-throughput micro-batching & bounded-memory write coalescer (`linda_core::write_batcher`).
//!
//! Amortizes disk `fsync`, network round-trips, and SQL `INSERT` overhead by coalescing
//! individual writes into bounded batches triggered by:
//! 1. `max_batch_items`,
//! 2. `max_batch_bytes`, or
//! 3. `max_linger_ms` deadline,
//!
//! while enforcing strict queue backpressure (`max_queued_items`) to prevent OOM under load spikes.

use crate::architecture::DomainError;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Reason a [`ReadyBatch`] was sealed and emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlushReason {
    MaxItemsReached,
    MaxBytesReached,
    LingerDeadlineElapsed,
    ExplicitFlush,
}

/// Configuration bounds for [`WriteBatcher`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatcherConfig {
    pub max_batch_items: usize,
    pub max_batch_bytes: usize,
    pub max_linger_ms: u64,
    pub max_queued_items: usize,
}

impl Default for BatcherConfig {
    fn default() -> Self {
        Self {
            max_batch_items: 256,
            max_batch_bytes: 262_144, // 256 KiB
            max_linger_ms: 10,
            max_queued_items: 8_192,
        }
    }
}

/// Sealed micro-batch ready for bulk SQL / broker persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyBatch<T> {
    pub batch_seq: u64,
    pub items: Vec<T>,
    pub total_bytes: usize,
    pub reason: FlushReason,
}

/// Telemetry counters for [`WriteBatcher`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatcherMetricsSnapshot {
    pub queued_items: usize,
    pub batches_flushed: u64,
    pub items_coalesced: u64,
    pub backpressure_rejections: u64,
}

/// Clean Architecture port for bulk micro-batch persistence adapters.
pub trait BatchSinkPort<T>: Send + Sync {
    fn flush_batch(&self, batch: ReadyBatch<T>) -> Result<usize, DomainError>;
}

struct QueuedEntry<T> {
    item: T,
    byte_size: usize,
    enqueued_at_ms: u64,
}

struct BatcherInner<T> {
    queue: VecDeque<QueuedEntry<T>>,
    queued_bytes: usize,
    next_batch_seq: u64,
    batches_flushed: u64,
    items_coalesced: u64,
    backpressure_rejections: u64,
}

impl<T> BatcherInner<T> {
    fn drain_one_batch(&mut self, max_items: usize, reason: FlushReason) -> Option<ReadyBatch<T>> {
        if self.queue.is_empty() {
            return None;
        }
        let take_n = self.queue.len().min(max_items);
        let mut items = Vec::with_capacity(take_n);
        let mut batch_bytes = 0usize;
        for _ in 0..take_n {
            if let Some(entry) = self.queue.pop_front() {
                batch_bytes = batch_bytes.saturating_add(entry.byte_size);
                self.queued_bytes = self.queued_bytes.saturating_sub(entry.byte_size);
                items.push(entry.item);
            }
        }
        let seq = self.next_batch_seq;
        self.next_batch_seq += 1;
        self.batches_flushed += 1;
        self.items_coalesced += items.len() as u64;
        Some(ReadyBatch {
            batch_seq: seq,
            items,
            total_bytes: batch_bytes,
            reason,
        })
    }
}

/// Thread-safe bounded micro-batching write coalescer.
pub struct WriteBatcher<T> {
    config: BatcherConfig,
    inner: Mutex<BatcherInner<T>>,
}

impl<T> WriteBatcher<T> {
    pub fn new(config: BatcherConfig) -> Result<Self, DomainError> {
        if config.max_batch_items == 0
            || config.max_batch_bytes == 0
            || config.max_queued_items < config.max_batch_items
        {
            return Err(DomainError::validation(
                "batcher.invalid_config",
                "max_batch_items >= 1, max_batch_bytes >= 1, and max_queued_items >= max_batch_items required",
            ));
        }
        Ok(Self {
            config,
            inner: Mutex::new(BatcherInner {
                queue: VecDeque::new(),
                queued_bytes: 0,
                next_batch_seq: 1,
                batches_flushed: 0,
                items_coalesced: 0,
                backpressure_rejections: 0,
            }),
        })
    }

    /// Enqueues an item (`byte_size >= 1`), immediately returning `Some(ReadyBatch)` if size/count
    /// thresholds are reached, or rejecting with `DomainError::rate_limited` when queue is full.
    pub fn enqueue(
        &self,
        item: T,
        byte_size: usize,
        now_ms: u64,
    ) -> Result<Option<ReadyBatch<T>>, DomainError> {
        let sz = byte_size.max(1);
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.queue.len() >= self.config.max_queued_items {
            guard.backpressure_rejections += 1;
            return Err(DomainError::rate_limited(format!(
                "WriteBatcher queue full ({}/{})",
                guard.queue.len(),
                self.config.max_queued_items
            )));
        }
        guard.queued_bytes = guard.queued_bytes.saturating_add(sz);
        guard.queue.push_back(QueuedEntry {
            item,
            byte_size: sz,
            enqueued_at_ms: now_ms,
        });

        if guard.queue.len() >= self.config.max_batch_items {
            return Ok(
                guard.drain_one_batch(self.config.max_batch_items, FlushReason::MaxItemsReached)
            );
        }
        if guard.queued_bytes >= self.config.max_batch_bytes {
            return Ok(
                guard.drain_one_batch(self.config.max_batch_items, FlushReason::MaxBytesReached)
            );
        }
        Ok(None)
    }

    /// Stages an item into the bounded buffer without auto-draining (for background flush loops),
    /// rejecting with [`DomainError::rate_limited`] when `queued >= max_queued_items`.
    pub fn try_stage(&self, item: T, byte_size: usize, now_ms: u64) -> Result<(), DomainError> {
        let sz = byte_size.max(1);
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.queue.len() >= self.config.max_queued_items {
            guard.backpressure_rejections += 1;
            return Err(DomainError::rate_limited(format!(
                "WriteBatcher staging buffer full ({}/{})",
                guard.queue.len(),
                self.config.max_queued_items
            )));
        }
        guard.queued_bytes = guard.queued_bytes.saturating_add(sz);
        guard.queue.push_back(QueuedEntry {
            item,
            byte_size: sz,
            enqueued_at_ms: now_ms,
        });
        Ok(())
    }

    /// Drains a [`ReadyBatch`] if the oldest buffered item has waited `>= max_linger_ms`.
    pub fn poll_linger_expired(&self, now_ms: u64) -> Option<ReadyBatch<T>> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let expired = guard.queue.front().is_some_and(|oldest| {
            now_ms.saturating_sub(oldest.enqueued_at_ms) >= self.config.max_linger_ms
        });
        if expired {
            guard.drain_one_batch(
                self.config.max_batch_items,
                FlushReason::LingerDeadlineElapsed,
            )
        } else {
            None
        }
    }

    /// Forces an immediate flush of up to `max_batch_items` buffered items (e.g. graceful shutdown).
    pub fn force_flush(&self) -> Option<ReadyBatch<T>> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.drain_one_batch(self.config.max_batch_items, FlushReason::ExplicitFlush)
    }

    #[must_use]
    pub fn metrics(&self) -> BatcherMetricsSnapshot {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        BatcherMetricsSnapshot {
            queued_items: guard.queue.len(),
            batches_flushed: guard.batches_flushed,
            items_coalesced: guard.items_coalesced,
            backpressure_rejections: guard.backpressure_rejections,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_batcher_flushes_on_item_count_byte_threshold_and_linger_deadline() {
        let batcher = WriteBatcher::new(BatcherConfig {
            max_batch_items: 3,
            max_batch_bytes: 1_000,
            max_linger_ms: 25,
            max_queued_items: 16,
        })
        .expect("valid batcher");

        // 1. Flush by item count (3 items)
        assert!(batcher.enqueue("row-1", 100, 1_000).unwrap().is_none());
        assert!(batcher.enqueue("row-2", 100, 1_001).unwrap().is_none());
        let b1 = batcher
            .enqueue("row-3", 100, 1_002)
            .unwrap()
            .expect("3rd item triggers MaxItemsReached");
        assert_eq!(b1.reason, FlushReason::MaxItemsReached);
        assert_eq!(b1.items, vec!["row-1", "row-2", "row-3"]);

        // 2. Flush by byte budget (>= 1_000 bytes with just 2 items)
        assert!(batcher.enqueue("big-1", 600, 2_000).unwrap().is_none());
        let b2 = batcher
            .enqueue("big-2", 500, 2_001)
            .unwrap()
            .expect("1100 bytes triggers MaxBytesReached");
        assert_eq!(b2.reason, FlushReason::MaxBytesReached);
        assert_eq!(b2.total_bytes, 1_100);

        // 3. Flush by linger deadline (25ms)
        assert!(batcher.enqueue("tail-1", 80, 3_000).unwrap().is_none());
        assert!(batcher.poll_linger_expired(3_010).is_none());
        let b3 = batcher
            .poll_linger_expired(3_025)
            .expect("linger deadline reached");
        assert_eq!(b3.reason, FlushReason::LingerDeadlineElapsed);
        assert_eq!(b3.items, vec!["tail-1"]);
    }

    #[test]
    fn write_batcher_enforces_bounded_queue_backpressure_and_tracks_coalesced_metrics() {
        let batcher = WriteBatcher::new(BatcherConfig {
            max_batch_items: 2,
            max_batch_bytes: 4_096,
            max_linger_ms: 50,
            max_queued_items: 3,
        })
        .expect("valid batcher");

        assert!(batcher.enqueue(10u32, 32, 100).unwrap().is_none());
        let flushed = batcher.force_flush().expect("explicit flush");
        assert_eq!(flushed.reason, FlushReason::ExplicitFlush);
        assert_eq!(flushed.items, vec![10u32]);

        // Stage 3 items for background worker: 4th must hit strict bounded-queue backpressure!
        batcher.try_stage(1, 32, 200).unwrap();
        batcher.try_stage(2, 32, 201).unwrap();
        batcher.try_stage(3, 32, 202).unwrap();
        assert!(batcher.try_stage(4, 32, 203).is_err());
        assert_eq!(batcher.metrics().backpressure_rejections, 1);

        let drained = batcher.force_flush().expect("drain batch of 2");
        assert_eq!(drained.items, vec![1, 2]);
        assert_eq!(batcher.metrics().queued_items, 1);
    }
}
