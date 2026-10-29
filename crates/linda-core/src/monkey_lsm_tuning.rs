//! Dayan, Athanassoulis & Idreos (SIGMOD 2017) `Monkey`
//! — Optimal Navigable Key-Value Store LSM-Tree Bloom Filter Memory Co-Tuner.
//!
//! Allocates exponentially more Bloom bits-per-entry to shallower LSM levels
//! ($p_i = p_{i+1} / T$), minimizing total expected point-lookup false positives $\sum_{i=1}^L R \cdot p_i$
//! for a fixed overall memory budget $M$ (`bits_per_entry`) under both `Leveled` and `Tiered` policies.

use crate::architecture::DomainError;

const LN2_SQUARED: f64 = std::f64::consts::LN_2 * std::f64::consts::LN_2;

/// Compaction merge policy of an LSM-tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LsmMergePolicy {
    /// At most 1 sorted run per level (read-optimized, e.g. RocksDB Leveled).
    Leveled,
    /// Up to `size_ratio - 1` sorted runs per level (write-optimized, e.g. Cassandra Size-Tiered).
    Tiered,
}

/// Optimal `Monkey` Bloom filter allocation for a single LSM level (`1..=levels`).
#[derive(Clone, Debug, PartialEq)]
pub struct LevelBloomAllocation {
    pub level: usize,
    pub runs_in_level: usize,
    pub bits_per_entry: f64,
    pub false_positive_rate: f64,
}

/// SIGMOD 2017 `Monkey` optimal LSM-Tree Bloom filter memory & merge co-tuning planner.
#[derive(Clone, Debug)]
pub struct MonkeyLsmBudgetPlanner {
    size_ratio: usize,
    levels: usize,
    overall_bits_per_entry: f64,
    policy: LsmMergePolicy,
    schedule: Vec<LevelBloomAllocation>,
}

impl MonkeyLsmBudgetPlanner {
    pub fn plan(
        size_ratio: usize,
        levels: usize,
        overall_bits_per_entry: f64,
        policy: LsmMergePolicy,
    ) -> Result<Self, DomainError> {
        if !(2..=64).contains(&size_ratio) {
            return Err(DomainError::validation(
                "monkey_lsm.size_ratio",
                "LSM size_ratio T must be in 2..=64",
            ));
        }
        if !(1..=16).contains(&levels) {
            return Err(DomainError::validation(
                "monkey_lsm.levels",
                "LSM level count L must be in 1..=16",
            ));
        }
        if !overall_bits_per_entry.is_finite() || !(1.0..=32.0).contains(&overall_bits_per_entry) {
            return Err(DomainError::validation(
                "monkey_lsm.bits_per_entry",
                "Overall Bloom memory budget must be finite in 1.0..=32.0 bits/entry",
            ));
        }

        let t_f64 = size_ratio as f64;
        let runs_per_level = match policy {
            LsmMergePolicy::Leveled => 1,
            LsmMergePolicy::Tiered => size_ratio - 1,
        };

        // Normalized entry-count weights w_hat[i] proportional to T^{-(L - 1 - i)} for i in 0..L
        let raw_weights: Vec<f64> = (0..levels)
            .map(|i| t_f64.powi(-((levels - 1 - i) as i32)))
            .collect();
        let weight_sum: f64 = raw_weights.iter().sum();
        let weights: Vec<f64> = raw_weights.into_iter().map(|w| w / weight_sum).collect();

        // Lagrange-multiplier step delta_b = ln(T) / (ln 2)^2 between adjacent levels
        let delta_b = t_f64.ln() / LN2_SQUARED;

        // Solve active prefix 0..active_k where bottom-most active level still receives >= 0 bits
        let mut bits = vec![0.0_f64; levels];
        for active_k in (1..=levels).rev() {
            let prefix_weight_sum: f64 = weights[..active_k].iter().sum();
            let extra_cost: f64 = (0..active_k)
                .map(|i| weights[i] * ((active_k - 1 - i) as f64) * delta_b)
                .sum();
            let base_bk = (overall_bits_per_entry - extra_cost) / prefix_weight_sum;
            if base_bk >= 0.0 || active_k == 1 {
                let clamped_bk = base_bk.max(0.0);
                for (i, slot) in bits.iter_mut().enumerate().take(active_k) {
                    *slot = clamped_bk + ((active_k - 1 - i) as f64) * delta_b;
                }
                break;
            }
        }

        let schedule = bits
            .into_iter()
            .enumerate()
            .map(|(idx, bpe)| {
                let fpr = if bpe <= 0.0 {
                    1.0
                } else {
                    (-LN2_SQUARED * bpe).exp().clamp(1e-15, 1.0)
                };
                LevelBloomAllocation {
                    level: idx + 1,
                    runs_in_level: runs_per_level,
                    bits_per_entry: bpe,
                    false_positive_rate: fpr,
                }
            })
            .collect();

        Ok(Self {
            size_ratio,
            levels,
            overall_bits_per_entry,
            policy,
            schedule,
        })
    }

    pub const fn size_ratio(&self) -> usize {
        self.size_ratio
    }

    pub const fn levels(&self) -> usize {
        self.levels
    }

    pub const fn overall_bits_per_entry(&self) -> f64 {
        self.overall_bits_per_entry
    }

    pub const fn policy(&self) -> LsmMergePolicy {
        self.policy
    }

    pub fn schedule(&self) -> &[LevelBloomAllocation] {
        &self.schedule
    }

    /// Expected worst-case zero-result point-lookup disk I/Os under `Monkey` allocation.
    pub fn expected_zero_result_lookup_ios(&self) -> f64 {
        self.schedule
            .iter()
            .map(|lvl| (lvl.runs_in_level as f64) * lvl.false_positive_rate)
            .sum()
    }

    /// Expected worst-case zero-result point-lookup disk I/Os under naive uniform Bloom allocation.
    pub fn uniform_baseline_lookup_ios(&self) -> f64 {
        let uniform_fpr = (-LN2_SQUARED * self.overall_bits_per_entry).exp();
        let runs = match self.policy {
            LsmMergePolicy::Leveled => 1.0,
            LsmMergePolicy::Tiered => (self.size_ratio - 1) as f64,
        };
        (self.levels as f64) * runs * uniform_fpr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monkey_allocates_monotonically_more_bits_to_upper_levels_and_beats_uniform_lsm_io() {
        let monkey = MonkeyLsmBudgetPlanner::plan(10, 5, 6.0, LsmMergePolicy::Leveled)
            .expect("Monkey T=10 L=5 6bpe Leveled");
        let sched = monkey.schedule();
        assert_eq!(sched.len(), 5);

        for pair in sched.windows(2) {
            assert!(
                pair[0].bits_per_entry > pair[1].bits_per_entry,
                "Monkey violated monotonic bits/entry: {sched:?}"
            );
            assert!(
                pair[0].false_positive_rate < pair[1].false_positive_rate,
                "Monkey violated monotonic FPR decay: {sched:?}"
            );
        }

        let monkey_ios = monkey.expected_zero_result_lookup_ios();
        let uniform_ios = monkey.uniform_baseline_lookup_ios();
        assert!(
            monkey_ios < uniform_ios * 0.55,
            "Monkey ({monkey_ios:.4}) should beat uniform ({uniform_ios:.4}) substantially"
        );
    }

    #[test]
    fn monkey_accounts_for_tiered_runs_per_level_and_validates_parameters() {
        let leveled = MonkeyLsmBudgetPlanner::plan(8, 4, 8.0, LsmMergePolicy::Leveled).unwrap();
        let tiered = MonkeyLsmBudgetPlanner::plan(8, 4, 8.0, LsmMergePolicy::Tiered).unwrap();
        assert_eq!(tiered.schedule()[0].runs_in_level, 7);
        assert!(
            tiered.expected_zero_result_lookup_ios() > leveled.expected_zero_result_lookup_ios()
        );

        assert!(MonkeyLsmBudgetPlanner::plan(1, 4, 8.0, LsmMergePolicy::Leveled).is_err());
        assert!(MonkeyLsmBudgetPlanner::plan(8, 0, 8.0, LsmMergePolicy::Leveled).is_err());
        assert!(MonkeyLsmBudgetPlanner::plan(8, 4, 0.2, LsmMergePolicy::Leveled).is_err());
    }
}
