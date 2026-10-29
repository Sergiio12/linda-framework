//! Multi-Region Geo-Locality, Sovereign Data-Residency & Latency-Weighted Failover Router
//! (`linda_core::geo_federation`).
//!
//! Routes requests across planet-scale regions (`eu-west-1`, `eu-central-1`, `us-east-1`, etc.)
//! ordered by EWMA RTT latency while strictly enforcing sovereign data-residency boundaries
//! (e.g., `EU` GDPR tenants never fail over outside `EU` regions) and regional evacuation.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Operational health state of a federated region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionHealthState {
    Healthy,
    Degraded,
    Evacuated,
}

impl RegionHealthState {
    const fn penalty_ms(self) -> u32 {
        match self {
            Self::Healthy => 0,
            Self::Degraded => 500,
            Self::Evacuated => u32::MAX,
        }
    }
}

/// Metadata and live EWMA latency of a federated regional cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionEndpoint {
    pub region_id: String,
    pub residency_zone: String,
    pub base_url: String,
    pub ewma_rtt_ms: u32,
    pub state: RegionHealthState,
}

/// Ordered routing plan with primary target region and fallback chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoRoutePlan {
    pub primary_region: String,
    pub primary_url: String,
    pub fallback_regions: Vec<String>,
    pub residency_enforced: bool,
}

/// Clean Architecture port for multi-region geo-federation and sovereign failover.
pub trait GeoFederationPort: Send + Sync {
    fn upsert_region(&self, endpoint: RegionEndpoint) -> Result<(), DomainError>;
    fn record_rtt_sample(&self, region_id: &str, rtt_ms: u32) -> Result<u32, DomainError>;
    fn set_region_state(
        &self,
        region_id: &str,
        state: RegionHealthState,
    ) -> Result<(), DomainError>;
    fn plan_route(
        &self,
        required_residency_zone: Option<&str>,
    ) -> Result<GeoRoutePlan, DomainError>;
}

fn validate_label(raw: &str, field: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(DomainError::validation(
            "geo.invalid_identifier",
            format!("{field} must be 1..=64 ASCII [A-Za-z0-9_-] characters"),
        ));
    }
    Ok(trimmed.to_owned())
}

fn validate_url(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) || trimmed.len() > 256 {
        return Err(DomainError::validation(
            "geo.invalid_url",
            "Regional base_url must start with http:// or https://",
        ));
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

/// Thread-safe multi-region router combining EWMA latency scoring with sovereign zone pinning.
pub struct GeoFederationRouter {
    local_region: String,
    regions: RwLock<BTreeMap<String, RegionEndpoint>>,
}

impl GeoFederationRouter {
    pub fn new(
        local_region: impl Into<String>,
        local_zone: impl Into<String>,
        local_url: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let reg = validate_label(&local_region.into(), "local_region")?;
        let zone = validate_label(&local_zone.into(), "local_zone")?.to_ascii_uppercase();
        let url = validate_url(&local_url.into())?;

        let mut map = BTreeMap::new();
        map.insert(
            reg.clone(),
            RegionEndpoint {
                region_id: reg.clone(),
                residency_zone: zone,
                base_url: url,
                ewma_rtt_ms: 1,
                state: RegionHealthState::Healthy,
            },
        );
        Ok(Self {
            local_region: reg,
            regions: RwLock::new(map),
        })
    }

    #[must_use]
    pub fn local_region(&self) -> &str {
        &self.local_region
    }
}

impl GeoFederationPort for GeoFederationRouter {
    fn upsert_region(&self, mut endpoint: RegionEndpoint) -> Result<(), DomainError> {
        endpoint.region_id = validate_label(&endpoint.region_id, "region_id")?;
        endpoint.residency_zone =
            validate_label(&endpoint.residency_zone, "residency_zone")?.to_ascii_uppercase();
        endpoint.base_url = validate_url(&endpoint.base_url)?;
        let mut guard = self
            .regions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(endpoint.region_id.clone(), endpoint);
        Ok(())
    }

    fn record_rtt_sample(&self, region_id: &str, rtt_ms: u32) -> Result<u32, DomainError> {
        let mut guard = self
            .regions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ep = guard.get_mut(region_id.trim()).ok_or_else(|| {
            DomainError::not_found(
                "geo.region",
                format!("Unknown federated region `{region_id}`"),
            )
        })?;
        // Alpha = 0.25 EWMA smoothing: 3/4 previous + 1/4 sample.
        let blended = (u64::from(ep.ewma_rtt_ms) * 3 + u64::from(rtt_ms)) / 4;
        ep.ewma_rtt_ms = (blended.max(1)) as u32;
        Ok(ep.ewma_rtt_ms)
    }

    fn set_region_state(
        &self,
        region_id: &str,
        state: RegionHealthState,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .regions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ep = guard.get_mut(region_id.trim()).ok_or_else(|| {
            DomainError::not_found(
                "geo.region",
                format!("Unknown federated region `{region_id}`"),
            )
        })?;
        ep.state = state;
        Ok(())
    }

    fn plan_route(
        &self,
        required_residency_zone: Option<&str>,
    ) -> Result<GeoRoutePlan, DomainError> {
        let normalized_zone = match required_residency_zone {
            Some(z) => Some(validate_label(z, "residency_zone")?.to_ascii_uppercase()),
            None => None,
        };
        let guard = self
            .regions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let mut candidates: Vec<&RegionEndpoint> = guard
            .values()
            .filter(|ep| {
                ep.state != RegionHealthState::Evacuated
                    && normalized_zone
                        .as_ref()
                        .is_none_or(|z| &ep.residency_zone == z)
            })
            .collect();

        if candidates.is_empty() {
            return Err(DomainError::conflict(
                "geo.no_healthy_region",
                "No healthy federated region available satisfying data-residency policy",
            ));
        }

        candidates.sort_by_key(|ep| {
            (
                ep.ewma_rtt_ms.saturating_add(ep.state.penalty_ms()),
                ep.region_id != self.local_region,
                ep.region_id.as_str(),
            )
        });

        let primary = candidates[0];
        let fallback_regions = candidates[1..]
            .iter()
            .map(|ep| ep.region_id.clone())
            .collect();

        Ok(GeoRoutePlan {
            primary_region: primary.region_id.clone(),
            primary_url: primary.base_url.clone(),
            fallback_regions,
            residency_enforced: normalized_zone.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_lowest_rtt_healthy_region_and_evacuates_failed_primary() {
        let router =
            GeoFederationRouter::new("eu-south-madrid", "EU", "https://mad.api.linda.internal")
                .expect("valid router");
        router
            .upsert_region(RegionEndpoint {
                region_id: "eu-central-frankfurt".to_owned(),
                residency_zone: "EU".to_owned(),
                base_url: "https://fra.api.linda.internal".to_owned(),
                ewma_rtt_ms: 28,
                state: RegionHealthState::Healthy,
            })
            .unwrap();
        router
            .upsert_region(RegionEndpoint {
                region_id: "us-east-virginia".to_owned(),
                residency_zone: "US".to_owned(),
                base_url: "https://iad.api.linda.internal".to_owned(),
                ewma_rtt_ms: 95,
                state: RegionHealthState::Healthy,
            })
            .unwrap();

        let initial = router.plan_route(None).unwrap();
        assert_eq!(initial.primary_region, "eu-south-madrid");
        assert_eq!(
            initial.fallback_regions,
            vec!["eu-central-frankfurt", "us-east-virginia"]
        );

        router
            .set_region_state("eu-south-madrid", RegionHealthState::Evacuated)
            .unwrap();
        let evacuated = router.plan_route(None).unwrap();
        assert_eq!(evacuated.primary_region, "eu-central-frankfurt");
    }

    #[test]
    fn enforces_sovereign_data_residency_boundary_never_leaking_across_zones() {
        let router =
            GeoFederationRouter::new("eu-south-madrid", "EU", "https://mad.api.linda.internal")
                .unwrap();
        router
            .upsert_region(RegionEndpoint {
                region_id: "us-east-virginia".to_owned(),
                residency_zone: "US".to_owned(),
                base_url: "https://iad.api.linda.internal".to_owned(),
                ewma_rtt_ms: 5,
                state: RegionHealthState::Healthy,
            })
            .unwrap();

        let eu_plan = router.plan_route(Some("EU")).unwrap();
        assert_eq!(eu_plan.primary_region, "eu-south-madrid");
        assert!(eu_plan.fallback_regions.is_empty());
        assert!(eu_plan.residency_enforced);

        router
            .set_region_state("eu-south-madrid", RegionHealthState::Evacuated)
            .unwrap();
        assert!(router.plan_route(Some("EU")).is_err());
    }
}
