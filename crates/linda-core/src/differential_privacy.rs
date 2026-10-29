//! $(\epsilon, \delta)$-Differential Privacy Budget Accountant & Calibrated Laplace/Gaussian Noise
//! (Dwork-McSherry-Nissim-Smith *TCC 2006* — `differential_privacy`).
//!
//! Enforces strict per-tenant sequential $(\epsilon, \delta)$ privacy-loss budgets and perturbs
//! aggregate SQL/telemetry answers with calibrated Laplace($\Delta_1 f / \epsilon$) or Gaussian
//! $\mathcal{N}(0, \sigma^2)$ noise so single-individual membership cannot be inferred.

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::RwLock;

use crate::architecture::DomainError;

/// Receipt returned after charging a tenant's $(\epsilon, \delta)$ privacy budget and adding noise.
#[derive(Clone, Debug, PartialEq)]
pub struct DpQueryReceipt {
    pub noisy_value: f64,
    pub scale_parameter: f64,
    pub remaining_epsilon: f64,
    pub remaining_delta: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct SpentBudget {
    epsilon: f64,
    delta: f64,
}

/// Multi-tenant $(\epsilon, \delta)$-Differential Privacy budget accountant & noise generator.
#[derive(Debug)]
pub struct PrivacyBudgetAccountant {
    max_epsilon: f64,
    max_delta: f64,
    ledger: RwLock<BTreeMap<String, SpentBudget>>,
}

impl PrivacyBudgetAccountant {
    /// Creates a validated [`PrivacyBudgetAccountant`] (`max_epsilon` in `(0.0, 100.0]`,
    /// `max_delta` in `[0.0, 0.1)`).
    pub fn new(max_epsilon: f64, max_delta: f64) -> Result<Self, DomainError> {
        let eps_ok = max_epsilon.is_finite() && max_epsilon > 0.0 && max_epsilon <= 100.0;
        let del_ok = max_delta.is_finite() && (0.0..0.1).contains(&max_delta);
        if !eps_ok || !del_ok {
            return Err(DomainError::validation(
                "dp.invalid_budget_cap",
                "Expected max_epsilon in (0.0, 100.0] and max_delta in [0.0, 0.1)",
            ));
        }
        Ok(Self {
            max_epsilon,
            max_delta,
            ledger: RwLock::new(BTreeMap::new()),
        })
    }

    pub const fn max_epsilon(&self) -> f64 {
        self.max_epsilon
    }

    pub const fn max_delta(&self) -> f64 {
        self.max_delta
    }

    /// Charges `epsilon` (pure $\epsilon$-DP, $\delta = 0$) for `tenant_id` and perturbs `true_value`
    /// with calibrated Laplace($\Delta_1 f / \epsilon$) noise.
    pub fn apply_laplace_mechanism(
        &self,
        tenant_id: &str,
        true_value: f64,
        l1_sensitivity: f64,
        epsilon: f64,
        nonce_seed: u64,
    ) -> Result<DpQueryReceipt, DomainError> {
        if !true_value.is_finite()
            || !l1_sensitivity.is_finite()
            || l1_sensitivity <= 0.0
            || !epsilon.is_finite()
            || epsilon <= 0.0
        {
            return Err(DomainError::validation(
                "dp.invalid_laplace_params",
                "l1_sensitivity and epsilon must be positive finite numbers",
            ));
        }
        let (rem_eps, rem_delta) = self.charge_tenant_budget(tenant_id, epsilon, 0.0)?;
        let b = l1_sensitivity / epsilon;
        let (u1, _) = splitmix_uniform_pair(nonce_seed);
        let centered = u1 - 0.5;
        let sign = if centered < 0.0 { -1.0 } else { 1.0 };
        let noise = -b * sign * (1.0 - 2.0 * centered.abs()).ln();
        Ok(DpQueryReceipt {
            noisy_value: true_value + noise,
            scale_parameter: b,
            remaining_epsilon: rem_eps,
            remaining_delta: rem_delta,
        })
    }

    /// Charges $(\epsilon, \delta)$ for `tenant_id` ($\epsilon \in (0, 1)$) and perturbs `true_value`
    /// with calibrated Gaussian $\sigma = \Delta_2 f \sqrt{2 \ln(1.25 / \delta)} / \epsilon$ noise.
    pub fn apply_gaussian_mechanism(
        &self,
        tenant_id: &str,
        true_value: f64,
        l2_sensitivity: f64,
        epsilon: f64,
        delta: f64,
        nonce_seed: u64,
    ) -> Result<DpQueryReceipt, DomainError> {
        let inputs_ok = true_value.is_finite()
            && l2_sensitivity.is_finite()
            && l2_sensitivity > 0.0
            && epsilon.is_finite()
            && epsilon > 0.0
            && epsilon < 1.0
            && delta.is_finite()
            && delta > 0.0
            && delta < 0.1;
        if !inputs_ok {
            return Err(DomainError::validation(
                "dp.invalid_gaussian_params",
                "Gaussian mechanism requires l2_sensitivity > 0, epsilon in (0, 1), and delta in (0, 0.1)",
            ));
        }
        let (rem_eps, rem_delta) = self.charge_tenant_budget(tenant_id, epsilon, delta)?;
        let sigma = l2_sensitivity * (2.0 * (1.25 / delta).ln()).sqrt() / epsilon;
        let (u1, u2) = splitmix_uniform_pair(nonce_seed);
        let z0 = (-2.0 * u1.ln()).sqrt() * (TAU * u2).cos();
        Ok(DpQueryReceipt {
            noisy_value: true_value + sigma * z0,
            scale_parameter: sigma,
            remaining_epsilon: rem_eps,
            remaining_delta: rem_delta,
        })
    }

    fn charge_tenant_budget(
        &self,
        tenant_id: &str,
        eps: f64,
        del: f64,
    ) -> Result<(f64, f64), DomainError> {
        let tid = tenant_id.trim();
        if tid.is_empty() || tid.len() > 128 {
            return Err(DomainError::validation(
                "dp.invalid_tenant",
                "tenant_id must be 1..=128 non-blank characters",
            ));
        }
        let mut guard = self
            .ledger
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = guard.entry(tid.to_owned()).or_default();
        let next_eps = entry.epsilon + eps;
        let next_del = entry.delta + del;
        if next_eps > self.max_epsilon + 1e-12 || next_del > self.max_delta + 1e-15 {
            return Err(DomainError::rate_limited(format!(
                "Differential privacy budget exhausted for tenant `{tid}`"
            )));
        }
        entry.epsilon = next_eps;
        entry.delta = next_del;
        Ok((
            (self.max_epsilon - next_eps).max(0.0),
            (self.max_delta - next_del).max(0.0),
        ))
    }
}

/// Maps `seed` into two open-interval uniform variates $(u_1, u_2) \in (0, 1)^2$.
fn splitmix_uniform_pair(seed: u64) -> (f64, f64) {
    let mix = |mut x: u64| -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    };
    let a = mix(seed ^ 0xA5A5_5A5A_F0F0_0F0F);
    let b = mix(a.wrapping_add(1));
    let denom = (1_u64 << 53) as f64;
    let u1 = (((a >> 11) | 1) as f64) / denom;
    let u2 = (((b >> 11) | 1) as f64) / denom;
    (u1.clamp(1e-15, 1.0 - 1e-15), u2.clamp(1e-15, 1.0 - 1e-15))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_per_tenant_epsilon_delta_composition_budget_and_calibrates_laplace_gaussian_scales()
    {
        let acct = PrivacyBudgetAccountant::new(1.0, 1e-4).expect("valid DP accountant");
        let r1 = acct
            .apply_laplace_mechanism("tenant-hospital-a", 1_500.0, 1.0, 0.4, 42)
            .expect("laplace query 1");
        assert!((r1.scale_parameter - 2.5).abs() < 1e-9);
        assert!((r1.remaining_epsilon - 0.6).abs() < 1e-9);
        assert!(r1.noisy_value.is_finite());

        let r2 = acct
            .apply_gaussian_mechanism("tenant-hospital-a", 1_500.0, 1.0, 0.5, 5e-5, 99)
            .expect("gaussian query 2");
        assert!(r2.scale_parameter > 8.0);
        assert!((r2.remaining_epsilon - 0.1).abs() < 1e-9);
        assert!((r2.remaining_delta - 5e-5).abs() < 1e-12);

        let exhausted = acct.apply_laplace_mechanism("tenant-hospital-a", 100.0, 1.0, 0.2, 7);
        assert!(exhausted.is_err());
    }

    #[test]
    fn validates_accountant_and_query_sensitivity_bounds() {
        assert!(PrivacyBudgetAccountant::new(0.0, 1e-5).is_err());
        assert!(PrivacyBudgetAccountant::new(1.0, 0.5).is_err());
        let acct = PrivacyBudgetAccountant::new(2.0, 1e-4).unwrap();
        assert!(acct.apply_laplace_mechanism("", 10.0, 1.0, 0.5, 1).is_err());
        assert!(acct
            .apply_laplace_mechanism("t1", 10.0, -1.0, 0.5, 1)
            .is_err());
        assert!(acct
            .apply_gaussian_mechanism("t1", 10.0, 1.0, 1.2, 1e-5, 1)
            .is_err());
    }
}
