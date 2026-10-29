//! Enterprise Attribute-Based Access Control (ABAC) & Zero-Trust Policy Decision
//! Point (`linda_core::abac_policy`).
//!
//! Evaluates strongly-typed subject, resource, action, and network/temporal environment
//! predicates under a deterministic **Deny-Overrides** combining algorithm (default-deny).

use crate::architecture::{DomainError, ExecutionContext};
use std::net::Ipv4Addr;

/// Final authorization decision effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyEffect {
    Permit,
    Deny,
}

/// Target resource metadata evaluated by an ABAC policy engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceDescriptor {
    pub resource_type: String,
    pub resource_id: String,
    pub tenant_id: Option<String>,
    pub owner_id: Option<String>,
    pub sensitivity: ResourceSensitivity,
}

/// Data classification tier attached to a [`ResourceDescriptor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum ResourceSensitivity {
    Public,
    #[default]
    Internal,
    Confidential,
    Restricted,
}

impl ResourceDescriptor {
    /// Creates an internal-tier [`ResourceDescriptor`].
    pub fn new(resource_type: impl Into<String>, resource_id: impl Into<String>) -> Self {
        Self {
            resource_type: resource_type.into(),
            resource_id: resource_id.into(),
            tenant_id: None,
            owner_id: None,
            sensitivity: ResourceSensitivity::Internal,
        }
    }

    pub fn with_tenant(mut self, tenant_id: impl Into<String>) -> Self {
        self.tenant_id = Some(tenant_id.into());
        self
    }

    pub fn with_owner(mut self, owner_id: impl Into<String>) -> Self {
        self.owner_id = Some(owner_id.into());
        self
    }

    pub const fn with_sensitivity(mut self, sensitivity: ResourceSensitivity) -> Self {
        self.sensitivity = sensitivity;
        self
    }
}

/// Ambient request attributes (source IPv4, MFA assurance flag, UTC hour).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PolicyEnvironment {
    pub client_ipv4: Option<Ipv4Addr>,
    pub mfa_verified: bool,
    pub utc_hour: Option<u8>,
}

/// Validated IPv4 CIDR block (e.g. `10.0.0.0/8` or `192.168.10.0/24`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ipv4Cidr {
    network_bits: u32,
    prefix_len: u8,
}

impl Ipv4Cidr {
    /// Parses `"a.b.c.d/prefix"` (`0..=32`).
    pub fn parse(cidr: &str) -> Result<Self, DomainError> {
        let (ip_part, prefix_part) = cidr.trim().split_once('/').ok_or_else(|| {
            DomainError::validation("abac.invalid_cidr", "CIDR must have shape `a.b.c.d/prefix`")
        })?;
        let addr: Ipv4Addr = ip_part.parse().map_err(|_| {
            DomainError::validation("abac.invalid_ipv4", format!("invalid IPv4 `{ip_part}`"))
        })?;
        let prefix_len: u8 = prefix_part
            .parse::<u8>()
            .ok()
            .filter(|&p| p <= 32)
            .ok_or_else(|| {
                DomainError::validation("abac.invalid_prefix", "IPv4 CIDR prefix must be 0..=32")
            })?;
        let mask = ipv4_mask(prefix_len);
        Ok(Self {
            network_bits: u32::from(addr) & mask,
            prefix_len,
        })
    }

    /// Returns `true` if `addr` belongs to this CIDR subnet.
    pub const fn contains(self, addr: Ipv4Addr) -> bool {
        let mask = ipv4_mask(self.prefix_len);
        (u32::from_be_bytes(addr.octets()) & mask) == self.network_bits
    }
}

const fn ipv4_mask(prefix_len: u8) -> u32 {
    if prefix_len == 0 {
        0
    } else if prefix_len >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix_len)
    }
}

/// Atomic ABAC predicate; a rule matches when ALL of its conditions hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeCondition {
    /// Subject possesses role `0`.
    SubjectHasRole(String),
    /// Subject `tenant_id` equals resource `tenant_id` (both `Some`).
    TenantMatchesResource,
    /// Subject `principal_id` equals resource `owner_id` (both `Some`).
    ResourceOwnerMatchesSubject,
    /// Resource sensitivity is at least `0`.
    MinimumSensitivity(ResourceSensitivity),
    /// Request failed MFA (`!env.mfa_verified`) — useful in explicit `Deny` step-up rules!
    MfaMissing,
    /// Request passed MFA (`env.mfa_verified`).
    MfaVerified,
    /// Client IPv4 is inside `0`.
    ClientInIpv4Cidr(Ipv4Cidr),
    /// Client IPv4 is missing or outside `0` — useful in explicit `Deny` network rules!
    ClientOutsideIpv4Cidr(Ipv4Cidr),
    /// Request UTC hour lies within `[start_hour, end_hour)` (`0..=23`).
    WithinUtcHours { start_hour: u8, end_hour: u8 },
}

impl AttributeCondition {
    fn matches(
        &self,
        ctx: &ExecutionContext,
        res: &ResourceDescriptor,
        env: &PolicyEnvironment,
    ) -> bool {
        match self {
            Self::SubjectHasRole(role) => ctx.roles().iter().any(|r| r == role),
            Self::TenantMatchesResource => match (ctx.tenant(), self_res_tenant(res)) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
            Self::ResourceOwnerMatchesSubject => match (ctx.actor(), res.owner_id.as_deref()) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
            Self::MinimumSensitivity(min_tier) => res.sensitivity >= *min_tier,
            Self::MfaMissing => !env.mfa_verified,
            Self::MfaVerified => env.mfa_verified,
            Self::ClientInIpv4Cidr(cidr) => env.client_ipv4.is_some_and(|ip| cidr.contains(ip)),
            Self::ClientOutsideIpv4Cidr(cidr) => {
                env.client_ipv4.is_none_or(|ip| !cidr.contains(ip))
            }
            Self::WithinUtcHours {
                start_hour,
                end_hour,
            } => env
                .utc_hour
                .is_some_and(|h| h >= *start_hour && h < *end_hour),
        }
    }
}

fn self_res_tenant(res: &ResourceDescriptor) -> Option<&str> {
    res.tenant_id.as_deref()
}

/// Declarative ABAC policy rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbacRule {
    pub id: String,
    pub effect: PolicyEffect,
    /// Resource type filter (`"*"` matches all resource types).
    pub resource_type: String,
    /// Action filter (`"*"` matches all actions, e.g. `"invoice:approve"`).
    pub action: String,
    pub conditions: Vec<AttributeCondition>,
    pub description: String,
}

impl AbacRule {
    pub fn new(
        id: impl Into<String>,
        effect: PolicyEffect,
        resource_type: impl Into<String>,
        action: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            effect,
            resource_type: resource_type.into(),
            action: action.into(),
            conditions: Vec::new(),
            description: description.into(),
        }
    }

    pub fn when(mut self, condition: AttributeCondition) -> Self {
        self.conditions.push(condition);
        self
    }

    fn matches(
        &self,
        ctx: &ExecutionContext,
        res: &ResourceDescriptor,
        action: &str,
        env: &PolicyEnvironment,
    ) -> bool {
        let type_ok = self.resource_type == "*" || self.resource_type == res.resource_type;
        let act_ok = self.action == "*" || self.action == action;
        type_ok
            && act_ok
            && self
                .conditions
                .iter()
                .all(|cond| cond.matches(ctx, res, env))
    }
}

/// Structured audit-friendly policy evaluation outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecision {
    pub effect: PolicyEffect,
    pub matched_rule_id: Option<String>,
    pub reason: String,
}

impl PolicyDecision {
    pub const fn is_permitted(&self) -> bool {
        matches!(self.effect, PolicyEffect::Permit)
    }

    /// Converts a non-permitted decision into a `403 Forbidden` [`DomainError`].
    pub fn into_result(self) -> Result<Self, DomainError> {
        if self.is_permitted() {
            Ok(self)
        } else {
            Err(DomainError::forbidden(self.reason))
        }
    }
}

/// Clean Architecture Policy Decision Point (PDP) port.
pub trait PolicyEnginePort: Send + Sync {
    fn evaluate(
        &self,
        ctx: &ExecutionContext,
        resource: &ResourceDescriptor,
        action: &str,
        env: &PolicyEnvironment,
    ) -> PolicyDecision;
}

/// Deterministic **Deny-Overrides** ABAC policy engine.
#[derive(Debug, Clone, Default)]
pub struct AbacPolicyEngine {
    require_tenant_match: bool,
    rules: Vec<AbacRule>,
}

impl AbacPolicyEngine {
    /// Creates a Zero-Trust default-deny ABAC engine.
    pub fn new(require_tenant_match: bool) -> Self {
        Self {
            require_tenant_match,
            rules: Vec::new(),
        }
    }

    pub fn with_rule(mut self, rule: AbacRule) -> Self {
        self.rules.push(rule);
        self
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    pub const fn requires_tenant_match(&self) -> bool {
        self.require_tenant_match
    }
}

impl PolicyEnginePort for AbacPolicyEngine {
    fn evaluate(
        &self,
        ctx: &ExecutionContext,
        resource: &ResourceDescriptor,
        action: &str,
        env: &PolicyEnvironment,
    ) -> PolicyDecision {
        if ctx.actor().is_none() {
            return PolicyDecision {
                effect: PolicyEffect::Deny,
                matched_rule_id: None,
                reason: "Unauthenticated principal denied by Zero-Trust ABAC baseline".to_owned(),
            };
        }

        if self.require_tenant_match {
            if let Some(res_tenant) = &resource.tenant_id {
                if ctx.tenant() != Some(res_tenant.as_str()) {
                    return PolicyDecision {
                        effect: PolicyEffect::Deny,
                        matched_rule_id: Some("builtin.cross_tenant_guard".to_owned()),
                        reason: "Cross-tenant resource access denied".to_owned(),
                    };
                }
            }
        }

        let mut first_permit: Option<&AbacRule> = None;
        for rule in &self.rules {
            if rule.matches(ctx, resource, action, env) {
                match rule.effect {
                    PolicyEffect::Deny => {
                        return PolicyDecision {
                            effect: PolicyEffect::Deny,
                            matched_rule_id: Some(rule.id.clone()),
                            reason: rule.description.clone(),
                        };
                    }
                    PolicyEffect::Permit if first_permit.is_none() => {
                        first_permit = Some(rule);
                    }
                    PolicyEffect::Permit => {}
                }
            }
        }

        match first_permit {
            Some(rule) => PolicyDecision {
                effect: PolicyEffect::Permit,
                matched_rule_id: Some(rule.id.clone()),
                reason: rule.description.clone(),
            },
            None => PolicyDecision {
                effect: PolicyEffect::Deny,
                matched_rule_id: None,
                reason: format!(
                    "Implicit default-deny: no ABAC Permit rule matched `{}:{action}`",
                    resource.resource_type
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_deny_overrides_mfa_step_up_and_cross_tenant_isolation() {
        let corp_cidr = Ipv4Cidr::parse("10.20.0.0/16").unwrap();
        let engine = AbacPolicyEngine::new(true)
            .with_rule(
                AbacRule::new(
                    "deny-restricted-without-mfa",
                    PolicyEffect::Deny,
                    "*",
                    "*",
                    "Restricted resources require step-up TOTP MFA",
                )
                .when(AttributeCondition::MinimumSensitivity(
                    ResourceSensitivity::Restricted,
                ))
                .when(AttributeCondition::MfaMissing),
            )
            .with_rule(
                AbacRule::new(
                    "permit-finance-corp-net",
                    PolicyEffect::Permit,
                    "invoice",
                    "approve",
                    "Finance managers on corporate network may approve invoices",
                )
                .when(AttributeCondition::SubjectHasRole("FINANCE_MANAGER".into()))
                .when(AttributeCondition::ClientInIpv4Cidr(corp_cidr)),
            );

        let ctx = ExecutionContext::new("req-1")
            .with_actor("usr-9")
            .with_roles(["FINANCE_MANAGER"])
            .with_tenant("acme");
        let restricted_inv = ResourceDescriptor::new("invoice", "inv-77")
            .with_tenant("acme")
            .with_sensitivity(ResourceSensitivity::Restricted);

        // Missing MFA triggers explicit Deny even though Permit rule also matches!
        let no_mfa_env = PolicyEnvironment {
            client_ipv4: Some(Ipv4Addr::new(10, 20, 4, 99)),
            mfa_verified: false,
            utc_hour: Some(11),
        };
        let denied = engine.evaluate(&ctx, &restricted_inv, "approve", &no_mfa_env);
        assert_eq!(denied.effect, PolicyEffect::Deny);
        assert_eq!(
            denied.matched_rule_id.as_deref(),
            Some("deny-restricted-without-mfa")
        );

        // With MFA verified on 10.20.4.99 => Permitted!
        let mfa_env = PolicyEnvironment {
            mfa_verified: true,
            ..no_mfa_env
        };
        let permitted = engine.evaluate(&ctx, &restricted_inv, "approve", &mfa_env);
        assert!(permitted.is_permitted());

        // Cross-tenant resource is blocked automatically by builtin guard
        let other_tenant_inv = ResourceDescriptor::new("invoice", "inv-88").with_tenant("globex");
        let cross = engine.evaluate(&ctx, &other_tenant_inv, "approve", &mfa_env);
        assert_eq!(
            cross.matched_rule_id.as_deref(),
            Some("builtin.cross_tenant_guard")
        );
    }

    #[test]
    fn evaluates_owner_hours_and_ipv4_cidr_boundaries_accurately() {
        let cidr = Ipv4Cidr::parse("192.168.1.0/24").unwrap();
        assert!(cidr.contains(Ipv4Addr::new(192, 168, 1, 1)));
        assert!(!cidr.contains(Ipv4Addr::new(192, 168, 2, 1)));
        assert!(Ipv4Cidr::parse("192.168.1.0/33").is_err());

        let engine = AbacPolicyEngine::new(false).with_rule(
            AbacRule::new(
                "owner-business-hours",
                PolicyEffect::Permit,
                "profile",
                "edit",
                "Owners may edit profile during UTC business hours",
            )
            .when(AttributeCondition::ResourceOwnerMatchesSubject)
            .when(AttributeCondition::WithinUtcHours {
                start_hour: 8,
                end_hour: 18,
            }),
        );
        let ctx = ExecutionContext::new("req-2")
            .with_actor("usr-42")
            .with_roles(["USER"]);
        let res = ResourceDescriptor::new("profile", "p-42").with_owner("usr-42");

        assert!(engine
            .evaluate(
                &ctx,
                &res,
                "edit",
                &PolicyEnvironment {
                    utc_hour: Some(10),
                    ..Default::default()
                }
            )
            .into_result()
            .is_ok());
        assert!(engine
            .evaluate(
                &ctx,
                &res,
                "edit",
                &PolicyEnvironment {
                    utc_hour: Some(22),
                    ..Default::default()
                }
            )
            .into_result()
            .is_err());
    }
}
