//! Dean & Barroso ("The Tail at Scale") **Tail-Latency Hedged Requests**,
//! Streaming P50/P95/P99 Histogram & Retry-Storm Budget Guard (`linda_core::hedged_request`).
//!
//! Cuts P99 latency across sharded replicas by dispatching a speculative secondary read
//! once a request exceeds the live `P95` latency, strictly capped by a hedge token budget
//! (`max_hedge_ratio_bps`) so cascading retry storms are mathematically impossible.

use crate::architecture::DomainError;
use std::collections::VecDeque;
use std::sync::Mutex;

const BPS_ONE_TOKEN: u64 = 10_000;
const MAX_BURST_TOKENS_BPS: u64 = 8 * BPS_ONE_TOKEN;
const WINDOW_CAPACITY: usize = 512;

/// Decision returned when evaluating whether to fire a speculative hedged replica request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TailHedgeDecision {
    pub hedge_delay_ms: u64,
    pub p95_ms: u64,
    pub p99_ms: u64,
    pub budget_permitted: bool,
}

/// Clean Architecture port for tail-latency hedging & percentile observation.
pub trait TailLatencyHedgePort: Send + Sync {
    fn record_primary_latency(&self, latency_ms: u64);
    fn plan_hedge_attempt(&self) -> TailHedgeDecision;
}

struct HedgerState {
    samples_ms: VecDeque<u64>,
    tokens_bps: u64,
}

/// Thread-safe P50/P95/P99 sliding window + token-bucket hedge budget coordinator.
pub struct TailLatencyHedger {
    max_hedge_ratio_bps: u16,
    min_delay_ms: u64,
    max_delay_ms: u64,
    state: Mutex<HedgerState>,
}

impl TailLatencyHedger {
    /// Creates a hedger where `max_hedge_ratio_bps` is in `100..=2500` (`1%..=25%` max extra load)
    /// and `1 <= min_delay_ms <= max_delay_ms`.
    pub fn new(
        max_hedge_ratio_bps: u16,
        min_delay_ms: u64,
        max_delay_ms: u64,
    ) -> Result<Self, DomainError> {
        if !(100..=2_500).contains(&max_hedge_ratio_bps)
            || min_delay_ms == 0
            || max_delay_ms < min_delay_ms
        {
            return Err(DomainError::validation(
                "hedge.invalid_policy",
                "max_hedge_ratio_bps in 100..=2500 and 1 <= min_delay_ms <= max_delay_ms required",
            ));
        }
        Ok(Self {
            max_hedge_ratio_bps,
            min_delay_ms,
            max_delay_ms,
            state: Mutex::new(HedgerState {
                samples_ms: VecDeque::with_capacity(WINDOW_CAPACITY),
                tokens_bps: 4 * BPS_ONE_TOKEN,
            }),
        })
    }

    pub fn observe_latency_ms(&self, latency_ms: u64) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.samples_ms.len() >= WINDOW_CAPACITY {
            guard.samples_ms.pop_front();
        }
        guard.samples_ms.push_back(latency_ms);
        guard.tokens_bps =
            (guard.tokens_bps + u64::from(self.max_hedge_ratio_bps)).min(MAX_BURST_TOKENS_BPS);
    }

    #[must_use]
    pub fn evaluate_hedge(&self) -> TailHedgeDecision {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (p95_ms, p99_ms) = if guard.samples_ms.is_empty() {
            (self.min_delay_ms, self.max_delay_ms)
        } else {
            let mut sorted: Vec<u64> = guard.samples_ms.iter().copied().collect();
            sorted.sort_unstable();
            let n = sorted.len();
            let idx95 = ((n * 95).saturating_sub(1)) / 100;
            let idx99 = ((n * 99).saturating_sub(1)) / 100;
            (sorted[idx95], sorted[idx99])
        };

        let hedge_delay_ms = p95_ms.clamp(self.min_delay_ms, self.max_delay_ms);
        let budget_permitted = if guard.tokens_bps >= BPS_ONE_TOKEN {
            guard.tokens_bps -= BPS_ONE_TOKEN;
            true
        } else {
            false
        };

        TailHedgeDecision {
            hedge_delay_ms,
            p95_ms,
            p99_ms,
            budget_permitted,
        }
    }

    #[must_use]
    pub fn min_delay_ms(&self) -> u64 {
        self.min_delay_ms
    }
}

impl TailLatencyHedgePort for TailLatencyHedger {
    fn record_primary_latency(&self, latency_ms: u64) {
        self.observe_latency_ms(latency_ms);
    }

    fn plan_hedge_attempt(&self) -> TailHedgeDecision {
        self.evaluate_hedge()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hedger_tracks_p95_p99_percentiles_and_adapts_speculative_hedge_delay() {
        let hedger = TailLatencyHedger::new(1_000, 5, 500).expect("10% hedge budget");
        for _ in 0..90 {
            hedger.observe_latency_ms(12);
        }
        for _ in 0..7 {
            hedger.observe_latency_ms(45);
        }
        for _ in 0..3 {
            hedger.observe_latency_ms(180);
        }
        let dec = hedger.evaluate_hedge();
        assert!(dec.p95_ms >= 40 && dec.p95_ms <= 60, "p95={}", dec.p95_ms);
        assert!(dec.p99_ms >= 150, "p99={}", dec.p99_ms);
        assert_eq!(dec.hedge_delay_ms, dec.p95_ms);
        assert!(dec.budget_permitted);
    }

    #[test]
    fn hedge_token_budget_throttles_speculative_retries_under_sustained_tail_storm() {
        let hedger = TailLatencyHedger::new(500, 10, 250).expect("5% hedge budget");
        for _ in 0..40 {
            hedger.observe_latency_ms(20);
        }
        let mut permitted = 0usize;
        for _ in 0..30 {
            if hedger.evaluate_hedge().budget_permitted {
                permitted += 1;
            }
        }
        assert!(
            (1..=12).contains(&permitted),
            "hedge budget must block runaway retry storm (permitted {permitted}/30)"
        );
        assert!(TailLatencyHedger::new(5_000, 10, 200).is_err());
    }
}
