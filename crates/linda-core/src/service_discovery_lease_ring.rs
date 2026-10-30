//! Lease-Backed Service Discovery Registry, Self-Preservation Split-Brain Guard,
//! Zone-Aware Locality Failover & Passive Outlier Ejection.
//!
//! Surpasses **Spring Cloud Netflix Eureka**, **Spring Cloud Consul**, and
//! **Spring Cloud Zookeeper** by preventing split-brain mass eviction via a
//! basis-point self-preservation circuit while still ejecting individual 5xx
//! outliers with exponential backoff quarantine.

use std::collections::BTreeMap;
use std::fmt;

/// Errors returned by [`LocalityAwareDiscoveryRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryRegistryError {
    /// Invalid registry configuration parameter.
    InvalidPolicy(&'static str),
    /// Empty service, instance, endpoint, or zone identifier.
    EmptyIdentifier(&'static str),
    /// Stale `lease_epoch` lower than already-registered instance epoch.
    StaleLeaseEpoch {
        current_epoch: u64,
        offered_epoch: u64,
    },
    /// Unknown service or instance identifier.
    InstanceNotFound {
        service_id: String,
        instance_id: String,
    },
}

impl fmt::Display for DiscoveryRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPolicy(msg) => write!(f, "invalid service discovery policy: {msg}"),
            Self::EmptyIdentifier(field) => write!(f, "empty discovery field: {field}"),
            Self::StaleLeaseEpoch {
                current_epoch,
                offered_epoch,
            } => write!(
                f,
                "stale discovery lease epoch {offered_epoch} < current {current_epoch}"
            ),
            Self::InstanceNotFound {
                service_id,
                instance_id,
            } => write!(f, "service instance not found: {service_id}/{instance_id}"),
        }
    }
}

impl std::error::Error for DiscoveryRegistryError {}

/// Immutable configuration for [`LocalityAwareDiscoveryRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryRegistryPolicy {
    pub lease_ttl_ms: u64,
    pub panic_threshold_bps: u16,
    pub consecutive_5xx_threshold: u32,
    pub base_eject_ms: u64,
    pub max_eject_ms: u64,
    pub min_healthy_per_zone: usize,
}

impl DiscoveryRegistryPolicy {
    /// Validates discovery policy bounds.
    pub fn validate(&self) -> Result<(), DiscoveryRegistryError> {
        if !(500..=300_000).contains(&self.lease_ttl_ms) {
            return Err(DiscoveryRegistryError::InvalidPolicy(
                "lease_ttl_ms must be in 500..=300_000",
            ));
        }
        if !(1_000..=10_000).contains(&self.panic_threshold_bps) {
            return Err(DiscoveryRegistryError::InvalidPolicy(
                "panic_threshold_bps must be in 1000..=10000",
            ));
        }
        if self.consecutive_5xx_threshold == 0 {
            return Err(DiscoveryRegistryError::InvalidPolicy(
                "consecutive_5xx_threshold must be >= 1",
            ));
        }
        if self.base_eject_ms == 0 || self.max_eject_ms < self.base_eject_ms {
            return Err(DiscoveryRegistryError::InvalidPolicy(
                "max_eject_ms must be >= base_eject_ms >= 1",
            ));
        }
        if self.min_healthy_per_zone == 0 {
            return Err(DiscoveryRegistryError::InvalidPolicy(
                "min_healthy_per_zone must be >= 1",
            ));
        }
        Ok(())
    }
}

/// Strongly-typed registration/heartbeat command for [`LocalityAwareDiscoveryRegistry::register_or_renew`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaseRegistrationSpec<'a> {
    pub service_id: &'a str,
    pub instance_id: &'a str,
    pub endpoint: &'a str,
    pub region: &'a str,
    pub availability_zone: &'a str,
    pub lease_epoch: u64,
}

/// Registered service instance lease record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceInstanceLease {
    pub service_id: String,
    pub instance_id: String,
    pub endpoint: String,
    pub region: String,
    pub availability_zone: String,
    pub lease_epoch: u64,
    pub last_heartbeat_ms: u64,
    pub consecutive_5xx: u32,
    pub ejection_strikes: u32,
    pub quarantine_until_ms: u64,
}

/// Locality tier chosen during endpoint resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalityTier {
    /// Routed strictly inside caller's Availability Zone (`zero cross-AZ bandwidth fee`).
    SameZone,
    /// Expanded to peer Availability Zones inside caller's Region.
    SameRegion,
    /// Cross-region disaster-recovery failover.
    GlobalFallback,
}

/// Result of a lease-sweep pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SweepEvictionReport {
    pub self_preservation_engaged: bool,
    pub expired_candidates: usize,
    pub evicted_instances: usize,
}

/// Resolved locality-aware endpoint set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalityRouteSelection {
    pub tier: LocalityTier,
    pub endpoints: Vec<String>,
}

/// Zone-aware service discovery registry with split-brain self-preservation and 5xx outlier ejection.
#[derive(Debug, Clone)]
pub struct LocalityAwareDiscoveryRegistry {
    policy: DiscoveryRegistryPolicy,
    services: BTreeMap<String, BTreeMap<String, ServiceInstanceLease>>,
}

impl LocalityAwareDiscoveryRegistry {
    /// Creates a validated [`LocalityAwareDiscoveryRegistry`].
    pub fn new(policy: DiscoveryRegistryPolicy) -> Result<Self, DiscoveryRegistryError> {
        policy.validate()?;
        Ok(Self {
            policy,
            services: BTreeMap::new(),
        })
    }

    #[must_use]
    pub fn policy(&self) -> &DiscoveryRegistryPolicy {
        &self.policy
    }

    /// Registers or renews an ephemeral service lease with monotonic `lease_epoch` fencing.
    pub fn register_or_renew(
        &mut self,
        spec: LeaseRegistrationSpec<'_>,
        now_ms: u64,
    ) -> Result<(), DiscoveryRegistryError> {
        let LeaseRegistrationSpec {
            service_id,
            instance_id,
            endpoint,
            region,
            availability_zone,
            lease_epoch,
        } = spec;
        for (name, val) in [
            ("service_id", service_id),
            ("instance_id", instance_id),
            ("endpoint", endpoint),
            ("region", region),
            ("availability_zone", availability_zone),
        ] {
            if val.trim().is_empty() {
                return Err(DiscoveryRegistryError::EmptyIdentifier(name));
            }
        }
        let instances = self
            .services
            .entry(service_id.trim().to_owned())
            .or_default();
        if let Some(existing) = instances.get_mut(instance_id.trim()) {
            if lease_epoch < existing.lease_epoch {
                return Err(DiscoveryRegistryError::StaleLeaseEpoch {
                    current_epoch: existing.lease_epoch,
                    offered_epoch: lease_epoch,
                });
            }
            existing.endpoint = endpoint.trim().to_owned();
            existing.region = region.trim().to_owned();
            existing.availability_zone = availability_zone.trim().to_owned();
            existing.lease_epoch = lease_epoch;
            existing.last_heartbeat_ms = now_ms;
            return Ok(());
        }

        instances.insert(
            instance_id.trim().to_owned(),
            ServiceInstanceLease {
                service_id: service_id.trim().to_owned(),
                instance_id: instance_id.trim().to_owned(),
                endpoint: endpoint.trim().to_owned(),
                region: region.trim().to_owned(),
                availability_zone: availability_zone.trim().to_owned(),
                lease_epoch,
                last_heartbeat_ms: now_ms,
                consecutive_5xx: 0,
                ejection_strikes: 0,
                quarantine_until_ms: 0,
            },
        );
        Ok(())
    }

    /// Sweeps expired leases while enforcing split-brain self-preservation when too many
    /// instances appear expired simultaneously (`expired_bps >= panic_threshold_bps`).
    pub fn evict_expired_with_self_preservation(&mut self, now_ms: u64) -> SweepEvictionReport {
        let mut total_count = 0usize;
        let mut expired_candidates = 0usize;
        for instances in self.services.values() {
            for lease in instances.values() {
                total_count += 1;
                if now_ms.saturating_sub(lease.last_heartbeat_ms) > self.policy.lease_ttl_ms {
                    expired_candidates += 1;
                }
            }
        }
        if total_count == 0 || expired_candidates == 0 {
            return SweepEvictionReport {
                self_preservation_engaged: false,
                expired_candidates: 0,
                evicted_instances: 0,
            };
        }

        // Engage self-preservation only when cluster has >= 2 instances and mass partition occurs.
        let expired_bps = (expired_candidates.saturating_mul(10_000)) / total_count;
        if total_count >= 2 && expired_bps >= usize::from(self.policy.panic_threshold_bps) {
            return SweepEvictionReport {
                self_preservation_engaged: true,
                expired_candidates,
                evicted_instances: 0,
            };
        }

        let ttl = self.policy.lease_ttl_ms;
        let mut evicted_instances = 0usize;
        for instances in self.services.values_mut() {
            let before = instances.len();
            instances.retain(|_, lease| now_ms.saturating_sub(lease.last_heartbeat_ms) <= ttl);
            evicted_instances += before.saturating_sub(instances.len());
        }
        SweepEvictionReport {
            self_preservation_engaged: false,
            expired_candidates,
            evicted_instances,
        }
    }

    /// Records upstream call health and quarantines consecutive-5xx outliers with exponential backoff.
    pub fn record_upstream_outcome(
        &mut self,
        service_id: &str,
        instance_id: &str,
        is_server_error: bool,
        now_ms: u64,
    ) -> Result<Option<u64>, DiscoveryRegistryError> {
        let Some(instances) = self.services.get_mut(service_id.trim()) else {
            return Err(DiscoveryRegistryError::InstanceNotFound {
                service_id: service_id.to_owned(),
                instance_id: instance_id.to_owned(),
            });
        };
        let Some(lease) = instances.get_mut(instance_id.trim()) else {
            return Err(DiscoveryRegistryError::InstanceNotFound {
                service_id: service_id.to_owned(),
                instance_id: instance_id.to_owned(),
            });
        };

        if !is_server_error {
            lease.consecutive_5xx = 0;
            return Ok(None);
        }

        lease.consecutive_5xx = lease.consecutive_5xx.saturating_add(1);
        if lease.consecutive_5xx >= self.policy.consecutive_5xx_threshold {
            lease.consecutive_5xx = 0;
            lease.ejection_strikes = lease.ejection_strikes.saturating_add(1);
            let shift = lease.ejection_strikes.saturating_sub(1).min(16);
            let duration = self
                .policy
                .base_eject_ms
                .saturating_mul(1u64 << shift)
                .min(self.policy.max_eject_ms);
            let until = now_ms.saturating_add(duration);
            lease.quarantine_until_ms = until;
            return Ok(Some(until));
        }
        Ok(None)
    }

    /// Resolves healthy, non-quarantined endpoints prioritizing `SameZone` -> `SameRegion` -> `GlobalFallback`.
    #[must_use]
    pub fn select_locality_endpoints(
        &self,
        service_id: &str,
        caller_region: &str,
        caller_az: &str,
        now_ms: u64,
    ) -> LocalityRouteSelection {
        let Some(instances) = self.services.get(service_id.trim()) else {
            return LocalityRouteSelection {
                tier: LocalityTier::GlobalFallback,
                endpoints: Vec::new(),
            };
        };

        let mut same_zone = Vec::new();
        let mut same_region = Vec::new();
        let mut global = Vec::new();

        for lease in instances.values() {
            if now_ms < lease.quarantine_until_ms {
                continue;
            }
            global.push(lease.endpoint.clone());
            if lease.region == caller_region.trim() {
                same_region.push(lease.endpoint.clone());
                if lease.availability_zone == caller_az.trim() {
                    same_zone.push(lease.endpoint.clone());
                }
            }
        }

        if same_zone.len() >= self.policy.min_healthy_per_zone {
            LocalityRouteSelection {
                tier: LocalityTier::SameZone,
                endpoints: same_zone,
            }
        } else if same_region.len() >= self.policy.min_healthy_per_zone {
            LocalityRouteSelection {
                tier: LocalityTier::SameRegion,
                endpoints: same_region,
            }
        } else {
            LocalityRouteSelection {
                tier: LocalityTier::GlobalFallback,
                endpoints: global,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_policy() -> DiscoveryRegistryPolicy {
        DiscoveryRegistryPolicy {
            lease_ttl_ms: 10_000,
            panic_threshold_bps: 7_500, // 75%
            consecutive_5xx_threshold: 2,
            base_eject_ms: 5_000,
            max_eject_ms: 60_000,
            min_healthy_per_zone: 1,
        }
    }

    #[test]
    fn prefers_same_az_ejects_5xx_outliers_and_fails_over_to_region_then_global() {
        let mut reg = LocalityAwareDiscoveryRegistry::new(sample_policy()).unwrap();
        reg.register_or_renew(
            LeaseRegistrationSpec {
                service_id: "payments-core",
                instance_id: "es-mad-1a",
                endpoint: "https://10.10.1.11:8443",
                region: "eu-south",
                availability_zone: "eu-south-1a",
                lease_epoch: 1,
            },
            1_000,
        )
        .unwrap();
        reg.register_or_renew(
            LeaseRegistrationSpec {
                service_id: "payments-core",
                instance_id: "es-mad-1b",
                endpoint: "https://10.10.2.12:8443",
                region: "eu-south",
                availability_zone: "eu-south-1b",
                lease_epoch: 1,
            },
            1_000,
        )
        .unwrap();
        reg.register_or_renew(
            LeaseRegistrationSpec {
                service_id: "payments-core",
                instance_id: "nl-ams-1a",
                endpoint: "https://10.20.1.21:8443",
                region: "eu-west",
                availability_zone: "eu-west-1a",
                lease_epoch: 1,
            },
            1_000,
        )
        .unwrap();

        let az = reg.select_locality_endpoints("payments-core", "eu-south", "eu-south-1a", 1_500);
        assert_eq!(az.tier, LocalityTier::SameZone);
        assert_eq!(az.endpoints, vec!["https://10.10.1.11:8443"]);

        // Two consecutive 5xx responses quarantine `es-mad-1a` -> automatic SameRegion failover!
        assert_eq!(
            reg.record_upstream_outcome("payments-core", "es-mad-1a", true, 2_000)
                .unwrap(),
            None
        );
        let until = reg
            .record_upstream_outcome("payments-core", "es-mad-1a", true, 2_100)
            .unwrap();
        assert_eq!(until, Some(7_100));

        let region =
            reg.select_locality_endpoints("payments-core", "eu-south", "eu-south-1a", 2_500);
        assert_eq!(region.tier, LocalityTier::SameRegion);
        assert_eq!(region.endpoints, vec!["https://10.10.2.12:8443"]);

        // Quarantine expiry restores SameZone locality automatically!
        let restored =
            reg.select_locality_endpoints("payments-core", "eu-south", "eu-south-1a", 7_500);
        assert_eq!(restored.tier, LocalityTier::SameZone);
    }

    #[test]
    fn engages_self_preservation_during_mass_partition_and_blocks_stale_lease_epochs() {
        let mut reg = LocalityAwareDiscoveryRegistry::new(sample_policy()).unwrap();
        for idx in 0..4u64 {
            let inst = format!("node-{idx}");
            let ep = format!("https://10.0.0.{}:9443", idx + 10);
            reg.register_or_renew(
                LeaseRegistrationSpec {
                    service_id: "fix-router",
                    instance_id: &inst,
                    endpoint: &ep,
                    region: "eu-west",
                    availability_zone: "eu-west-1a",
                    lease_epoch: 5,
                },
                1_000,
            )
            .unwrap();
        }

        // Stale epoch (< 5) is fenced out
        assert!(matches!(
            reg.register_or_renew(
                LeaseRegistrationSpec {
                    service_id: "fix-router",
                    instance_id: "node-0",
                    endpoint: "https://10.0.0.10:9443",
                    region: "eu-west",
                    availability_zone: "eu-west-1a",
                    lease_epoch: 4,
                },
                2_000,
            ),
            Err(DiscoveryRegistryError::StaleLeaseEpoch {
                current_epoch: 5,
                offered_epoch: 4
            })
        ));

        // 4/4 (100% >= 75%) missed heartbeats at t=20_000 -> Self-Preservation protects routing table!
        let report = reg.evict_expired_with_self_preservation(20_000);
        assert!(report.self_preservation_engaged);
        assert_eq!(report.evicted_instances, 0);

        // Renew 3 of 4 nodes at t=21_000 -> only 1/4 (25% < 75%) expired -> genuine dead node evicted!
        for idx in 0..3u64 {
            let inst = format!("node-{idx}");
            let ep = format!("https://10.0.0.{}:9443", idx + 10);
            reg.register_or_renew(
                LeaseRegistrationSpec {
                    service_id: "fix-router",
                    instance_id: &inst,
                    endpoint: &ep,
                    region: "eu-west",
                    availability_zone: "eu-west-1a",
                    lease_epoch: 6,
                },
                21_000,
            )
            .unwrap();
        }
        let report2 = reg.evict_expired_with_self_preservation(22_000);
        assert!(!report2.self_preservation_engaged);
        assert_eq!(report2.evicted_instances, 1);
    }
}
