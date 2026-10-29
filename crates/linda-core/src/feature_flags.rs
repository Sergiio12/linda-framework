//! Deterministic feature flags, progressive canary rollouts, and time-windowed
//! toggles for Clean Architecture use cases (`linda.features.<key>.*`).
//!
//! Evaluations are lock-free on atomic counters and use 64-bit FNV-1a + Murmur3
//! avalanche finalization (`0..10_000` basis points) so sticky actor/tenant
//! rollouts produce identical decisions across cluster nodes without external I/O.

use crate::architecture::{Clock, ExecutionContext, SystemClock};
use crate::Environment;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

/// Configuration prefix read by [`FeatureFlagRegistry::from_environment`].
pub const FEATURE_FLAGS_PREFIX: &str = "linda.features.";

/// Maximum basis points representing a `100.00%` rollout.
pub const MAX_ROLLOUT_BPS: u16 = 10_000;

/// Errors raised when parsing or registering feature flag definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureFlagError {
    /// Empty or malformed feature flag key.
    InvalidKey(String),
    /// Rollout basis points outside `0..=10_000` or non-numeric.
    InvalidRolloutBps { key: String, value: String },
    /// Boolean flag value was neither `true`/`1`/`yes`/`on` nor `false`/`0`/`no`/`off`.
    InvalidBoolean { key: String, value: String },
    /// Unix millisecond timestamp failed to parse as `u64`.
    InvalidTimestamp { key: String, value: String },
}

impl fmt::Display for FeatureFlagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey(key) => write!(
                f,
                "invalid feature flag key `{key}` (expected ASCII letters, digits, `-`, `_`, or `.`)"
            ),
            Self::InvalidRolloutBps { key, value } => write!(
                f,
                "invalid rollout basis points `{value}` for `{key}` (expected integer in 0..=10000)"
            ),
            Self::InvalidBoolean { key, value } => {
                write!(f, "invalid boolean `{value}` for `{key}`")
            }
            Self::InvalidTimestamp { key, value } => {
                write!(f, "invalid Unix millisecond timestamp `{value}` for `{key}`")
            }
        }
    }
}

impl std::error::Error for FeatureFlagError {}

/// Primary rollout rule governing a [`FeatureFlag`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolloutRule {
    /// Global kill-switch: always evaluates to `false`, overriding allowlists.
    Disabled,
    /// Enabled for `100%` of eligible requests.
    Enabled,
    /// Enabled for `basis_points / 100.0%` (`0..=10_000`) of deterministic sticky buckets.
    Percentage { basis_points: u16 },
}

impl RolloutRule {
    /// Creates a validated percentage rollout rule in basis points (`2500` = `25.00%`).
    pub fn percentage_bps(flag_key: &str, basis_points: u16) -> Result<Self, FeatureFlagError> {
        if basis_points > MAX_ROLLOUT_BPS {
            return Err(FeatureFlagError::InvalidRolloutBps {
                key: flag_key.to_owned(),
                value: basis_points.to_string(),
            });
        }
        Ok(Self::Percentage { basis_points })
    }
}

/// Reason explaining why [`FeatureFlagRegistry::evaluate`] returned `true` or `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluationReason {
    /// Flag key is not registered in the [`FeatureFlagRegistry`].
    UnknownFlag,
    /// Flag rule is [`RolloutRule::Disabled`] (kill-switch).
    Disabled,
    /// Current clock timestamp falls outside `[not_before_millis, not_after_millis]`.
    OutsideTimeWindow,
    /// Active environment profiles do not intersect `required_profiles`.
    ProfileMismatch,
    /// Principal `actor` matched `allowed_actors`.
    AllowedActor,
    /// Principal `tenant` matched `allowed_tenants`.
    AllowedTenant,
    /// Principal `roles` intersected `allowed_roles`.
    AllowedRole,
    /// Flag rule is [`RolloutRule::Enabled`].
    EnabledRule,
    /// Sticky rollout bucket fell below `basis_points`.
    PercentageIncluded,
    /// Sticky rollout bucket was greater than or equal to `basis_points`.
    PercentageExcluded,
}

impl EvaluationReason {
    /// Machine-readable reason identifier for telemetry and audit logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownFlag => "unknown_flag",
            Self::Disabled => "disabled",
            Self::OutsideTimeWindow => "outside_time_window",
            Self::ProfileMismatch => "profile_mismatch",
            Self::AllowedActor => "allowed_actor",
            Self::AllowedTenant => "allowed_tenant",
            Self::AllowedRole => "allowed_role",
            Self::EnabledRule => "enabled_rule",
            Self::PercentageIncluded => "percentage_included",
            Self::PercentageExcluded => "percentage_excluded",
        }
    }
}

/// Structured evaluation decision for a single feature flag lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureEvaluation {
    /// Evaluated feature flag key.
    pub flag_key: String,
    /// Resulting decision (`true` = feature active).
    pub enabled: bool,
    /// Exact rule branch that produced [`Self::enabled`].
    pub reason: EvaluationReason,
    /// Deterministic bucket (`0..=9_999`) when a percentage rule was evaluated.
    pub bucket_bps: Option<u16>,
}

/// Declarative definition of an enterprise feature flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureFlag {
    key: String,
    description: String,
    rule: RolloutRule,
    allowed_tenants: BTreeSet<String>,
    allowed_actors: BTreeSet<String>,
    allowed_roles: BTreeSet<String>,
    required_profiles: BTreeSet<String>,
    not_before_millis: Option<u64>,
    not_after_millis: Option<u64>,
}

impl FeatureFlag {
    /// Constructs a validated feature flag definition.
    pub fn new(key: impl Into<String>, rule: RolloutRule) -> Result<Self, FeatureFlagError> {
        let key = key.into();
        validate_flag_key(&key)?;
        if let RolloutRule::Percentage { basis_points } = rule {
            if basis_points > MAX_ROLLOUT_BPS {
                return Err(FeatureFlagError::InvalidRolloutBps {
                    key,
                    value: basis_points.to_string(),
                });
            }
        }
        Ok(Self {
            key,
            description: String::new(),
            rule,
            allowed_tenants: BTreeSet::new(),
            allowed_actors: BTreeSet::new(),
            allowed_roles: BTreeSet::new(),
            required_profiles: BTreeSet::new(),
            not_before_millis: None,
            not_after_millis: None,
        })
    }

    /// Human-readable description for operational dashboards.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Grants unconditional access (unless `Disabled`) to a specific tenant ID.
    pub fn allow_tenant(mut self, tenant: impl Into<String>) -> Self {
        let value = tenant.into();
        if !value.trim().is_empty() {
            self.allowed_tenants.insert(value);
        }
        self
    }

    /// Grants unconditional access (unless `Disabled`) to a specific actor ID.
    pub fn allow_actor(mut self, actor: impl Into<String>) -> Self {
        let value = actor.into();
        if !value.trim().is_empty() {
            self.allowed_actors.insert(value);
        }
        self
    }

    /// Grants unconditional access (unless `Disabled`) to principals holding `role`.
    pub fn allow_role(mut self, role: impl Into<String>) -> Self {
        let value = role.into();
        if !value.trim().is_empty() {
            self.allowed_roles.insert(value);
        }
        self
    }

    /// Restricts activation to environments where at least one listed profile is active.
    pub fn require_profile(mut self, profile: impl Into<String>) -> Self {
        let value = profile.into();
        if !value.trim().is_empty() {
            self.required_profiles.insert(value);
        }
        self
    }

    /// Restricts activation to `[not_before_millis, not_after_millis]` (inclusive).
    pub const fn with_time_window(
        mut self,
        not_before_millis: Option<u64>,
        not_after_millis: Option<u64>,
    ) -> Self {
        self.not_before_millis = not_before_millis;
        self.not_after_millis = not_after_millis;
        self
    }

    /// Canonical flag identifier.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Configured rollout rule.
    pub const fn rule(&self) -> RolloutRule {
        self.rule
    }

    /// Optional human description.
    pub fn description(&self) -> &str {
        &self.description
    }
}

/// Computes a deterministic sticky rollout bucket in `0..=9_999` basis points.
///
/// Combines 64-bit FNV-1a over `(flag_key, 0x1f, subject)` with a 64-bit Murmur3
/// finalizer mix so sequential subject identifiers (`user-1`, `user-2`, …) spread
/// uniformly across basis-point buckets on every platform and CPU endianness.
pub fn rollout_bucket_bps(flag_key: &str, subject: &str) -> u16 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in flag_key.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= 0x1f;
    hash = hash.wrapping_mul(0x0100_0000_01b3);
    for &byte in subject.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    // MurmurHash3 64-bit finalizer avalanche mix
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    hash ^= hash >> 33;
    (hash % u64::from(MAX_ROLLOUT_BPS)) as u16
}

/// Snapshot of atomic evaluation counters on a [`FeatureFlagRegistry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureFlagMetricsSnapshot {
    pub evaluations_total: u64,
    pub enabled_total: u64,
    pub disabled_total: u64,
}

#[derive(Debug, Default)]
struct RegistryState {
    flags: BTreeMap<String, FeatureFlag>,
    active_profiles: BTreeSet<String>,
}

/// Thread-safe feature flag registry supporting hot reload from [`Environment`].
#[derive(Debug, Default)]
pub struct FeatureFlagRegistry {
    state: RwLock<RegistryState>,
    evaluations_total: AtomicU64,
    enabled_total: AtomicU64,
    disabled_total: AtomicU64,
}

impl FeatureFlagRegistry {
    /// Creates an empty feature flag registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Hydrates a registry from `linda.features.<key>.*` properties in `environment`.
    pub fn from_environment(environment: &Environment) -> Result<Self, FeatureFlagError> {
        let registry = Self::new();
        let _ = registry.reload_from_environment(environment)?;
        Ok(registry)
    }

    /// Atomically replaces registered flags from `linda.features.<key>.*` in `environment`.
    ///
    /// Returns the number of flags loaded.
    pub fn reload_from_environment(
        &self,
        environment: &Environment,
    ) -> Result<usize, FeatureFlagError> {
        let parsed =
            parse_flags_from_properties(environment.properties(), environment.active_profiles())?;
        let count = parsed.flags.len();
        let mut guard = self.state.write().unwrap_or_else(|e| e.into_inner());
        *guard = parsed;
        Ok(count)
    }

    /// Inserts or replaces a single [`FeatureFlag`] definition.
    pub fn register(&self, flag: FeatureFlag) {
        let mut guard = self.state.write().unwrap_or_else(|e| e.into_inner());
        guard.flags.insert(flag.key.clone(), flag);
    }

    /// Sets the active profile names used when evaluating profile-gated flags.
    pub fn set_active_profiles<I, S>(&self, profiles: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut guard = self.state.write().unwrap_or_else(|e| e.into_inner());
        guard.active_profiles = profiles.into_iter().map(Into::into).collect();
    }

    /// Number of registered feature flags.
    pub fn len(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .flags
            .len()
    }

    /// Returns `true` when no feature flags are registered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Evaluates `key` against `ctx` using the wall-clock [`SystemClock`].
    pub fn is_enabled(&self, key: &str, ctx: &ExecutionContext) -> bool {
        self.evaluate(key, ctx, SystemClock.now_millis()).enabled
    }

    /// Evaluates `key` deterministically against `ctx` and an explicit `now_millis` timestamp.
    pub fn evaluate(
        &self,
        key: &str,
        ctx: &ExecutionContext,
        now_millis: u64,
    ) -> FeatureEvaluation {
        let decision = {
            let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
            match guard.flags.get(key) {
                None => FeatureEvaluation {
                    flag_key: key.to_owned(),
                    enabled: false,
                    reason: EvaluationReason::UnknownFlag,
                    bucket_bps: None,
                },
                Some(flag) => evaluate_single(flag, &guard.active_profiles, ctx, now_millis),
            }
        };

        self.evaluations_total.fetch_add(1, Ordering::Relaxed);
        if decision.enabled {
            self.enabled_total.fetch_add(1, Ordering::Relaxed);
        } else {
            self.disabled_total.fetch_add(1, Ordering::Relaxed);
        }
        decision
    }

    /// Reads lock-free evaluation metrics.
    pub fn metrics(&self) -> FeatureFlagMetricsSnapshot {
        FeatureFlagMetricsSnapshot {
            evaluations_total: self.evaluations_total.load(Ordering::Relaxed),
            enabled_total: self.enabled_total.load(Ordering::Relaxed),
            disabled_total: self.disabled_total.load(Ordering::Relaxed),
        }
    }

    /// Renders a deterministic RFC-8259 JSON snapshot of registered flags and counters.
    pub fn render_json_snapshot(&self) -> String {
        let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
        let metrics = self.metrics();
        let mut flags_json = Vec::with_capacity(guard.flags.len());
        for flag in guard.flags.values() {
            let (mode, bps) = match flag.rule {
                RolloutRule::Disabled => ("disabled", 0_u16),
                RolloutRule::Enabled => ("enabled", MAX_ROLLOUT_BPS),
                RolloutRule::Percentage { basis_points } => ("percentage", basis_points),
            };
            flags_json.push(format!(
                "{{\"key\":\"{}\",\"mode\":\"{}\",\"rolloutBps\":{},\"description\":\"{}\"}}",
                escape_json(&flag.key),
                mode,
                bps,
                escape_json(&flag.description),
            ));
        }
        format!(
            "{{\"evaluationsTotal\":{},\"enabledTotal\":{},\"disabledTotal\":{},\"flags\":[{}]}}",
            metrics.evaluations_total,
            metrics.enabled_total,
            metrics.disabled_total,
            flags_json.join(",")
        )
    }
}

fn evaluate_single(
    flag: &FeatureFlag,
    active_profiles: &BTreeSet<String>,
    ctx: &ExecutionContext,
    now_millis: u64,
) -> FeatureEvaluation {
    // 1. Global kill-switch always wins.
    if matches!(flag.rule, RolloutRule::Disabled) {
        return FeatureEvaluation {
            flag_key: flag.key.clone(),
            enabled: false,
            reason: EvaluationReason::Disabled,
            bucket_bps: None,
        };
    }

    // 2. Scheduled activation / sunset window.
    if let Some(not_before) = flag.not_before_millis {
        if now_millis < not_before {
            return FeatureEvaluation {
                flag_key: flag.key.clone(),
                enabled: false,
                reason: EvaluationReason::OutsideTimeWindow,
                bucket_bps: None,
            };
        }
    }
    if let Some(not_after) = flag.not_after_millis {
        if now_millis > not_after {
            return FeatureEvaluation {
                flag_key: flag.key.clone(),
                enabled: false,
                reason: EvaluationReason::OutsideTimeWindow,
                bucket_bps: None,
            };
        }
    }

    // 3. Environment profile gate.
    if !flag.required_profiles.is_empty()
        && !flag
            .required_profiles
            .iter()
            .any(|required| active_profiles.contains(required))
    {
        return FeatureEvaluation {
            flag_key: flag.key.clone(),
            enabled: false,
            reason: EvaluationReason::ProfileMismatch,
            bucket_bps: None,
        };
    }

    // 4. Explicit principal allowlists (VIP / beta actors, tenants, roles).
    if let Some(actor) = ctx.actor() {
        if flag.allowed_actors.contains(actor) {
            return FeatureEvaluation {
                flag_key: flag.key.clone(),
                enabled: true,
                reason: EvaluationReason::AllowedActor,
                bucket_bps: None,
            };
        }
    }
    if let Some(tenant) = ctx.tenant() {
        if flag.allowed_tenants.contains(tenant) {
            return FeatureEvaluation {
                flag_key: flag.key.clone(),
                enabled: true,
                reason: EvaluationReason::AllowedTenant,
                bucket_bps: None,
            };
        }
    }
    if ctx
        .roles()
        .iter()
        .any(|role| flag.allowed_roles.contains(role))
    {
        return FeatureEvaluation {
            flag_key: flag.key.clone(),
            enabled: true,
            reason: EvaluationReason::AllowedRole,
            bucket_bps: None,
        };
    }

    // 5. General rollout rule.
    match flag.rule {
        RolloutRule::Disabled => unreachable!("handled above"),
        RolloutRule::Enabled => FeatureEvaluation {
            flag_key: flag.key.clone(),
            enabled: true,
            reason: EvaluationReason::EnabledRule,
            bucket_bps: None,
        },
        RolloutRule::Percentage { basis_points } => {
            let subject = ctx
                .actor()
                .or_else(|| ctx.tenant())
                .unwrap_or_else(|| ctx.correlation_id());
            let bucket = rollout_bucket_bps(&flag.key, subject);
            let enabled = bucket < basis_points;
            FeatureEvaluation {
                flag_key: flag.key.clone(),
                enabled,
                reason: if enabled {
                    EvaluationReason::PercentageIncluded
                } else {
                    EvaluationReason::PercentageExcluded
                },
                bucket_bps: Some(bucket),
            }
        }
    }
}

fn validate_flag_key(key: &str) -> Result<(), FeatureFlagError> {
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(FeatureFlagError::InvalidKey(key.to_owned()));
    }
    Ok(())
}

#[derive(Default)]
struct RawFlagBuilder {
    enabled: Option<bool>,
    rollout_bps: Option<u16>,
    description: String,
    tenants: BTreeSet<String>,
    actors: BTreeSet<String>,
    roles: BTreeSet<String>,
    profiles: BTreeSet<String>,
    not_before_millis: Option<u64>,
    not_after_millis: Option<u64>,
}

fn parse_flags_from_properties(
    properties: &BTreeMap<String, String>,
    active_profiles: &[String],
) -> Result<RegistryState, FeatureFlagError> {
    let mut builders: BTreeMap<String, RawFlagBuilder> = BTreeMap::new();
    let known_suffixes = [
        ".enabled",
        ".rollout-bps",
        ".description",
        ".tenants",
        ".actors",
        ".roles",
        ".profiles",
        ".not-before-millis",
        ".not-after-millis",
    ];

    for (full_key, raw_val) in properties {
        let Some(rest) = full_key.strip_prefix(FEATURE_FLAGS_PREFIX) else {
            continue;
        };
        let mut matched_suffix = None;
        for suffix in known_suffixes {
            if let Some(flag_name) = rest.strip_suffix(suffix) {
                matched_suffix = Some((flag_name, suffix));
                break;
            }
        }
        let Some((flag_name, suffix)) = matched_suffix else {
            // Bare boolean shorthand: `linda.features.new-checkout = true`
            validate_flag_key(rest)?;
            let b = parse_bool_strict(full_key, raw_val)?;
            builders.entry(rest.to_owned()).or_default().enabled = Some(b);
            continue;
        };

        validate_flag_key(flag_name)?;
        let entry = builders.entry(flag_name.to_owned()).or_default();
        match suffix {
            ".enabled" => entry.enabled = Some(parse_bool_strict(full_key, raw_val)?),
            ".rollout-bps" => {
                let bps = raw_val.trim().parse::<u16>().map_err(|_| {
                    FeatureFlagError::InvalidRolloutBps {
                        key: full_key.clone(),
                        value: raw_val.clone(),
                    }
                })?;
                if bps > MAX_ROLLOUT_BPS {
                    return Err(FeatureFlagError::InvalidRolloutBps {
                        key: full_key.clone(),
                        value: raw_val.clone(),
                    });
                }
                entry.rollout_bps = Some(bps);
            }
            ".description" => entry.description = raw_val.trim().to_owned(),
            ".tenants" => entry.tenants = split_csv(raw_val),
            ".actors" => entry.actors = split_csv(raw_val),
            ".roles" => entry.roles = split_csv(raw_val),
            ".profiles" => entry.profiles = split_csv(raw_val),
            ".not-before-millis" => {
                entry.not_before_millis = Some(parse_u64_strict(full_key, raw_val)?);
            }
            ".not-after-millis" => {
                entry.not_after_millis = Some(parse_u64_strict(full_key, raw_val)?);
            }
            _ => {}
        }
    }

    let mut flags = BTreeMap::new();
    for (name, raw) in builders {
        let rule = match (raw.enabled, raw.rollout_bps) {
            (Some(false), _) => RolloutRule::Disabled,
            (_, Some(bps)) => RolloutRule::Percentage { basis_points: bps },
            (Some(true), None) => RolloutRule::Enabled,
            (None, None) => RolloutRule::Enabled,
        };
        let flag = FeatureFlag {
            key: name.clone(),
            description: raw.description,
            rule,
            allowed_tenants: raw.tenants,
            allowed_actors: raw.actors,
            allowed_roles: raw.roles,
            required_profiles: raw.profiles,
            not_before_millis: raw.not_before_millis,
            not_after_millis: raw.not_after_millis,
        };
        flags.insert(name, flag);
    }

    Ok(RegistryState {
        flags,
        active_profiles: active_profiles.iter().cloned().collect(),
    })
}

fn parse_bool_strict(key: &str, raw: &str) -> Result<bool, FeatureFlagError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(FeatureFlagError::InvalidBoolean {
            key: key.to_owned(),
            value: raw.to_owned(),
        }),
    }
}

fn parse_u64_strict(key: &str, raw: &str) -> Result<u64, FeatureFlagError> {
    raw.trim()
        .parse::<u64>()
        .map_err(|_| FeatureFlagError::InvalidTimestamp {
            key: key.to_owned(),
            value: raw.to_owned(),
        })
}

fn split_csv(raw: &str) -> BTreeSet<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvironmentBuilder;

    #[test]
    fn percentage_rollout_is_deterministic_uniform_and_respects_kill_switch_and_allowlists() {
        let env = EnvironmentBuilder::new()
            .profile("prod")
            .property("linda.features.canary-billing.rollout-bps", "2500")
            .property("linda.features.canary-billing.tenants", "vip-acme")
            .property("linda.features.canary-billing.actors", "qa-bot")
            .property("linda.features.canary-billing.roles", "canary-tester")
            .property(
                "linda.features.canary-billing.description",
                "New billing engine",
            )
            .property("linda.features.broken-switch.enabled", "false")
            .property("linda.features.broken-switch.actors", "qa-bot")
            .build();

        let registry = FeatureFlagRegistry::from_environment(&env).expect("valid flags");
        assert_eq!(registry.len(), 2);

        // Kill-switch beats explicit actor allowlist
        let qa_ctx = ExecutionContext::new("req-1").with_actor("qa-bot");
        let killed = registry.evaluate("broken-switch", &qa_ctx, 1_700_000_000_000);
        assert!(!killed.enabled);
        assert_eq!(killed.reason, EvaluationReason::Disabled);

        // VIP tenant and QA actor bypass the 25% bucket gate
        let vip_ctx = ExecutionContext::new("req-2")
            .with_actor("regular-user")
            .with_tenant("vip-acme");
        let vip_eval = registry.evaluate("canary-billing", &vip_ctx, 1_700_000_000_000);
        assert!(vip_eval.enabled);
        assert_eq!(vip_eval.reason, EvaluationReason::AllowedTenant);

        // 1,000 sequential users stay tightly near 25% (between 20% and 30%) and remain sticky
        let mut enabled_count = 0usize;
        for idx in 0..1_000 {
            let user_id = format!("customer-{idx}");
            let ctx = ExecutionContext::new("corr").with_actor(&user_id);
            let first = registry.evaluate("canary-billing", &ctx, 1_700_000_000_000);
            let second = registry.evaluate("canary-billing", &ctx, 1_700_000_000_000);
            assert_eq!(first, second, "sticky bucket must be 100% deterministic");
            if first.enabled {
                enabled_count += 1;
            }
        }
        assert!(
            (200..=300).contains(&enabled_count),
            "expected ~250 enabled out of 1000 sequential subjects, got {enabled_count}"
        );

        let snapshot = registry.render_json_snapshot();
        assert!(
            snapshot.contains("\"key\":\"canary-billing\""),
            "{snapshot}"
        );
        assert!(snapshot.contains("\"rolloutBps\":2500"), "{snapshot}");
    }

    #[test]
    fn time_window_and_profile_gates_enforce_activation_boundaries() {
        let registry = FeatureFlagRegistry::new();
        registry.set_active_profiles(["staging"]);
        registry.register(
            FeatureFlag::new("holiday-promo", RolloutRule::Enabled)
                .expect("flag")
                .require_profile("prod")
                .with_time_window(Some(1_000), Some(2_000)),
        );

        let ctx = ExecutionContext::new("req-window");
        assert_eq!(
            registry.evaluate("holiday-promo", &ctx, 500).reason,
            EvaluationReason::OutsideTimeWindow
        );
        assert_eq!(
            registry.evaluate("holiday-promo", &ctx, 1_500).reason,
            EvaluationReason::ProfileMismatch
        );

        registry.set_active_profiles(["prod"]);
        let active = registry.evaluate("holiday-promo", &ctx, 1_500);
        assert!(active.enabled);
        assert_eq!(active.reason, EvaluationReason::EnabledRule);
        assert_eq!(
            registry.evaluate("holiday-promo", &ctx, 2_001).reason,
            EvaluationReason::OutsideTimeWindow
        );
    }
}
