//! Multi-Armed Bandit (`MAB`) Adaptive Endpoint & Canary Router (`ThompsonBetaRouter`).
//!
//! Combines Bayesian conjugate **Beta($\alpha_i, \beta_i$) Thompson Sampling** (using a
//! pure-`std` Marsaglia-Tsang Gamma($\alpha, 1$) sampler over SplitMix64) with
//! exponential non-stationary forgetting (`decay_factor` $\gamma \in (0.5, 1.0]$)
//! and deterministic **UCB1** ($\hat{\mu}_i + c \sqrt{\ln N / n_i}$) exploration
//! to route traffic away from degraded replicas/models in real time.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::RwLock;

#[inline]
fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn next_open_unit_f64(state: &mut u64) -> f64 {
    let bits = (next_u64(state) >> 11) | 1;
    (bits as f64) * (1.0 / ((1_u64 << 53) as f64))
}

#[inline]
fn sample_standard_normal(state: &mut u64) -> f64 {
    let u1 = next_open_unit_f64(state);
    let u2 = next_open_unit_f64(state);
    (-2.0 * u1.ln()).sqrt() * (TAU * u2).cos()
}

/// Marsaglia & Tsang (ACM TOMS 2000) Gamma(`shape`, 1.0) sampler with Ahrens-Dieter boost.
fn sample_gamma_unit(shape: f64, state: &mut u64) -> f64 {
    let clamped = shape.max(0.05);
    if clamped < 1.0 {
        let boosted = sample_gamma_unit(clamped + 1.0, state);
        let u = next_open_unit_f64(state);
        return boosted * u.powf(1.0 / clamped);
    }
    let d = clamped - (1.0 / 3.0);
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let z = sample_standard_normal(state);
        let v_root = 1.0 + c * z;
        if v_root <= 0.0 {
            continue;
        }
        let v = v_root * v_root * v_root;
        let u = next_open_unit_f64(state);
        if u < 1.0 - 0.0331 * (z * z) * (z * z) || u.ln() < 0.5 * z * z + d * (1.0 - v + v.ln()) {
            return d * v;
        }
    }
}

fn sample_beta(alpha: f64, beta: f64, state: &mut u64) -> f64 {
    let x = sample_gamma_unit(alpha, state);
    let y = sample_gamma_unit(beta, state);
    let denom = x + y;
    if denom <= 0.0 {
        0.5
    } else {
        x / denom
    }
}

/// Posterior statistics for a single candidate route, model, or canary arm.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmPosteriorStats {
    pub arm_id: String,
    pub alpha: f64,
    pub beta: f64,
    pub total_pulls: u64,
    pub ewma_latency_ms: f64,
}

impl ArmPosteriorStats {
    /// Posterior mean success probability $\mathbb{E}[\theta_i] = \alpha_i / (\alpha_i + \beta_i)$.
    pub fn posterior_mean(&self) -> f64 {
        let denom = self.alpha + self.beta;
        if denom <= 0.0 {
            0.5
        } else {
            self.alpha / denom
        }
    }
}

#[derive(Debug)]
struct RouterState {
    arms: BTreeMap<String, ArmPosteriorStats>,
    rng_state: u64,
    total_decisions: u64,
}

/// Thread-safe Thompson Sampling + UCB1 adaptive router with non-stationary decay.
#[derive(Debug)]
pub struct ThompsonBetaRouter {
    decay_factor: f64,
    ucb_exploration_c: f64,
    latency_sla_ms: f64,
    inner: RwLock<RouterState>,
}

impl ThompsonBetaRouter {
    /// Creates a new adaptive bandit router over non-empty `arm_ids`.
    pub fn new(
        arm_ids: &[String],
        decay_factor: f64,
        ucb_exploration_c: f64,
        latency_sla_ms: f64,
        seed: u64,
    ) -> Result<Self, DomainError> {
        if arm_ids.is_empty() {
            return Err(DomainError::validation(
                "empty_bandit_arms",
                "ThompsonBetaRouter requires at least one candidate arm",
            ));
        }
        if !(0.5..=1.0).contains(&decay_factor) {
            return Err(DomainError::validation(
                "invalid_bandit_decay",
                "Bandit `decay_factor` must be within `[0.5, 1.0]`",
            ));
        }
        if !(0.0..=10.0).contains(&ucb_exploration_c) {
            return Err(DomainError::validation(
                "invalid_ucb_exploration",
                "Bandit `ucb_exploration_c` must be within `[0.0, 10.0]`",
            ));
        }
        if !latency_sla_ms.is_finite() || latency_sla_ms <= 0.0 {
            return Err(DomainError::validation(
                "invalid_latency_sla",
                "Bandit `latency_sla_ms` must be finite and strictly positive",
            ));
        }

        let mut arms = BTreeMap::new();
        for raw in arm_ids {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(DomainError::validation(
                    "blank_bandit_arm",
                    "Bandit arm identifier must not be blank",
                ));
            }
            arms.insert(
                trimmed.to_owned(),
                ArmPosteriorStats {
                    arm_id: trimmed.to_owned(),
                    alpha: 1.0,
                    beta: 1.0,
                    total_pulls: 0,
                    ewma_latency_ms: 0.0,
                },
            );
        }

        Ok(Self {
            decay_factor,
            ucb_exploration_c,
            latency_sla_ms,
            inner: RwLock::new(RouterState {
                arms,
                rng_state: seed ^ 0xA5A5_5A5A_F00D_CAFE,
                total_decisions: 0,
            }),
        })
    }

    fn latency_utility_multiplier(&self, ewma_ms: f64) -> f64 {
        if ewma_ms <= self.latency_sla_ms || ewma_ms <= 0.0 {
            1.0
        } else {
            (self.latency_sla_ms / ewma_ms).clamp(0.05, 1.0)
        }
    }

    /// Samples $\theta_i \sim \text{Beta}(\alpha_i, \beta_i)$ penalized by SLA latency excess and returns the winning arm.
    pub fn sample_thompson_arm(&self) -> String {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut best_arm = String::new();
        let mut best_score = f64::NEG_INFINITY;

        let entries: Vec<(String, f64, f64, f64)> = guard
            .arms
            .values()
            .map(|a| (a.arm_id.clone(), a.alpha, a.beta, a.ewma_latency_ms))
            .collect();

        for (arm_id, alpha, beta, ewma_ms) in entries {
            let theta = sample_beta(alpha, beta, &mut guard.rng_state);
            let score = theta * self.latency_utility_multiplier(ewma_ms);
            if score > best_score {
                best_score = score;
                best_arm = arm_id;
            }
        }
        best_arm
    }

    /// Deterministic Upper Confidence Bound (`UCB1`) arm selection for auditable canary gates.
    pub fn select_ucb1_arm(&self) -> String {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for arm in guard.arms.values() {
            if arm.total_pulls == 0 {
                return arm.arm_id.clone();
            }
        }

        let total_n = (guard.total_decisions.max(1)) as f64;
        let mut best_arm = String::new();
        let mut best_ucb = f64::NEG_INFINITY;
        for arm in guard.arms.values() {
            let exploit =
                arm.posterior_mean() * self.latency_utility_multiplier(arm.ewma_latency_ms);
            let explore = self.ucb_exploration_c * (total_n.ln() / (arm.total_pulls as f64)).sqrt();
            let ucb = exploit + explore;
            if ucb > best_ucb {
                best_ucb = ucb;
                best_arm.clone_from(&arm.arm_id);
            }
        }
        best_arm
    }

    /// Records an outcome (`success` and observed `latency_ms`) with exponential forgetting.
    pub fn record_outcome(
        &self,
        arm_id: &str,
        success: bool,
        latency_ms: f64,
    ) -> Result<ArmPosteriorStats, DomainError> {
        let clean_ms = latency_ms.max(0.0);
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(arm) = guard.arms.get_mut(arm_id) else {
            return Err(DomainError::not_found("bandit_arm", arm_id));
        };

        arm.alpha = 1.0 + (arm.alpha - 1.0) * self.decay_factor;
        arm.beta = 1.0 + (arm.beta - 1.0) * self.decay_factor;
        if success && clean_ms <= self.latency_sla_ms {
            arm.alpha += 1.0;
        } else if success {
            arm.alpha += 0.35;
            arm.beta += 0.65;
        } else {
            arm.beta += 1.0;
        }
        arm.ewma_latency_ms = if arm.total_pulls == 0 {
            clean_ms
        } else {
            0.2 * clean_ms + 0.8 * arm.ewma_latency_ms
        };
        arm.total_pulls += 1;
        let updated = arm.clone();
        guard.total_decisions += 1;
        Ok(updated)
    }

    /// Snapshot of all registered arm posteriors sorted by `arm_id`.
    pub fn snapshot(&self) -> Vec<ArmPosteriorStats> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.arms.values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thompson_sampling_converges_onto_healthy_low_latency_arm_over_degraded_canary() {
        let arms = vec![
            "canary-v2-degraded".to_owned(),
            "primary-v1-healthy".to_owned(),
            "secondary-v1-slow".to_owned(),
        ];
        let router = ThompsonBetaRouter::new(&arms, 0.995, 1.414, 100.0, 0xCAFE_BABE_1234_5678)
            .expect("valid bandit router");

        for _ in 0..80 {
            router
                .record_outcome("primary-v1-healthy", true, 12.0)
                .expect("primary outcome");
            router
                .record_outcome("canary-v2-degraded", false, 240.0)
                .expect("canary outcome");
            router
                .record_outcome("secondary-v1-slow", true, 180.0)
                .expect("secondary outcome");
        }

        let mut healthy_wins = 0usize;
        for _ in 0..100 {
            if router.sample_thompson_arm() == "primary-v1-healthy" {
                healthy_wins += 1;
            }
        }
        assert!(
            healthy_wins >= 85,
            "expected Thompson sampling to pick healthy primary >=85%, got {healthy_wins}%"
        );
        assert_eq!(router.select_ucb1_arm(), "primary-v1-healthy");
    }

    #[test]
    fn bandit_router_adapts_under_exponential_decay_and_validates_parameters() {
        let arms = vec!["eu-west-1".to_owned(), "eu-central-1".to_owned()];
        let router =
            ThompsonBetaRouter::new(&arms, 0.90, 1.0, 150.0, 42).expect("valid decaying router");

        // Initially eu-west-1 wins, then suffers an outage while eu-central-1 recovers
        for _ in 0..30 {
            router.record_outcome("eu-west-1", true, 15.0).unwrap();
            router.record_outcome("eu-central-1", false, 300.0).unwrap();
        }
        for _ in 0..50 {
            router.record_outcome("eu-west-1", false, 450.0).unwrap();
            router.record_outcome("eu-central-1", true, 18.0).unwrap();
        }

        let snap = router.snapshot();
        let west = snap.iter().find(|s| s.arm_id == "eu-west-1").unwrap();
        let central = snap.iter().find(|s| s.arm_id == "eu-central-1").unwrap();
        assert!(central.posterior_mean() > west.posterior_mean());
        assert_eq!(router.select_ucb1_arm(), "eu-central-1");

        // Reject invalid parameters or unknown arm
        assert!(ThompsonBetaRouter::new(&[], 0.99, 1.0, 100.0, 1).is_err());
        assert!(ThompsonBetaRouter::new(&arms, 0.20, 1.0, 100.0, 1).is_err());
        assert!(router.record_outcome("unknown-arm", true, 10.0).is_err());
    }
}
