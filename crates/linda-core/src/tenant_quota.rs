//! Multi-Tenant Resource Quota, Usage Metering & Soft/Hard Spend Governance
//! (`linda_core::tenant_quota`).
//!
//! Provides Clean Architecture contracts (`QuotaGovernancePort`) and a deterministic,
//! lock-contention-minimal `InMemoryTenantQuotaEngine` for SaaS and enterprise platforms:
//! - Per-tier limits (`Starter`, `Business`, `Enterprise`, or custom tiers) across API calls,
//!   storage bytes, active seats, and compute/AI units.
//! - Soft warning thresholds in basis points (`soft_warn_bps`, e.g. `8000` = `80.00%`) so HTTP
//!   gateways can emit early warning headers before hard enforcement (`100%` -> `429 Too Many Requests`).

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Basis-point denominator (`10_000` = `100.00%`).
pub const QUOTA_BPS_SCALE: u16 = 10_000;

/// Default soft warning threshold (`8_000` bps = `80.00%`).
pub const DEFAULT_SOFT_WARN_BPS: u16 = 8_000;

/// Canonical metered resource dimension for multi-tenant quota governance.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum QuotaMetric {
    /// HTTP/gRPC API calls within a billing/rate window.
    ApiRequests,
    /// Persistent blob/database storage bytes.
    StorageBytes,
    /// Concurrent or provisioned active user seats.
    ActiveSeats,
    /// Background job / AI / compute units.
    ComputeUnits,
    /// Domain-specific metered dimension (`[a-z0-9._-]`).
    Custom(String),
}

impl QuotaMetric {
    /// Parses a canonical quota metric identifier.
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let trimmed = raw.trim();
        match trimmed {
            "api_requests" | "api-requests" => Ok(Self::ApiRequests),
            "storage_bytes" | "storage-bytes" => Ok(Self::StorageBytes),
            "active_seats" | "active-seats" => Ok(Self::ActiveSeats),
            "compute_units" | "compute-units" => Ok(Self::ComputeUnits),
            other => {
                if other.is_empty()
                    || other.len() > 64
                    || !other.bytes().all(|b| {
                        b.is_ascii_lowercase()
                            || b.is_ascii_digit()
                            || matches!(b, b'_' | b'-' | b'.')
                    })
                {
                    return Err(DomainError::validation(
                        "quota.metric.invalid",
                        format!("Invalid quota metric key `{other}`"),
                    ));
                }
                Ok(Self::Custom(other.to_owned()))
            }
        }
    }

    /// Canonical storage/wire key for this metric.
    #[must_use]
    pub fn as_key(&self) -> &str {
        match self {
            Self::ApiRequests => "api_requests",
            Self::StorageBytes => "storage_bytes",
            Self::ActiveSeats => "active_seats",
            Self::ComputeUnits => "compute_units",
            Self::Custom(k) => k.as_str(),
        }
    }
}

/// Limit and window specification for a single [`QuotaMetric`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaLimitSpec {
    /// Maximum allowed units within `window_secs` (`>= 1`).
    pub hard_limit: u64,
    /// Soft-warning threshold in basis points (`1..=10_000`).
    pub soft_warn_bps: u16,
    /// Tumbling accounting window in seconds (`>= 1`).
    pub window_secs: u64,
}

impl QuotaLimitSpec {
    /// Validates and builds a quota limit specification.
    pub fn new(hard_limit: u64, soft_warn_bps: u16, window_secs: u64) -> Result<Self, DomainError> {
        if hard_limit == 0 {
            return Err(DomainError::validation(
                "quota.hard_limit.zero",
                "Quota `hard_limit` must be at least 1",
            ));
        }
        if soft_warn_bps == 0 || soft_warn_bps > QUOTA_BPS_SCALE {
            return Err(DomainError::validation(
                "quota.soft_warn_bps.range",
                format!(
                    "Quota `soft_warn_bps` must be in 1..={QUOTA_BPS_SCALE} (got {soft_warn_bps})"
                ),
            ));
        }
        if window_secs == 0 {
            return Err(DomainError::validation(
                "quota.window_secs.zero",
                "Quota `window_secs` must be at least 1 second",
            ));
        }
        Ok(Self {
            hard_limit,
            soft_warn_bps,
            window_secs,
        })
    }

    /// Computes the unit count at which [`QuotaStatus::SoftWarning`] triggers.
    #[must_use]
    pub fn soft_warn_threshold(&self) -> u64 {
        ((u128::from(self.hard_limit) * u128::from(self.soft_warn_bps))
            / u128::from(QUOTA_BPS_SCALE)) as u64
    }
}

/// Named commercial or operational tenant tier plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantTierPlan {
    tier_name: String,
    limits: BTreeMap<String, QuotaLimitSpec>,
}

impl TenantTierPlan {
    /// Creates a new named tier plan.
    pub fn new(tier_name: impl Into<String>) -> Result<Self, DomainError> {
        let tier_name = tier_name.into();
        if tier_name.trim().is_empty() || tier_name.len() > 64 {
            return Err(DomainError::validation(
                "quota.tier.invalid",
                "Tenant tier name must be 1..=64 characters",
            ));
        }
        Ok(Self {
            tier_name,
            limits: BTreeMap::new(),
        })
    }

    /// Registers or replaces a metric limit on this tier plan.
    #[must_use]
    pub fn with_limit(mut self, metric: QuotaMetric, spec: QuotaLimitSpec) -> Self {
        self.limits.insert(metric.as_key().to_owned(), spec);
        self
    }

    /// Returns the tier plan name.
    #[must_use]
    pub fn tier_name(&self) -> &str {
        &self.tier_name
    }

    /// Looks up the limit specification for `metric`.
    #[must_use]
    pub fn limit_for(&self, metric: &QuotaMetric) -> Option<&QuotaLimitSpec> {
        self.limits.get(metric.as_key())
    }
}

/// Outcome category of a tenant quota check/consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaStatus {
    /// Usage is comfortably below the soft-warning threshold.
    Allowed,
    /// Usage crossed `soft_warn_bps` but remains within `hard_limit`.
    SoftWarning,
    /// Requested delta would exceed `hard_limit` (usage was NOT incremented).
    HardExceeded,
}

impl QuotaStatus {
    /// Wire header label (`ALLOWED`, `SOFT_WARNING`, `HARD_EXCEEDED`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "ALLOWED",
            Self::SoftWarning => "SOFT_WARNING",
            Self::HardExceeded => "HARD_EXCEEDED",
        }
    }
}

/// Detailed quota metering decision returned to HTTP/gRPC gateways and use cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaDecision {
    /// Outcome status.
    pub status: QuotaStatus,
    /// Total consumed units in the active window after this check.
    pub consumed: u64,
    /// Configured hard limit for the metric.
    pub hard_limit: u64,
    /// Remaining units before hitting `hard_limit`.
    pub remaining: u64,
    /// Current utilization in basis points (`0..=10_000`).
    pub utilization_bps: u16,
    /// Unix timestamp (seconds) when the current tumbling window resets.
    pub reset_at_secs: u64,
}

impl QuotaDecision {
    /// Converts `HardExceeded` into `Err(DomainError::rate_limited(...))` (`429 Too Many Requests`).
    pub fn into_result(self) -> Result<Self, DomainError> {
        if self.status == QuotaStatus::HardExceeded {
            return Err(DomainError::rate_limited(format!(
                "Tenant quota exceeded ({} / {} units; resets at unix={})",
                self.consumed, self.hard_limit, self.reset_at_secs
            )));
        }
        Ok(self)
    }
}

/// Clean Architecture port for multi-tenant quota governance and usage metering.
pub trait QuotaGovernancePort: Send + Sync {
    /// Atomically attempts to consume `delta` units of `metric` for `tenant_id` at `now_secs`.
    fn check_and_consume(
        &self,
        tenant_id: &str,
        metric: &QuotaMetric,
        delta: u64,
        now_secs: u64,
    ) -> Result<QuotaDecision, DomainError>;
}

type CounterKey = (String, String, u64);

#[derive(Debug)]
struct QuotaEngineState {
    default_tier: String,
    tiers: BTreeMap<String, TenantTierPlan>,
    tenant_tiers: BTreeMap<String, String>,
    counters: BTreeMap<CounterKey, u64>,
}

/// Thread-safe in-memory multi-tenant quota engine.
#[derive(Debug)]
pub struct InMemoryTenantQuotaEngine {
    state: RwLock<QuotaEngineState>,
}

impl InMemoryTenantQuotaEngine {
    /// Creates an engine initialized with `default_plan` as the default tier.
    #[must_use]
    pub fn new(default_plan: TenantTierPlan) -> Self {
        let default_tier = default_plan.tier_name().to_owned();
        let mut tiers = BTreeMap::new();
        tiers.insert(default_tier.clone(), default_plan);
        Self {
            state: RwLock::new(QuotaEngineState {
                default_tier,
                tiers,
                tenant_tiers: BTreeMap::new(),
                counters: BTreeMap::new(),
            }),
        }
    }

    /// Registers an additional commercial tier plan (`pro`, `enterprise`, etc.).
    pub fn register_tier(&self, plan: TenantTierPlan) {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.tiers.insert(plan.tier_name().to_owned(), plan);
    }

    /// Assigns `tenant_id` to `tier_name`.
    pub fn assign_tenant_tier(&self, tenant_id: &str, tier_name: &str) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !guard.tiers.contains_key(tier_name) {
            return Err(DomainError::not_found(
                "quota_tier",
                format!("Unknown tenant quota tier `{tier_name}`"),
            ));
        }
        guard
            .tenant_tiers
            .insert(tenant_id.trim().to_owned(), tier_name.to_owned());
        Ok(())
    }

    /// Returns the default tier identifier.
    #[must_use]
    pub fn default_tier_name(&self) -> String {
        let guard = self
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.default_tier.clone()
    }
}

impl QuotaGovernancePort for InMemoryTenantQuotaEngine {
    fn check_and_consume(
        &self,
        tenant_id: &str,
        metric: &QuotaMetric,
        delta: u64,
        now_secs: u64,
    ) -> Result<QuotaDecision, DomainError> {
        let clean_tenant = tenant_id.trim();
        if clean_tenant.is_empty() {
            return Err(DomainError::validation(
                "quota.tenant.empty",
                "`tenant_id` must not be empty for quota governance",
            ));
        }
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let tier_name = guard
            .tenant_tiers
            .get(clean_tenant)
            .cloned()
            .unwrap_or_else(|| guard.default_tier.clone());
        let spec = guard
            .tiers
            .get(&tier_name)
            .and_then(|plan| plan.limit_for(metric))
            .copied()
            .ok_or_else(|| {
                DomainError::not_found(
                    "quota_metric",
                    format!(
                        "Metric `{}` has no configured quota on tier `{tier_name}`",
                        metric.as_key()
                    ),
                )
            })?;

        let window_start = (now_secs / spec.window_secs) * spec.window_secs;
        let reset_at_secs = window_start.saturating_add(spec.window_secs);
        // Opportunistic cleanup of stale windows when map grows
        if guard.counters.len() > 8_192 {
            guard.counters.retain(|(_, _, win_start), _| {
                win_start.saturating_add(spec.window_secs) > now_secs
            });
        }

        let key = (
            clean_tenant.to_owned(),
            metric.as_key().to_owned(),
            window_start,
        );
        let current = guard.counters.get(&key).copied().unwrap_or(0);
        let proposed = current.saturating_add(delta);

        if proposed > spec.hard_limit {
            let utilization_bps = compute_bps(current, spec.hard_limit);
            return Ok(QuotaDecision {
                status: QuotaStatus::HardExceeded,
                consumed: current,
                hard_limit: spec.hard_limit,
                remaining: spec.hard_limit.saturating_sub(current),
                utilization_bps,
                reset_at_secs,
            });
        }

        guard.counters.insert(key, proposed);
        let utilization_bps = compute_bps(proposed, spec.hard_limit);
        let status = if proposed >= spec.soft_warn_threshold() {
            QuotaStatus::SoftWarning
        } else {
            QuotaStatus::Allowed
        };
        Ok(QuotaDecision {
            status,
            consumed: proposed,
            hard_limit: spec.hard_limit,
            remaining: spec.hard_limit.saturating_sub(proposed),
            utilization_bps,
            reset_at_secs,
        })
    }
}

fn compute_bps(consumed: u64, hard_limit: u64) -> u16 {
    if hard_limit == 0 {
        return QUOTA_BPS_SCALE;
    }
    let raw = (u128::from(consumed) * u128::from(QUOTA_BPS_SCALE)) / u128::from(hard_limit);
    raw.min(u128::from(QUOTA_BPS_SCALE)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_soft_warning_hard_cap_and_window_rollover_per_tenant() {
        let plan = TenantTierPlan::new("standard").unwrap().with_limit(
            QuotaMetric::ApiRequests,
            QuotaLimitSpec::new(100, 8_000, 60).unwrap(),
        );
        let engine = InMemoryTenantQuotaEngine::new(plan);

        let d1 = engine
            .check_and_consume("acme", &QuotaMetric::ApiRequests, 70, 120)
            .unwrap();
        assert_eq!(d1.status, QuotaStatus::Allowed);
        assert_eq!(d1.remaining, 30);

        let d2 = engine
            .check_and_consume("acme", &QuotaMetric::ApiRequests, 15, 130)
            .unwrap();
        assert_eq!(d2.status, QuotaStatus::SoftWarning);
        assert_eq!(d2.consumed, 85);
        assert_eq!(d2.utilization_bps, 8_500);

        let d3 = engine
            .check_and_consume("acme", &QuotaMetric::ApiRequests, 20, 140)
            .unwrap();
        assert_eq!(d3.status, QuotaStatus::HardExceeded);
        assert_eq!(d3.consumed, 85);
        assert!(d3.into_result().is_err());

        // Next 60-second window resets cleanly:
        let d4 = engine
            .check_and_consume("acme", &QuotaMetric::ApiRequests, 20, 180)
            .unwrap();
        assert_eq!(d4.status, QuotaStatus::Allowed);
        assert_eq!(d4.consumed, 20);
    }

    #[test]
    fn custom_enterprise_tier_assignment_isolates_tenant_quotas() {
        let starter = TenantTierPlan::new("starter").unwrap().with_limit(
            QuotaMetric::ComputeUnits,
            QuotaLimitSpec::new(50, DEFAULT_SOFT_WARN_BPS, 3_600).unwrap(),
        );
        let enterprise = TenantTierPlan::new("enterprise").unwrap().with_limit(
            QuotaMetric::ComputeUnits,
            QuotaLimitSpec::new(10_000, 9_000, 3_600).unwrap(),
        );

        let engine = InMemoryTenantQuotaEngine::new(starter);
        engine.register_tier(enterprise);
        engine.assign_tenant_tier("globex", "enterprise").unwrap();

        assert_eq!(
            engine
                .check_and_consume("globex", &QuotaMetric::ComputeUnits, 500, 1_000)
                .unwrap()
                .status,
            QuotaStatus::Allowed
        );
        assert_eq!(
            engine
                .check_and_consume("small-co", &QuotaMetric::ComputeUnits, 60, 1_000)
                .unwrap()
                .status,
            QuotaStatus::HardExceeded
        );
    }
}
