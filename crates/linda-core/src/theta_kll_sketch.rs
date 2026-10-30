//! Karnin, Lang & Liberty (FOCS 2016) `KLL` Optimal Streaming Quantile Sketch
//! + Apache DataSketches `Theta` Framework Set-Algebra Cardinality Engine ($A \cup B$, $A \cap B$, $A \setminus B$).

use crate::architecture::DomainError;
use std::collections::BTreeSet;

fn hash_theta_64(item: &str) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325_u64;
    for &b in item.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    let mut z = h.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Sub-linear `Theta` (KMV hash-threshold) sketch supporting Union, Intersection, and A-not-B.
#[derive(Clone, Debug)]
pub struct ThetaSketch {
    nominal_entries_k: usize,
    theta: u64,
    hashes: BTreeSet<u64>,
}

impl ThetaSketch {
    pub fn new(nominal_entries_k: usize) -> Result<Self, DomainError> {
        if !(32..=1_048_576).contains(&nominal_entries_k) || !nominal_entries_k.is_power_of_two() {
            return Err(DomainError::validation(
                "theta_nominal_entries_k",
                "ThetaSketch nominal_entries_k must be a power of two in 32..=1_048_576",
            ));
        }
        Ok(Self {
            nominal_entries_k,
            theta: u64::MAX,
            hashes: BTreeSet::new(),
        })
    }

    pub const fn nominal_entries_k(&self) -> usize {
        self.nominal_entries_k
    }

    pub fn retained_count(&self) -> usize {
        self.hashes.len()
    }

    pub const fn theta(&self) -> u64 {
        self.theta
    }

    pub fn insert(&mut self, item: &str) {
        if item.is_empty() {
            return;
        }
        let h = hash_theta_64(item);
        if h >= self.theta || self.hashes.contains(&h) {
            return;
        }
        self.hashes.insert(h);
        if self.hashes.len() > self.nominal_entries_k {
            if let Some(evicted_max) = self.hashes.pop_last() {
                self.theta = evicted_max;
            }
        }
    }

    fn scale_estimate(count_below_theta: usize, theta: u64) -> f64 {
        if theta == u64::MAX {
            count_below_theta as f64
        } else {
            (count_below_theta as f64) * ((u64::MAX as f64) / (theta as f64))
        }
    }

    pub fn estimate_cardinality(&self) -> f64 {
        Self::scale_estimate(self.hashes.len(), self.theta)
    }

    pub fn union(&self, other: &Self) -> Self {
        let k = self.nominal_entries_k.min(other.nominal_entries_k);
        let mut theta_u = self.theta.min(other.theta);
        let mut combined: BTreeSet<u64> = self
            .hashes
            .iter()
            .chain(other.hashes.iter())
            .copied()
            .filter(|&h| h < theta_u)
            .collect();
        while combined.len() > k {
            if let Some(evicted) = combined.pop_last() {
                theta_u = evicted;
            }
        }
        Self {
            nominal_entries_k: k,
            theta: theta_u,
            hashes: combined,
        }
    }

    pub fn estimate_intersection(&self, other: &Self) -> f64 {
        let theta_i = self.theta.min(other.theta);
        let hits = self
            .hashes
            .range(..theta_i)
            .filter(|h| other.hashes.contains(h))
            .count();
        Self::scale_estimate(hits, theta_i)
    }

    pub fn estimate_difference_a_not_b(&self, other: &Self) -> f64 {
        let theta_d = self.theta.min(other.theta);
        let hits = self
            .hashes
            .range(..theta_d)
            .filter(|h| !other.hashes.contains(h))
            .count();
        Self::scale_estimate(hits, theta_d)
    }
}

/// Karnin, Lang & Liberty (FOCS 2016) `KLL` optimal streaming quantile & rank compactor sketch.
#[derive(Clone, Debug)]
pub struct KllQuantileSketch {
    k: usize,
    count: u64,
    levels: Vec<Vec<f64>>,
    compactions: Vec<u64>,
}

impl KllQuantileSketch {
    pub fn new(k: usize) -> Result<Self, DomainError> {
        if !(16..=65_536).contains(&k) {
            return Err(DomainError::validation(
                "kll_k",
                "KllQuantileSketch parameter k must be in 16..=65536",
            ));
        }
        Ok(Self {
            k,
            count: 0,
            levels: vec![Vec::with_capacity(k)],
            compactions: vec![0],
        })
    }

    pub const fn k(&self) -> usize {
        self.k
    }

    pub const fn count(&self) -> u64 {
        self.count
    }

    pub fn retained_items(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }

    fn level_capacity(&self, lvl: usize, num_levels: usize) -> usize {
        let dist_from_top = (num_levels - 1).saturating_sub(lvl) as i32;
        ((self.k as f64) * (2.0_f64 / 3.0_f64).powi(dist_from_top))
            .ceil()
            .max(2.0) as usize
    }

    fn compact_if_needed(&mut self) {
        let max_total = self.k * 3;
        while self.retained_items() > max_total {
            let h = self.levels.len();
            let mut target_lvl = 0;
            for lvl in 0..h {
                if self.levels[lvl].len() >= self.level_capacity(lvl, h)
                    && self.levels[lvl].len() >= 2
                {
                    target_lvl = lvl;
                    break;
                }
            }
            if self.levels[target_lvl].len() < 2 {
                if let Some(pos) = self.levels.iter().position(|v| v.len() >= 2) {
                    target_lvl = pos;
                } else {
                    break;
                }
            }
            if target_lvl + 1 >= self.levels.len() {
                self.levels.push(Vec::new());
                self.compactions.push(0);
            }
            self.levels[target_lvl].sort_by(f64::total_cmp);
            let parity = (self.compactions[target_lvl] & 1) as usize;
            self.compactions[target_lvl] += 1;
            let promoted: Vec<f64> = self.levels[target_lvl]
                .iter()
                .skip(parity)
                .step_by(2)
                .copied()
                .collect();
            self.levels[target_lvl].clear();
            self.levels[target_lvl + 1].extend(promoted);
        }
    }

    pub fn update(&mut self, value: f64) -> Result<(), DomainError> {
        if !value.is_finite() {
            return Err(DomainError::validation(
                "kll_value",
                "KllQuantileSketch sample must be a finite f64",
            ));
        }
        self.count += 1;
        self.levels[0].push(value);
        if self.levels[0].len() >= self.k {
            self.compact_if_needed();
        }
        Ok(())
    }

    pub fn merge(&mut self, other: &Self) {
        if other.count == 0 {
            return;
        }
        self.count += other.count;
        if self.levels.len() < other.levels.len() {
            self.levels.resize_with(other.levels.len(), Vec::new);
            self.compactions.resize(other.levels.len(), 0);
        }
        for (lvl, items) in other.levels.iter().enumerate() {
            self.levels[lvl].extend_from_slice(items);
        }
        self.compact_if_needed();
    }

    pub fn quantile(&self, phi: f64) -> Option<f64> {
        if self.count == 0 || !(0.0..=1.0).contains(&phi) {
            return None;
        }
        let mut weighted: Vec<(f64, u64)> = Vec::with_capacity(self.retained_items());
        let mut total_w = 0_u64;
        for (lvl, items) in self.levels.iter().enumerate() {
            let w = 1_u64 << lvl.min(62);
            for &x in items {
                weighted.push((x, w));
                total_w = total_w.saturating_add(w);
            }
        }
        weighted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let target = ((phi * (total_w as f64)).ceil() as u64).clamp(1, total_w);
        let mut acc = 0_u64;
        for (val, w) in weighted {
            acc = acc.saturating_add(w);
            if acc >= target {
                return Some(val);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theta_sketch_estimates_union_intersection_and_difference_with_bounded_error() {
        let mut s_web = ThetaSketch::new(1024).expect("k=1024 Theta sketch");
        let mut s_mobile = ThetaSketch::new(1024).expect("k=1024 Theta sketch");

        for id in 0..3_000 {
            s_web.insert(&format!("user:{id}"));
        }
        for id in 2_000..5_000 {
            s_mobile.insert(&format!("user:{id}"));
        }

        let union = s_web.union(&s_mobile).estimate_cardinality();
        let inter = s_web.estimate_intersection(&s_mobile);
        let diff = s_web.estimate_difference_a_not_b(&s_mobile);

        assert!((4_500.0..=5_500.0).contains(&union), "union={union}");
        assert!((800.0..=1_200.0).contains(&inter), "inter={inter}");
        assert!((1_700.0..=2_300.0).contains(&diff), "diff={diff}");
        assert!(ThetaSketch::new(100).is_err());
    }

    #[test]
    fn kll_compactor_bounds_memory_and_accurately_estimates_merged_stream_quantiles() {
        let mut left = KllQuantileSketch::new(128).expect("k=128 KLL");
        let mut right = KllQuantileSketch::new(128).expect("k=128 KLL");
        for i in 1..=2_500 {
            left.update(i as f64).unwrap();
        }
        for i in 2_501..=5_000 {
            right.update(i as f64).unwrap();
        }
        left.merge(&right);
        assert_eq!(left.count(), 5_000);
        assert!(left.retained_items() < 900);

        let p50 = left.quantile(0.50).expect("median");
        let p99 = left.quantile(0.99).expect("p99");
        assert!((2_350.0..=2_650.0).contains(&p50), "p50={p50}");
        assert!((4_850.0..=5_000.0).contains(&p99), "p99={p99}");
        assert!(left.update(f64::NAN).is_err());
    }
}
