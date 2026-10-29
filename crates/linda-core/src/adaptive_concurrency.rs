//! Adaptive concurrency control & priority-aware load shedding (`linda_core::adaptive_concurrency`):
//! - **Netflix Gradient2 / TCP Vegas AIMD Controller** founded on Little's Law ($L = \lambda W$):
//!   automatically discovers hardware concurrency capacity without static manual tuning,
//!   expanding additively when queueing delay is near zero and backing off multiplicatively
//!   when observed RTT inflates above baseline `min_rtt`,
//! - **Multi-Tier Priority Load Shedding** (`Critical`, `High`, `Normal`, `BackgroundBatch`)
//!   preserving health checks, payments, and auth ceremonies during overload storms.

use crate::architecture::DomainError;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Traffic criticality class evaluated during overload load shedding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RequestPriority {
    /// Batch exports, analytics backfills, low-priority webhooks (shed first).
    BackgroundBatch = 0,
    /// Standard user CRUD traffic.
    Normal = 1,
    /// Authenticated mutations & interactive queries.
    High = 2,
    /// Liveness/readiness probes, auth ceremonies, payment commits (never shed early).
    Critical = 3,
}

impl RequestPriority {
    /// Parses a header value (`critical`, `high`, `normal`, `background`).
    #[must_use]
    pub fn from_header(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("critical") => Self::Critical,
            Some("high") => Self::High,
            Some("background" | "batch" | "low") => Self::BackgroundBatch,
            _ => Self::Normal,
        }
    }
}

/// Tuning parameters for [`AdaptiveConcurrencyLimiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdaptiveConcurrencyPolicy {
    pub min_limit: usize,
    pub max_limit: usize,
    pub initial_limit: usize,
    /// Queueing tolerance in basis points (`10_000` = `1.0x`, default `8_500` = tolerate ~18% RTT rise).
    pub gradient_tolerance_bps: u32,
    /// Utilization percentage (`1..=100`) at which `BackgroundBatch` requests start shedding.
    pub shed_background_pct: u8,
    /// Utilization percentage (`1..=100`) at which `Normal` requests start shedding.
    pub shed_normal_pct: u8,
}

impl Default for AdaptiveConcurrencyPolicy {
    fn default() -> Self {
        Self {
            min_limit: 4,
            max_limit: 1_024,
            initial_limit: 32,
            gradient_tolerance_bps: 8_500,
            shed_background_pct: 75,
            shed_normal_pct: 90,
        }
    }
}

/// Point-in-time telemetry snapshot of the adaptive concurrency controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdaptiveConcurrencySnapshot {
    pub current_limit: usize,
    pub inflight: usize,
    pub min_rtt_micros: u64,
    pub ewma_rtt_micros: u64,
    pub total_admitted: u64,
    pub total_shed: u64,
}

struct ControllerState {
    current_limit_fp: u64, // fixed-point * 1000 for smooth additive/multiplicative steps
    min_rtt_micros: u64,
    ewma_rtt_micros: u64,
    total_admitted: u64,
    total_shed: u64,
}

/// Clean Architecture port for adaptive load shedding.
pub trait LoadShedderPort: Send + Sync {
    /// Checks whether a request of `priority` can be admitted right now.
    fn check_admission(&self, priority: RequestPriority) -> Result<(), DomainError>;
}

/// RAII concurrency permit that decrements `inflight` automatically on drop.
pub struct AdaptivePermit {
    limiter: Arc<LimiterInner>,
}

struct LimiterInner {
    policy: AdaptiveConcurrencyPolicy,
    inflight: AtomicUsize,
    state: Mutex<ControllerState>,
}

/// Thread-safe AIMD / Gradient2 Adaptive Concurrency Limiter & Priority Load Shedder.
#[derive(Clone)]
pub struct AdaptiveConcurrencyLimiter {
    inner: Arc<LimiterInner>,
}

impl AdaptiveConcurrencyLimiter {
    pub fn new(policy: AdaptiveConcurrencyPolicy) -> Result<Self, DomainError> {
        if policy.min_limit == 0
            || policy.initial_limit < policy.min_limit
            || policy.max_limit < policy.initial_limit
            || policy.shed_background_pct == 0
            || policy.shed_normal_pct < policy.shed_background_pct
            || policy.shed_normal_pct > 100
        {
            return Err(DomainError::validation(
                "concurrency.invalid_adaptive_policy",
                "Invalid AdaptiveConcurrencyPolicy bounds or shedding percentages",
            ));
        }
        Ok(Self {
            inner: Arc::new(LimiterInner {
                policy,
                inflight: AtomicUsize::new(0),
                state: Mutex::new(ControllerState {
                    current_limit_fp: (policy.initial_limit as u64) * 1_000,
                    min_rtt_micros: 0,
                    ewma_rtt_micros: 0,
                    total_admitted: 0,
                    total_shed: 0,
                }),
            }),
        })
    }

    /// Attempts to acquire an execution permit according to `priority` and current dynamic limit.
    pub fn try_acquire(&self, priority: RequestPriority) -> Result<AdaptivePermit, DomainError> {
        let mut guard = self
            .inner
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let limit = ((guard.current_limit_fp / 1_000) as usize)
            .clamp(self.inner.policy.min_limit, self.inner.policy.max_limit);

        let priority_ceiling = match priority {
            RequestPriority::BackgroundBatch => {
                (limit * usize::from(self.inner.policy.shed_background_pct) / 100).max(1)
            }
            RequestPriority::Normal => {
                (limit * usize::from(self.inner.policy.shed_normal_pct) / 100).max(1)
            }
            RequestPriority::High => {
                if limit > 1 {
                    limit - 1
                } else {
                    1
                }
            }
            RequestPriority::Critical => limit,
        };

        let current_inflight = self.inner.inflight.load(Ordering::Acquire);
        if current_inflight >= priority_ceiling {
            guard.total_shed += 1;
            return Err(DomainError::rate_limited(format!(
                "Adaptive load shedder rejected {priority:?} request (inflight={current_inflight}, ceiling={priority_ceiling}, limit={limit})"
            )));
        }

        self.inner.inflight.fetch_add(1, Ordering::AcqRel);
        guard.total_admitted += 1;
        Ok(AdaptivePermit {
            limiter: Arc::clone(&self.inner),
        })
    }

    /// Point-in-time snapshot of dynamic concurrency limit, inflight count, and RTT baseline.
    #[must_use]
    pub fn snapshot(&self) -> AdaptiveConcurrencySnapshot {
        let guard = self
            .inner
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        AdaptiveConcurrencySnapshot {
            current_limit: ((guard.current_limit_fp / 1_000) as usize)
                .clamp(self.inner.policy.min_limit, self.inner.policy.max_limit),
            inflight: self.inner.inflight.load(Ordering::Acquire),
            min_rtt_micros: guard.min_rtt_micros,
            ewma_rtt_micros: guard.ewma_rtt_micros,
            total_admitted: guard.total_admitted,
            total_shed: guard.total_shed,
        }
    }
}

impl AdaptivePermit {
    /// Completes the permit with observed execution latency (`rtt_micros`) and updates the AIMD/Vegas limit.
    pub fn complete(self, rtt_micros: u64, was_overload_error: bool) {
        let sample = rtt_micros.max(1);
        let mut guard = self
            .limiter
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.min_rtt_micros == 0 || sample < guard.min_rtt_micros {
            guard.min_rtt_micros = sample;
        } else {
            // Gentle 0.1% upward drift prevents permanently stale cold-cache min_rtt
            guard.min_rtt_micros = (guard.min_rtt_micros.saturating_mul(1_001) / 1_000).min(sample);
        }

        guard.ewma_rtt_micros = if guard.ewma_rtt_micros == 0 {
            sample
        } else {
            (guard.ewma_rtt_micros * 3 + sample) / 4
        };

        let gradient_bps = if was_overload_error {
            5_000u64
        } else {
            ((guard.min_rtt_micros.saturating_mul(10_000)) / guard.ewma_rtt_micros)
                .clamp(5_000, 10_000)
        };

        let min_fp = (self.limiter.policy.min_limit as u64) * 1_000;
        let max_fp = (self.limiter.policy.max_limit as u64) * 1_000;
        if !was_overload_error
            && gradient_bps >= u64::from(self.limiter.policy.gradient_tolerance_bps)
        {
            guard.current_limit_fp = (guard.current_limit_fp + 500).min(max_fp);
        } else {
            guard.current_limit_fp =
                ((guard.current_limit_fp * gradient_bps) / 10_000).clamp(min_fp, max_fp);
        }
    }
}

impl Drop for AdaptivePermit {
    fn drop(&mut self) {
        self.limiter.inflight.fetch_sub(1, Ordering::AcqRel);
    }
}

impl LoadShedderPort for AdaptiveConcurrencyLimiter {
    fn check_admission(&self, priority: RequestPriority) -> Result<(), DomainError> {
        let _permit = self.try_acquire(priority)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aimd_gradient_expands_on_healthy_rtt_and_backs_off_on_queue_inflation() {
        let policy = AdaptiveConcurrencyPolicy {
            min_limit: 4,
            max_limit: 128,
            initial_limit: 10,
            gradient_tolerance_bps: 8_500,
            shed_background_pct: 80,
            shed_normal_pct: 95,
        };
        let limiter = AdaptiveConcurrencyLimiter::new(policy).expect("valid limiter");

        // Drive healthy low-RTT (1,000 us) samples at high utilization -> limit must expand > 10!
        for _ in 0..12 {
            let mut permits = Vec::new();
            for _ in 0..8 {
                permits.push(limiter.try_acquire(RequestPriority::High).unwrap());
            }
            for p in permits {
                p.complete(1_000, false);
            }
        }
        let expanded = limiter.snapshot();
        assert!(
            expanded.current_limit > 10,
            "expected AIMD expansion above 10, got {}",
            expanded.current_limit
        );

        // Now simulate severe downstream queue buildup (RTT spikes to 8,000 us = 8x baseline) + overload
        for _ in 0..6 {
            let p = limiter.try_acquire(RequestPriority::Critical).unwrap();
            p.complete(8_000, true);
        }
        let backed_off = limiter.snapshot();
        assert!(
            backed_off.current_limit < expanded.current_limit,
            "expected multiplicative backoff below {}, got {}",
            expanded.current_limit,
            backed_off.current_limit
        );
        assert!(backed_off.current_limit >= 4);
        assert_eq!(backed_off.inflight, 0);
    }

    #[test]
    fn priority_load_shedder_drops_background_and_normal_before_critical_traffic() {
        let policy = AdaptiveConcurrencyPolicy {
            min_limit: 4,
            max_limit: 10,
            initial_limit: 10,
            gradient_tolerance_bps: 8_500,
            shed_background_pct: 70,
            shed_normal_pct: 90,
        };
        let limiter = AdaptiveConcurrencyLimiter::new(policy).expect("valid limiter");

        // Hold 7 active permits (70% of 10): BackgroundBatch must shed, Normal & Critical still pass!
        let mut held = Vec::new();
        for _ in 0..7 {
            held.push(limiter.try_acquire(RequestPriority::High).unwrap());
        }
        assert!(limiter
            .try_acquire(RequestPriority::BackgroundBatch)
            .is_err());

        // Hold 2 more permits -> 9 active (90% of 10): Normal sheds, Critical (10th slot) STILL succeeds!
        held.push(limiter.try_acquire(RequestPriority::Normal).unwrap());
        held.push(limiter.try_acquire(RequestPriority::High).unwrap());
        assert!(limiter.try_acquire(RequestPriority::Normal).is_err());

        let critical_last = limiter
            .try_acquire(RequestPriority::Critical)
            .expect("Critical request must succeed in reserved headroom");
        // At 10/10 (100%), even Critical must reject cleanly rather than OOM
        assert!(limiter.try_acquire(RequestPriority::Critical).is_err());

        drop(critical_last);
        drop(held);
        assert_eq!(limiter.snapshot().inflight, 0);
        assert!(limiter.snapshot().total_shed >= 3);
    }
}
