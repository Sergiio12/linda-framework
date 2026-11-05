//! DDSketch Relative-Error Mergeable Distributed Quantiles (`ddsketch_quantile`).
//!
//! Implements Masson, Rim & Lee (VLDB 2019) logarithmic-bin quantile sketches with:
//! - Guaranteed bounded relative error $\alpha \in [0.001, 0.25]$ across positive, zero, and
//!   negative latency/metric domains.
//! - Bounded memory via automatic lowest-bin collapsing (`max_bins`).
//! - Lossless associative `merge` across threads, shards, and multi-region replicas.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Clone, Debug, Default)]
struct DdSketchState {
    positive_bins: BTreeMap<i32, u64>,
    negative_bins: BTreeMap<i32, u64>,
    zero_count: u64,
    total_count: u64,
    min_value: f64,
    max_value: f64,
    sum_value: f64,
}

impl DdSketchState {
    fn collapse_if_needed(bins: &mut BTreeMap<i32, u64>, max_bins: usize) {
        while bins.len() > max_bins {
            let Some((&lowest_idx, &lowest_count)) = bins.iter().next() else {
                break;
            };
            bins.remove(&lowest_idx);
            if let Some((_, next_count)) = bins.iter_mut().next() {
                *next_count = next_count.saturating_add(lowest_count);
            }
        }
    }

    fn quantile_with_gamma(&self, q: f64, gamma: f64) -> Option<f64> {
        if self.total_count == 0 {
            return None;
        }
        if q <= 0.0 {
            return Some(self.min_value);
        }
        if q >= 1.0 {
            return Some(self.max_value);
        }

        // Target 0-based rank in [0, total_count - 1]
        let target_rank = (q * ((self.total_count - 1) as f64)).round() as u64;
        let mut cumulative = 0u64;

        // 1. Negative values in descending magnitude (most negative first -> highest bin index first)
        for (&idx, &count) in self.negative_bins.iter().rev() {
            cumulative = cumulative.saturating_add(count);
            if cumulative > target_rank {
                let midpoint = -2.0 * gamma.powi(idx) / (gamma + 1.0);
                return Some(midpoint.clamp(self.min_value, self.max_value));
            }
        }

        // 2. Zero bucket
        cumulative = cumulative.saturating_add(self.zero_count);
        if cumulative > target_rank {
            return Some(0.0_f64.clamp(self.min_value, self.max_value));
        }

        // 3. Positive values in ascending magnitude (lowest bin index first)
        for (&idx, &count) in &self.positive_bins {
            cumulative = cumulative.saturating_add(count);
            if cumulative > target_rank {
                let midpoint = 2.0 * gamma.powi(idx) / (gamma + 1.0);
                return Some(midpoint.clamp(self.min_value, self.max_value));
            }
        }

        Some(self.max_value)
    }
}

/// Thread-safe, mergeable relative-error quantile sketch.
#[derive(Debug)]
pub struct DdSketchQuantile {
    alpha_bps: u16,
    max_bins: usize,
    gamma: f64,
    ln_gamma: f64,
    min_indexable: f64,
    inner: Mutex<DdSketchState>,
}

/// Immutable snapshot of key SLO quantiles extracted from [`DdSketchQuantile`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DdSketchSummary {
    pub count: u64,
    pub min: f64,
    pub max: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
}

impl DdSketchQuantile {
    /// Creates a new [`DdSketchQuantile`] with relative error `alpha_bps` (`10..=2500` bps, i.e.
    /// `0.1%..=25%`) and maximum bin count per sign (`64..=16384`).
    pub fn new(alpha_bps: u16, max_bins: usize) -> Result<Self, DomainError> {
        if !(10..=2_500).contains(&alpha_bps) {
            return Err(DomainError::validation(
                "invalid_ddsketch_alpha",
                "alpha_bps must be in 10..=2500 (0.1%..=25% relative error)",
            ));
        }
        if !(64..=16_384).contains(&max_bins) {
            return Err(DomainError::validation(
                "invalid_ddsketch_max_bins",
                "max_bins must be in 64..=16384",
            ));
        }
        let alpha = f64::from(alpha_bps) / 10_000.0;
        let gamma = (1.0 + alpha) / (1.0 - alpha);
        let ln_gamma = gamma.ln();
        Ok(Self {
            alpha_bps,
            max_bins,
            gamma,
            ln_gamma,
            min_indexable: 1e-9,
            inner: Mutex::new(DdSketchState::default()),
        })
    }

    /// Relative accuracy parameter in basis points (`100` = `1%`).
    #[must_use]
    pub const fn alpha_bps(&self) -> u16 {
        self.alpha_bps
    }

    /// Maximum bins retained per sign before lowest bins collapse.
    #[must_use]
    pub const fn max_bins(&self) -> usize {
        self.max_bins
    }

    fn bin_index(&self, abs_val: f64) -> i32 {
        let raw = (abs_val.ln() / self.ln_gamma).ceil();
        raw.clamp(f64::from(i32::MIN / 2), f64::from(i32::MAX / 2)) as i32
    }

    /// Records a finite sample (`NaN` and `±Inf` return a validation error).
    pub fn record(&self, sample: f64) -> Result<(), DomainError> {
        if !sample.is_finite() {
            return Err(DomainError::validation(
                "non_finite_sample",
                "DDSketch sample must be finite (neither NaN nor infinite)",
            ));
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.total_count == 0 {
            guard.min_value = sample;
            guard.max_value = sample;
        } else {
            if sample < guard.min_value {
                guard.min_value = sample;
            }
            if sample > guard.max_value {
                guard.max_value = sample;
            }
        }
        guard.total_count = guard.total_count.saturating_add(1);
        guard.sum_value += sample;

        if sample.abs() < self.min_indexable {
            guard.zero_count = guard.zero_count.saturating_add(1);
        } else if sample > 0.0 {
            let idx = self.bin_index(sample);
            let entry = guard.positive_bins.entry(idx).or_insert(0);
            *entry = entry.saturating_add(1);
            DdSketchState::collapse_if_needed(&mut guard.positive_bins, self.max_bins);
        } else {
            let idx = self.bin_index(-sample);
            let entry = guard.negative_bins.entry(idx).or_insert(0);
            *entry = entry.saturating_add(1);
            DdSketchState::collapse_if_needed(&mut guard.negative_bins, self.max_bins);
        }
        Ok(())
    }

    /// Associatively merges all observations from `other` into `self` (requires matching `alpha_bps`).
    pub fn merge(&self, other: &Self) -> Result<(), DomainError> {
        if self.alpha_bps != other.alpha_bps {
            return Err(DomainError::validation(
                "incompatible_ddsketch_alpha",
                "cannot merge DDSketch instances with different alpha_bps",
            ));
        }
        if std::ptr::eq(self, other) {
            return Ok(());
        }
        let rhs = other
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if rhs.total_count == 0 {
            return Ok(());
        }
        let mut lhs = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if lhs.total_count == 0 {
            lhs.min_value = rhs.min_value;
            lhs.max_value = rhs.max_value;
        } else {
            if rhs.min_value < lhs.min_value {
                lhs.min_value = rhs.min_value;
            }
            if rhs.max_value > lhs.max_value {
                lhs.max_value = rhs.max_value;
            }
        }
        lhs.total_count = lhs.total_count.saturating_add(rhs.total_count);
        lhs.zero_count = lhs.zero_count.saturating_add(rhs.zero_count);
        lhs.sum_value += rhs.sum_value;

        for (idx, cnt) in rhs.positive_bins {
            let entry = lhs.positive_bins.entry(idx).or_insert(0);
            *entry = entry.saturating_add(cnt);
        }
        DdSketchState::collapse_if_needed(&mut lhs.positive_bins, self.max_bins);

        for (idx, cnt) in rhs.negative_bins {
            let entry = lhs.negative_bins.entry(idx).or_insert(0);
            *entry = entry.saturating_add(cnt);
        }
        DdSketchState::collapse_if_needed(&mut lhs.negative_bins, self.max_bins);
        Ok(())
    }

    /// Total recorded observations.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .total_count
    }

    /// Estimates quantile `q` in `[0.0, 1.0]` within relative error `alpha`, or `None` if empty.
    pub fn quantile(&self, q: f64) -> Result<Option<f64>, DomainError> {
        if !q.is_finite() || !(0.0..=1.0).contains(&q) {
            return Err(DomainError::validation(
                "invalid_quantile_rank",
                "quantile q must be finite and within 0.0..=1.0",
            ));
        }
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.quantile_with_gamma(q, self.gamma))
    }

    /// Captures a single-lock summary (`count`, `min`, `max`, `p50`, `p95`, `p99`).
    #[must_use]
    pub fn summary(&self) -> Option<DdSketchSummary> {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.total_count == 0 {
            return None;
        }
        Some(DdSketchSummary {
            count: guard.total_count,
            min: guard.min_value,
            max: guard.max_value,
            p50: guard
                .quantile_with_gamma(0.50, self.gamma)
                .unwrap_or(guard.min_value),
            p95: guard
                .quantile_with_gamma(0.95, self.gamma)
                .unwrap_or(guard.max_value),
            p99: guard
                .quantile_with_gamma(0.99, self.gamma)
                .unwrap_or(guard.max_value),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddsketch_tracks_wide_dynamic_range_within_relative_error_bound() {
        assert!(DdSketchQuantile::new(5, 512).is_err());
        assert!(DdSketchQuantile::new(100, 16).is_err());

        // 1% relative accuracy (100 bps), max 1024 bins
        let sketch = DdSketchQuantile::new(100, 1024).expect("valid sketch");
        assert!(sketch.record(f64::NAN).is_err());
        assert_eq!(sketch.quantile(0.99).expect("empty quantile"), None);

        for v in 1..=10_000u32 {
            sketch.record(f64::from(v)).expect("record sample");
        }
        let sum = sketch.summary().expect("non-empty summary");
        assert_eq!(sum.count, 10_000);
        assert!((sum.min - 1.0).abs() < f64::EPSILON);
        assert!((sum.max - 10_000.0).abs() < f64::EPSILON);

        // True P50 ~ 5000, P95 ~ 9500, P99 ~ 9900; must fall within 1.5% relative tolerance
        assert!(
            (sum.p50 - 5_000.0).abs() / 5_000.0 <= 0.015,
            "p50={}",
            sum.p50
        );
        assert!(
            (sum.p95 - 9_500.0).abs() / 9_500.0 <= 0.015,
            "p95={}",
            sum.p95
        );
        assert!(
            (sum.p99 - 9_900.0).abs() / 9_900.0 <= 0.015,
            "p99={}",
            sum.p99
        );
    }

    #[test]
    fn ddsketch_merges_across_shards_and_supports_zero_negative_and_bin_collapsing() {
        let shard_a = DdSketchQuantile::new(200, 64).expect("shard a");
        let shard_b = DdSketchQuantile::new(200, 64).expect("shard b");

        shard_a.record(0.0).unwrap();
        shard_a.record(-50.0).unwrap();
        for exp in 0..120 {
            // Span 12+ orders of magnitude to force max_bins (64) collapsing
            shard_a.record(1.15_f64.powi(exp)).unwrap();
        }
        for v in 1..=500 {
            shard_b.record(f64::from(v) * 10.0).unwrap();
        }

        shard_a.merge(&shard_b).expect("associative merge");
        assert_eq!(shard_a.count(), 622);
        let q0 = shard_a.quantile(0.0).unwrap().unwrap();
        assert!(q0 < 0.0, "expected negative minimum quantile, got {q0}");

        let incompatible = DdSketchQuantile::new(100, 64).unwrap();
        assert!(shard_a.merge(&incompatible).is_err());
    }
}
