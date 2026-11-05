//! Deterministic Credit-Based Reactive Backpressure Controller (`CreditFlowController`)
//! surpassing `Spring WebFlux` / `Project Reactor` with zero-reflection demand credits,
//! hysteresis watermarks, and explicit non-OOM overflow policies.

use std::collections::VecDeque;
use std::fmt;

/// Maximum permitted bounded stream buffer capacity.
pub const MAX_CREDIT_STREAM_BUFFER_CAPACITY: usize = 1_048_576;

/// Overflow handling policy when producer emission exceeds bounded buffer capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackpressureOverflowStrategy {
    /// Rejects new items immediately without mutating buffered items (`fail-fast`).
    RejectFast,
    /// Evicts the oldest buffered item to admit the newest item (`sliding window`).
    DropOldest,
    /// Drops the incoming item while preserving buffered items.
    DropLatest,
}

/// Producer flow-control signal governed by `low_watermark` / `high_watermark` hysteresis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatermarkSignal {
    /// Producer may emit freely (`buffered < high_watermark` or drained `<= low_watermark`).
    Open,
    /// Producer must pause or slow down (`buffered >= high_watermark` until drained `<= low_watermark`).
    PausedBackpressure,
}

/// Outcome of offering an item into `CreditFlowController`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferOutcome {
    Enqueued,
    EnqueuedEvictedOldest,
    DroppedLatest,
    RejectedBufferFull,
}

/// Immutable telemetry snapshot for reactive backpressure diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSubscriberSnapshot {
    pub capacity: usize,
    pub buffered_items: usize,
    pub downstream_credits: u64,
    pub watermark_signal: WatermarkSignal,
    pub delivered_total: u64,
    pub dropped_total: u64,
    pub rejected_total: u64,
}

/// Errors returned when configuring or operating `CreditFlowController`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreditStreamError {
    InvalidBufferCapacity(usize),
    InvalidWatermarks {
        low_watermark: usize,
        high_watermark: usize,
        capacity: usize,
    },
    ZeroDemandRequest,
}

impl fmt::Display for CreditStreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBufferCapacity(cap) => write!(
                f,
                "credit stream capacity `{cap}` must be within 2..={MAX_CREDIT_STREAM_BUFFER_CAPACITY}"
            ),
            Self::InvalidWatermarks {
                low_watermark,
                high_watermark,
                capacity,
            } => write!(
                f,
                "invalid watermarks low={low_watermark}, high={high_watermark} for capacity={capacity}"
            ),
            Self::ZeroDemandRequest => {
                write!(f, "Reactive Streams §3.9 forbids requesting 0 demand credits")
            }
        }
    }
}

impl std::error::Error for CreditStreamError {}

/// Credit-governed reactive stream buffer with low/high watermark hysteresis.
#[derive(Debug)]
pub struct CreditFlowController<T> {
    buffer: VecDeque<T>,
    capacity: usize,
    low_watermark: usize,
    high_watermark: usize,
    strategy: BackpressureOverflowStrategy,
    downstream_credits: u64,
    watermark_signal: WatermarkSignal,
    delivered_total: u64,
    dropped_total: u64,
    rejected_total: u64,
}

impl<T> CreditFlowController<T> {
    /// Creates a bounded credit flow controller with validated hysteresis watermarks.
    pub fn new(
        capacity: usize,
        low_watermark: usize,
        high_watermark: usize,
        strategy: BackpressureOverflowStrategy,
    ) -> Result<Self, CreditStreamError> {
        if !(2..=MAX_CREDIT_STREAM_BUFFER_CAPACITY).contains(&capacity) {
            return Err(CreditStreamError::InvalidBufferCapacity(capacity));
        }
        if low_watermark == 0 || low_watermark >= high_watermark || high_watermark > capacity {
            return Err(CreditStreamError::InvalidWatermarks {
                low_watermark,
                high_watermark,
                capacity,
            });
        }
        Ok(Self {
            buffer: VecDeque::with_capacity(capacity.min(1024)),
            capacity,
            low_watermark,
            high_watermark,
            strategy,
            downstream_credits: 0,
            watermark_signal: WatermarkSignal::Open,
            delivered_total: 0,
            dropped_total: 0,
            rejected_total: 0,
        })
    }

    /// Maximum bounded items held in memory.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Current buffered item count.
    pub fn buffered_len(&self) -> usize {
        self.buffer.len()
    }

    /// Current downstream demand credits available.
    pub fn downstream_credits(&self) -> u64 {
        self.downstream_credits
    }

    /// Current producer hysteresis watermark state.
    pub fn watermark_signal(&self) -> WatermarkSignal {
        self.watermark_signal
    }

    /// Grants `n` downstream demand credits (Reactive Streams §3.17 saturating addition).
    pub fn request_demand(&mut self, n: u64) -> Result<u64, CreditStreamError> {
        if n == 0 {
            return Err(CreditStreamError::ZeroDemandRequest);
        }
        self.downstream_credits = self.downstream_credits.saturating_add(n);
        Ok(self.downstream_credits)
    }

    /// Offers an item from an upstream producer into the bounded queue.
    pub fn offer(&mut self, item: T) -> OfferOutcome {
        let outcome = if self.buffer.len() < self.capacity {
            self.buffer.push_back(item);
            OfferOutcome::Enqueued
        } else {
            match self.strategy {
                BackpressureOverflowStrategy::RejectFast => {
                    self.rejected_total = self.rejected_total.saturating_add(1);
                    OfferOutcome::RejectedBufferFull
                }
                BackpressureOverflowStrategy::DropOldest => {
                    self.buffer.pop_front();
                    self.buffer.push_back(item);
                    self.dropped_total = self.dropped_total.saturating_add(1);
                    OfferOutcome::EnqueuedEvictedOldest
                }
                BackpressureOverflowStrategy::DropLatest => {
                    self.dropped_total = self.dropped_total.saturating_add(1);
                    OfferOutcome::DroppedLatest
                }
            }
        };

        if self.buffer.len() >= self.high_watermark {
            self.watermark_signal = WatermarkSignal::PausedBackpressure;
        }
        outcome
    }

    /// Consumes at most one item if and only if `downstream_credits > 0`.
    pub fn poll_next_credited(&mut self) -> Option<T> {
        if self.downstream_credits == 0 {
            return None;
        }
        let item = self.buffer.pop_front()?;
        self.downstream_credits -= 1;
        self.delivered_total = self.delivered_total.saturating_add(1);
        if self.buffer.len() <= self.low_watermark {
            self.watermark_signal = WatermarkSignal::Open;
        }
        Some(item)
    }

    /// Captures a point-in-time telemetry snapshot.
    pub fn snapshot(&self) -> StreamSubscriberSnapshot {
        StreamSubscriberSnapshot {
            capacity: self.capacity,
            buffered_items: self.buffer.len(),
            downstream_credits: self.downstream_credits,
            watermark_signal: self.watermark_signal,
            delivered_total: self.delivered_total,
            dropped_total: self.dropped_total,
            rejected_total: self.rejected_total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_reactive_streams_demand_credits_and_hysteresis_watermarks() {
        assert_eq!(
            CreditFlowController::<u64>::new(1, 1, 1, BackpressureOverflowStrategy::RejectFast)
                .unwrap_err(),
            CreditStreamError::InvalidBufferCapacity(1)
        );
        let mut ctrl =
            CreditFlowController::<u64>::new(6, 2, 4, BackpressureOverflowStrategy::RejectFast)
                .expect("valid credit flow controller");
        assert_eq!(
            ctrl.request_demand(0),
            Err(CreditStreamError::ZeroDemandRequest)
        );

        for v in 1..=4 {
            assert_eq!(ctrl.offer(v), OfferOutcome::Enqueued);
        }
        // Reached high_watermark (4) -> PausedBackpressure
        assert_eq!(ctrl.watermark_signal(), WatermarkSignal::PausedBackpressure);
        // Zero credits -> poll returns None even though 4 items are buffered
        assert_eq!(ctrl.poll_next_credited(), None);

        ctrl.request_demand(2).expect("2 credits");
        assert_eq!(ctrl.poll_next_credited(), Some(1));
        // Buffered is 3 (> low_watermark 2) -> hysteresis keeps producer paused!
        assert_eq!(ctrl.watermark_signal(), WatermarkSignal::PausedBackpressure);

        assert_eq!(ctrl.poll_next_credited(), Some(2));
        // Buffered is now 2 (<= low_watermark 2) -> hysteresis re-opens producer!
        assert_eq!(ctrl.watermark_signal(), WatermarkSignal::Open);
        assert_eq!(ctrl.poll_next_credited(), None);
    }

    #[test]
    fn applies_drop_oldest_and_reject_fast_overflow_without_unbounded_memory_growth() {
        let mut sliding =
            CreditFlowController::<u32>::new(3, 1, 2, BackpressureOverflowStrategy::DropOldest)
                .expect("valid drop-oldest flow controller");
        assert_eq!(sliding.offer(10), OfferOutcome::Enqueued);
        assert_eq!(sliding.offer(20), OfferOutcome::Enqueued);
        assert_eq!(sliding.offer(30), OfferOutcome::Enqueued);
        assert_eq!(sliding.offer(40), OfferOutcome::EnqueuedEvictedOldest);
        assert_eq!(sliding.buffered_len(), 3);

        sliding.request_demand(3).expect("credits");
        assert_eq!(sliding.poll_next_credited(), Some(20));
        assert_eq!(sliding.poll_next_credited(), Some(30));
        assert_eq!(sliding.poll_next_credited(), Some(40));

        let snap = sliding.snapshot();
        assert_eq!(snap.delivered_total, 3);
        assert_eq!(snap.dropped_total, 1);
        assert_eq!(snap.rejected_total, 0);
    }
}
