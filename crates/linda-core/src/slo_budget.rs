//! SRE Service Level Objectives (`SloSpec`), Google SRE Error Budget Burn-Rate
//! alerting, and Apdex latency satisfaction tracker (`linda_core::slo_budget`).

use crate::architecture::DomainError;
use std::sync::atomic::{AtomicU64, Ordering};

/// Basis points representing `100.00%` (`10_000` bps).
pub const MAX_SLO_BPS: u32 = 10_000;

/// Google SRE fast-burn critical page multiplier (`14.4x` error budget burn rate).
pub const FAST_BURN_RATE_CRITICAL: f64 = 14.4;

/// Google SRE slow-burn warning ticket multiplier (`6.0x` error budget burn rate).
pub const SLOW_BURN_RATE_WARNING: f64 = 6.0;

/// Operational alert state derived from current error budget consumption and burn rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SloAlertState {
    /// Burn rate is within sustainable error budget (`< 6.0x`).
    Healthy,
    /// Sustained elevated error rate (`>= 6.0x` burn rate; ticket alert).
    WarningSlowBurn,
    /// Rapid error budget consumption (`>= 14.4x` burn rate; page alert).
    CriticalFastBurn,
    /// Total observed failures have exhausted `100%` of the period error budget.
    BudgetExhausted,
}

impl SloAlertState {
    /// Stable uppercase identifier for JSON payloads and HTTP headers.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "HEALTHY",
            Self::WarningSlowBurn => "WARNING_SLOW_BURN",
            Self::CriticalFastBurn => "CRITICAL_FAST_BURN",
            Self::BudgetExhausted => "BUDGET_EXHAUSTED",
        }
    }
}

/// Immutable Service Level Objective specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SloSpec {
    /// Availability target in basis points (`1..=9999`, e.g. `9990` = `99.90%`).
    pub target_availability_bps: u32,
    /// Apdex `T` threshold in milliseconds (`<= T` = satisfied, `<= 4T` = tolerating, `> 4T` = frustrated).
    pub apdex_satisfied_millis: u64,
    /// Minimum request sample size before firing burn-rate alerts (prevents single-request noise).
    pub min_sample_requests: u64,
    /// Expected request volume across the compliance period (e.g. `100_000` requests / 30 days)
    /// used to size total error budget while `burn_rate` measures instantaneous consumption speed.
    pub budget_window_requests: u64,
}

impl Default for SloSpec {
    fn default() -> Self {
        Self {
            target_availability_bps: 9_990,
            apdex_satisfied_millis: 200,
            min_sample_requests: 20,
            budget_window_requests: 100_000,
        }
    }
}

impl SloSpec {
    /// Validates an [`SloSpec`] ensuring `target_availability_bps` is in `1..=9999`
    /// and `apdex_satisfied_millis >= 1`.
    pub fn new(
        target_availability_bps: u32,
        apdex_satisfied_millis: u64,
        min_sample_requests: u64,
    ) -> Result<Self, DomainError> {
        if target_availability_bps == 0 || target_availability_bps >= MAX_SLO_BPS {
            return Err(DomainError::validation(
                "slo.invalid_target_bps",
                "SLO target_availability_bps must be in 1..=9999 (e.g. 9990 for 99.90%)",
            ));
        }
        if apdex_satisfied_millis == 0 {
            return Err(DomainError::validation(
                "slo.invalid_apdex_threshold",
                "SLO apdex_satisfied_millis must be >= 1",
            ));
        }
        let min_req = min_sample_requests.max(1);
        Ok(Self {
            target_availability_bps,
            apdex_satisfied_millis,
            min_sample_requests: min_req,
            budget_window_requests: min_req.saturating_mul(1_000).max(10_000),
        })
    }

    /// Sets an explicit request volume for the compliance period error budget.
    pub const fn with_budget_window_requests(mut self, requests: u64) -> Self {
        self.budget_window_requests = if requests == 0 { 1 } else { requests };
        self
    }

    /// Allowed error fraction `(10000 - target_bps) / 10000.0`.
    pub fn allowed_error_fraction(&self) -> f64 {
        f64::from(MAX_SLO_BPS - self.target_availability_bps) / f64::from(MAX_SLO_BPS)
    }
}

/// Point-in-time SRE telemetry snapshot computed by [`SloTracker::snapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct SloSnapshot {
    pub target_availability_bps: u32,
    pub observed_availability_bps: u32,
    pub total_requests: u64,
    pub failed_requests: u64,
    pub error_budget_remaining_ratio: f64,
    pub burn_rate: f64,
    pub apdex_score: f64,
    pub alert_state: SloAlertState,
}

impl SloSnapshot {
    /// Serializes this snapshot to a deterministic RFC 8259 JSON object.
    pub fn render_json(&self) -> String {
        format!(
            "{{\"target_availability_bps\":{},\"observed_availability_bps\":{},\
             \"total_requests\":{},\"failed_requests\":{},\
             \"error_budget_remaining_ratio\":{:.4},\"burn_rate\":{:.2},\
             \"apdex_score\":{:.4},\"alert_state\":\"{}\"}}",
            self.target_availability_bps,
            self.observed_availability_bps,
            self.total_requests,
            self.failed_requests,
            self.error_budget_remaining_ratio,
            self.burn_rate,
            self.apdex_score,
            self.alert_state.as_str()
        )
    }
}

/// Lock-free atomic SRE Service Level Objective & Apdex tracker.
pub struct SloTracker {
    spec: SloSpec,
    total_requests: AtomicU64,
    failed_requests: AtomicU64,
    apdex_satisfied: AtomicU64,
    apdex_tolerating: AtomicU64,
}

impl Default for SloTracker {
    fn default() -> Self {
        Self::new(SloSpec::default())
    }
}

impl SloTracker {
    /// Creates a lock-free tracker governed by `spec`.
    pub const fn new(spec: SloSpec) -> Self {
        Self {
            spec,
            total_requests: AtomicU64::new(0),
            failed_requests: AtomicU64::new(0),
            apdex_satisfied: AtomicU64::new(0),
            apdex_tolerating: AtomicU64::new(0),
        }
    }

    /// Underlying [`SloSpec`].
    pub const fn spec(&self) -> SloSpec {
        self.spec
    }

    /// Records one completed request (`latency_millis` and whether it succeeded, e.g. HTTP `< 500`).
    pub fn record_request(&self, latency_millis: u64, succeeded: bool) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
        if !succeeded {
            self.failed_requests.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let t = self.spec.apdex_satisfied_millis;
        if latency_millis <= t {
            self.apdex_satisfied.fetch_add(1, Ordering::Relaxed);
        } else if latency_millis <= t.saturating_mul(4) {
            self.apdex_tolerating.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Computes current availability, error budget remaining, burn rate, Apdex, and alert state.
    pub fn snapshot(&self) -> SloSnapshot {
        let total = self.total_requests.load(Ordering::Relaxed);
        let failed = self.failed_requests.load(Ordering::Relaxed).min(total);
        let satisfied = self.apdex_satisfied.load(Ordering::Relaxed);
        let tolerating = self.apdex_tolerating.load(Ordering::Relaxed);

        if total == 0 {
            return SloSnapshot {
                target_availability_bps: self.spec.target_availability_bps,
                observed_availability_bps: MAX_SLO_BPS,
                total_requests: 0,
                failed_requests: 0,
                error_budget_remaining_ratio: 1.0,
                burn_rate: 0.0,
                apdex_score: 1.0,
                alert_state: SloAlertState::Healthy,
            };
        }

        let total_f = total as f64;
        let error_rate = (failed as f64) / total_f;
        let allowed_err = self.spec.allowed_error_fraction();
        let burn_rate = if allowed_err > 0.0 {
            error_rate / allowed_err
        } else {
            0.0
        };
        let period_volume = self.spec.budget_window_requests.max(total) as f64;
        let allowed_failures = (period_volume * allowed_err).max(f64::EPSILON);
        let remaining = (1.0 - (failed as f64) / allowed_failures).clamp(0.0, 1.0);
        let observed_bps = ((1.0 - error_rate) * f64::from(MAX_SLO_BPS)).round() as u32;
        let apdex = ((satisfied as f64) + 0.5 * (tolerating as f64)) / total_f;

        let alert_state = if total < self.spec.min_sample_requests {
            SloAlertState::Healthy
        } else if failed > 0 && remaining <= 0.0 {
            SloAlertState::BudgetExhausted
        } else if burn_rate >= FAST_BURN_RATE_CRITICAL {
            SloAlertState::CriticalFastBurn
        } else if burn_rate >= SLOW_BURN_RATE_WARNING {
            SloAlertState::WarningSlowBurn
        } else {
            SloAlertState::Healthy
        };

        SloSnapshot {
            target_availability_bps: self.spec.target_availability_bps,
            observed_availability_bps: observed_bps.min(MAX_SLO_BPS),
            total_requests: total,
            failed_requests: failed,
            error_budget_remaining_ratio: remaining,
            burn_rate,
            apdex_score: apdex.clamp(0.0, 1.0),
            alert_state,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_apdex_error_budget_and_google_sre_burn_rate_alerts() {
        // 99.90% target (0.1% allowed error), 100_000 period volume => 100 allowed failures
        let spec = SloSpec::new(9_990, 100, 100)
            .expect("valid slo")
            .with_budget_window_requests(100_000);
        let tracker = SloTracker::new(spec);

        for _ in 0..992 {
            tracker.record_request(40, true);
        }
        // 8 failures in 1000 requests = 0.8% error rate => 8.0x burn rate => WarningSlowBurn
        for _ in 0..8 {
            tracker.record_request(500, false);
        }
        let slow = tracker.snapshot();
        assert_eq!(slow.alert_state, SloAlertState::WarningSlowBurn);
        assert!((slow.error_budget_remaining_ratio - 0.92).abs() < 1e-6);

        // Add 8 more failures (16 / 1008 = 1.587% => 15.87x >= 14.4x) => CriticalFastBurn
        for _ in 0..8 {
            tracker.record_request(500, false);
        }
        let fast = tracker.snapshot();
        assert_eq!(fast.alert_state, SloAlertState::CriticalFastBurn);

        // Exhaust all 100 allowed failures => BudgetExhausted
        for _ in 0..84 {
            tracker.record_request(500, false);
        }
        let exhausted = tracker.snapshot();
        assert_eq!(exhausted.alert_state, SloAlertState::BudgetExhausted);
        assert!(exhausted.render_json().contains("\"BUDGET_EXHAUSTED\""));

        assert!(SloSpec::new(0, 100, 10).is_err());
        assert!(SloSpec::new(10_000, 100, 10).is_err());
    }
}
