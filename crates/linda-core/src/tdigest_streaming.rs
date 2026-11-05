//! Dunning & Ertl `t-Digest` Streaming Tail-Quantile & CDF Anomaly Sketch (`tdigest_streaming`).
//!
//! Uses the $k_1(q, \delta) = \frac{\delta}{2\pi}\arcsin(2q - 1)$ scale function to enforce
//! sub-unit centroid weights near extreme quantiles ($q \to 0$ and $q \to 1$, e.g., $P_{99.9}$,
//! $P_{99.99}$) while keeping bounded $O(\delta)$ memory and lossless associative merging.

use crate::architecture::DomainError;
use std::f64::consts::PI;
use std::sync::{PoisonError, RwLock};

/// Weighted 1D cluster (`mean`, `weight`) inside a `TDigestSketch`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CentroidCluster {
    pub mean: f64,
    pub weight: f64,
}

/// Snapshot summary of live `t-Digest` streaming quantiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TDigestSummary {
    pub count: u64,
    pub min: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub p999: f64,
    pub max: f64,
}

/// Dunning & Ertl `t-Digest` with $k_1$ arcsin compression bound.
#[derive(Clone, Debug)]
pub struct TDigestSketch {
    compression: f64,
    centroids: Vec<CentroidCluster>,
    unmerged: Vec<CentroidCluster>,
    max_unmerged: usize,
    total_weight: f64,
    min: f64,
    max: f64,
}

impl TDigestSketch {
    /// Creates an empty `TDigestSketch` with `compression` ($\delta \in [20.0, 2000.0]$).
    pub fn new(compression: f64) -> Result<Self, DomainError> {
        if !compression.is_finite() || !(20.0..=2_000.0).contains(&compression) {
            return Err(DomainError::validation(
                "invalid_tdigest_compression",
                "t-Digest compression delta must be finite in 20.0..=2000.0",
            ));
        }
        let max_unmerged = (compression.ceil() as usize).saturating_mul(8).max(128);
        Ok(Self {
            compression,
            centroids: Vec::with_capacity(compression.ceil() as usize),
            unmerged: Vec::with_capacity(max_unmerged),
            max_unmerged,
            total_weight: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        })
    }

    pub const fn compression(&self) -> f64 {
        self.compression
    }

    pub fn centroid_count(&mut self) -> usize {
        self.flush_buffer();
        self.centroids.len()
    }

    pub fn count(&self) -> u64 {
        self.total_weight.round() as u64
    }

    pub fn observe(&mut self, value: f64) -> Result<(), DomainError> {
        self.observe_weighted(value, 1.0)
    }

    pub fn observe_weighted(&mut self, value: f64, weight: f64) -> Result<(), DomainError> {
        if !value.is_finite() || !weight.is_finite() || weight <= 0.0 {
            return Err(DomainError::validation(
                "invalid_tdigest_sample",
                "t-Digest sample value must be finite and weight > 0.0",
            ));
        }
        if value < self.min {
            self.min = value;
        }
        if value > self.max {
            self.max = value;
        }
        self.total_weight += weight;
        self.unmerged.push(CentroidCluster {
            mean: value,
            weight,
        });
        if self.unmerged.len() >= self.max_unmerged {
            self.flush_buffer();
        }
        Ok(())
    }

    /// Associatively merges another worker's `TDigestSketch` into `self` in $O(\delta \log \delta)$.
    pub fn merge(&mut self, other: &Self) {
        if other.total_weight <= 0.0 {
            return;
        }
        if other.min < self.min {
            self.min = other.min;
        }
        if other.max > self.max {
            self.max = other.max;
        }
        self.total_weight += other.total_weight;
        self.unmerged.extend_from_slice(&other.centroids);
        self.unmerged.extend_from_slice(&other.unmerged);
        self.flush_buffer();
    }

    /// Estimates the value at quantile `q` ($q \in [0.0, 1.0]$).
    pub fn quantile(&mut self, q: f64) -> Option<f64> {
        if !q.is_finite() || self.total_weight <= 0.0 {
            return None;
        }
        self.flush_buffer();
        if self.centroids.is_empty() {
            return None;
        }
        let q_clamped = q.clamp(0.0, 1.0);
        if self.centroids.len() == 1 {
            return Some(self.centroids[0].mean);
        }
        if q_clamped <= 0.0 {
            return Some(self.min);
        }
        if q_clamped >= 1.0 {
            return Some(self.max);
        }

        let target = q_clamped * self.total_weight;
        let first = self.centroids[0];
        if target < first.weight * 0.5 {
            if first.weight <= 1.0 {
                return Some(self.min);
            }
            let ratio = target / (first.weight * 0.5);
            return Some(self.min + ratio * (first.mean - self.min));
        }

        let last = self.centroids[self.centroids.len() - 1];
        let right_tail_start = self.total_weight - last.weight * 0.5;
        if target > right_tail_start {
            if last.weight <= 1.0 {
                return Some(self.max);
            }
            let ratio = (target - right_tail_start) / (last.weight * 0.5);
            return Some(last.mean + ratio * (self.max - last.mean));
        }

        let mut cumulative = first.weight * 0.5;
        for window in self.centroids.windows(2) {
            let left = window[0];
            let right = window[1];
            let span = (left.weight + right.weight) * 0.5;
            if cumulative + span >= target {
                if span <= 0.0 {
                    return Some(left.mean);
                }
                let frac = (target - cumulative) / span;
                return Some(left.mean + frac * (right.mean - left.mean));
            }
            cumulative += span;
        }
        Some(self.max)
    }

    /// Estimates the empirical CDF $P(X \le x) \in [0.0, 1.0]$ for anomaly scoring.
    pub fn cdf(&mut self, x: f64) -> Option<f64> {
        if !x.is_finite() || self.total_weight <= 0.0 {
            return None;
        }
        self.flush_buffer();
        if self.centroids.is_empty() {
            return None;
        }
        if x <= self.min {
            return Some(0.0);
        }
        if x >= self.max {
            return Some(1.0);
        }
        let first = self.centroids[0];
        if x < first.mean {
            let denom = (first.mean - self.min).max(1e-12);
            let frac = (x - self.min) / denom;
            return Some(((first.weight * 0.5 * frac) / self.total_weight).clamp(0.0, 1.0));
        }
        let last = self.centroids[self.centroids.len() - 1];
        if x >= last.mean {
            let denom = (self.max - last.mean).max(1e-12);
            let frac = (x - last.mean) / denom;
            let tail_w = (self.total_weight - last.weight * 0.5) + (last.weight * 0.5 * frac);
            return Some((tail_w / self.total_weight).clamp(0.0, 1.0));
        }

        let mut cumulative = first.weight * 0.5;
        for window in self.centroids.windows(2) {
            let left = window[0];
            let right = window[1];
            let span_w = (left.weight + right.weight) * 0.5;
            if x <= right.mean {
                let dx = right.mean - left.mean;
                let frac = if dx.abs() <= 1e-12 {
                    0.5
                } else {
                    (x - left.mean) / dx
                };
                return Some(((cumulative + span_w * frac) / self.total_weight).clamp(0.0, 1.0));
            }
            cumulative += span_w;
        }
        Some(1.0)
    }

    pub fn summary(&mut self) -> Option<TDigestSummary> {
        if self.total_weight <= 0.0 {
            return None;
        }
        let p50 = self.quantile(0.50)?;
        let p95 = self.quantile(0.95)?;
        let p99 = self.quantile(0.99)?;
        let p999 = self.quantile(0.999)?;
        Some(TDigestSummary {
            count: self.count(),
            min: self.min,
            p50,
            p95,
            p99,
            p999,
            max: self.max,
        })
    }

    fn k1_scale(&self, q: f64) -> f64 {
        let clamped = (2.0 * q.clamp(0.0, 1.0) - 1.0).clamp(-1.0, 1.0);
        (self.compression / (2.0 * PI)) * clamped.asin()
    }

    fn flush_buffer(&mut self) {
        if self.unmerged.is_empty() {
            return;
        }
        let mut all = Vec::with_capacity(self.centroids.len() + self.unmerged.len());
        all.append(&mut self.centroids);
        all.append(&mut self.unmerged);
        all.sort_by(|a, b| a.mean.total_cmp(&b.mean));

        let total = self.total_weight;
        let mut iter = all.into_iter();
        let Some(mut cur) = iter.next() else {
            return;
        };
        let mut cumulative_before = 0.0_f64;
        let mut k_limit = self.k1_scale(0.0) + 1.0;

        for item in iter {
            let proposed_w = cur.weight + item.weight;
            let q_upper = ((cumulative_before + proposed_w) / total).clamp(0.0, 1.0);
            if self.k1_scale(q_upper) <= k_limit {
                cur.mean += (item.mean - cur.mean) * (item.weight / proposed_w);
                cur.weight = proposed_w;
            } else {
                cumulative_before += cur.weight;
                self.centroids.push(cur);
                let q_start = (cumulative_before / total).clamp(0.0, 1.0);
                k_limit = self.k1_scale(q_start) + 1.0;
                cur = item;
            }
        }
        self.centroids.push(cur);
    }
}

/// Thread-safe DI-injectable `t-Digest` for microsecond tail-latency telemetry.
#[derive(Debug)]
pub struct ConcurrentTDigest {
    inner: RwLock<TDigestSketch>,
}

impl ConcurrentTDigest {
    pub fn new(compression: f64) -> Result<Self, DomainError> {
        Ok(Self {
            inner: RwLock::new(TDigestSketch::new(compression)?),
        })
    }

    pub fn compression(&self) -> f64 {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .compression()
    }

    pub fn observe(&self, value: f64) -> Result<(), DomainError> {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .observe(value)
    }

    pub fn summary(&self) -> Option<TDigestSummary> {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .summary()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tdigest_achieves_high_tail_precision_at_p99_and_p999_with_bounded_centroids() {
        let mut td = TDigestSketch::new(100.0).expect("valid compression");
        for i in 1..=10_000 {
            td.observe(f64::from(i)).expect("observe finite sample");
        }
        let s = td.summary().expect("non-empty summary");
        assert_eq!(s.count, 10_000);
        assert!((s.min - 1.0).abs() < 1e-9);
        assert!((s.max - 10_000.0).abs() < 1e-9);
        assert!((s.p50 - 5_000.5).abs() < 60.0, "p50={}", s.p50);
        assert!((s.p99 - 9_900.5).abs() < 15.0, "p99={}", s.p99);
        assert!((s.p999 - 9_990.5).abs() < 3.0, "p999={}", s.p999);
        let c_len = td.centroid_count();
        assert!(c_len <= 200, "centroids={c_len}");
        let cdf_tail = td.cdf(9_900.0).expect("cdf");
        assert!((cdf_tail - 0.99).abs() < 0.005, "cdf={cdf_tail}");
    }

    #[test]
    fn tdigest_merges_distributed_worker_sketches_and_rejects_nan_or_bad_compression() {
        assert!(TDigestSketch::new(5.0).is_err());
        assert!(TDigestSketch::new(f64::NAN).is_err());

        let mut left = TDigestSketch::new(120.0).unwrap();
        let mut right = TDigestSketch::new(120.0).unwrap();
        for i in 1..=5_000 {
            left.observe(f64::from(i)).unwrap();
            right.observe(f64::from(5_000 + i)).unwrap();
        }
        assert!(left.observe(f64::NAN).is_err());
        assert!(left.observe(f64::INFINITY).is_err());

        left.merge(&right);
        assert_eq!(left.count(), 10_000);
        let p99 = left.quantile(0.99).unwrap();
        assert!((p99 - 9_900.5).abs() < 25.0, "merged p99={p99}");
    }
}
