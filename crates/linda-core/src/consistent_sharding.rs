//! Planet-scale horizontal data & cache partitioning (`linda_core::consistent_sharding`):
//! - Karger's Virtual-Node Consistent Hashing Ring with Availability-Zone anti-affinity,
//! - Mirrokni/Thorup/Zadimoghaddam **Consistent Hashing with Bounded Loads** $(1 + \epsilon)$,
//! - Lamping & Veach stateless $O(\ln N)$ **Jump Consistent Hash**.
//!
//! Pure `std` (`std::sync::RwLock` with poison recovery) and zero external crates.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Basis-point scale (`10_000` = `1.00x`). Default `12_500` = `1.25x` (`epsilon = 0.25`).
pub const SHARD_LOAD_BPS_SCALE: u32 = 10_000;
/// Default bounded-load factor (`1.25x` average shard load).
pub const DEFAULT_BOUNDED_LOAD_BPS: u32 = 12_500;
/// Default virtual nodes per unit of shard weight.
pub const DEFAULT_VNODES_PER_WEIGHT: u16 = 64;

/// Metadata for a physical database or cache shard node in a horizontal cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShardNode {
    pub node_id: String,
    pub zone: String,
    pub endpoint: String,
    pub weight: u16,
    pub healthy: bool,
}

impl ShardNode {
    /// Validates and constructs a [`ShardNode`].
    pub fn new(
        node_id: impl Into<String>,
        zone: impl Into<String>,
        endpoint: impl Into<String>,
        weight: u16,
    ) -> Result<Self, DomainError> {
        let id = node_id.into().trim().to_owned();
        let zn = zone.into().trim().to_owned();
        let ep = endpoint.into().trim().to_owned();
        if id.is_empty() || zn.is_empty() || ep.is_empty() || weight == 0 {
            return Err(DomainError::validation(
                "sharding.invalid_node",
                "Shard node_id, zone, endpoint must be non-empty and weight >= 1",
            ));
        }
        Ok(Self {
            node_id: id,
            zone: zn,
            endpoint: ep,
            weight,
            healthy: true,
        })
    }
}

/// Deterministic shard placement result with primary + zone-diverse replicas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShardRoutePlan {
    pub key_hash: u64,
    pub virtual_token: u64,
    pub primary: ShardNode,
    pub replicas: Vec<ShardNode>,
    pub spilled_over: bool,
}

/// Clean Architecture port for horizontal tenant/entity shard resolution.
pub trait ShardRouterPort: Send + Sync {
    /// Routes `(tenant_id, entity_key)` to a primary shard + replica set.
    fn route_tenant_key(
        &self,
        tenant_id: &str,
        entity_key: &str,
    ) -> Result<ShardRoutePlan, DomainError>;
}

/// Deterministic 64-bit FNV-1a + SplitMix64 (Stafford Mix13) avalanche hash for ring placement.
#[must_use]
pub fn hash64_deterministic(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// Lamping & Veach stateless $O(\ln N)$ Jump Consistent Hash mapping `key_hash` into `0..num_buckets`.
pub fn jump_consistent_hash(mut key_hash: u64, num_buckets: u32) -> Result<u32, DomainError> {
    if num_buckets == 0 {
        return Err(DomainError::validation(
            "sharding.zero_buckets",
            "jump_consistent_hash requires num_buckets >= 1",
        ));
    }
    let buckets = i64::from(num_buckets);
    let mut b: i64 = -1;
    let mut j: i64 = 0;
    while j < buckets {
        b = j;
        key_hash = key_hash
            .wrapping_mul(2_862_933_555_777_941_757)
            .wrapping_add(1);
        let numerator = ((b + 1) as f64) * ((1u64 << 31) as f64);
        let denominator = ((key_hash >> 33).wrapping_add(1)) as f64;
        j = (numerator / denominator) as i64;
    }
    Ok(b as u32)
}

/// Thread-safe Bounded-Load Consistent Hash Ring with Availability-Zone replica anti-affinity.
pub struct ConsistentHashRing {
    vnodes_per_weight: u16,
    replication_factor: usize,
    max_load_factor_bps: u32,
    state: RwLock<RingState>,
}

#[derive(Default)]
struct RingState {
    nodes: BTreeMap<String, ShardNode>,
    ring: BTreeMap<u64, String>,
    inflight_loads: BTreeMap<String, u64>,
    total_inflight: u64,
}

impl RingState {
    fn healthy_node_count(&self) -> usize {
        self.nodes.values().filter(|n| n.healthy).count()
    }

    fn collect_az_diverse_replicas(
        &self,
        start_token: u64,
        primary: &ShardNode,
        replication_factor: usize,
    ) -> Vec<ShardNode> {
        let wanted_replicas = replication_factor.saturating_sub(1);
        if wanted_replicas == 0 {
            return Vec::new();
        }
        let mut replicas = Vec::with_capacity(wanted_replicas);
        let mut seen_nodes = BTreeSet::new();
        let mut seen_zones = BTreeSet::new();
        seen_nodes.insert(primary.node_id.clone());
        seen_zones.insert(primary.zone.clone());

        // Pass 1: strict Availability-Zone anti-affinity
        for (_, node_id) in self
            .ring
            .range(start_token..)
            .chain(self.ring.range(..start_token))
        {
            if replicas.len() >= wanted_replicas {
                break;
            }
            if let Some(node) = self.nodes.get(node_id) {
                if node.healthy
                    && !seen_nodes.contains(&node.node_id)
                    && !seen_zones.contains(&node.zone)
                {
                    seen_nodes.insert(node.node_id.clone());
                    seen_zones.insert(node.zone.clone());
                    replicas.push(node.clone());
                }
            }
        }

        // Pass 2: if cluster has fewer zones than replication_factor, fill with remaining distinct nodes
        if replicas.len() < wanted_replicas {
            for (_, node_id) in self
                .ring
                .range(start_token..)
                .chain(self.ring.range(..start_token))
            {
                if replicas.len() >= wanted_replicas {
                    break;
                }
                if let Some(node) = self.nodes.get(node_id) {
                    if node.healthy && seen_nodes.insert(node.node_id.clone()) {
                        replicas.push(node.clone());
                    }
                }
            }
        }
        replicas
    }
}

impl ConsistentHashRing {
    /// Creates a new consistent hash ring.
    pub fn new(
        vnodes_per_weight: u16,
        replication_factor: usize,
        max_load_factor_bps: u32,
    ) -> Result<Self, DomainError> {
        if vnodes_per_weight == 0 || replication_factor == 0 || max_load_factor_bps < 10_000 {
            return Err(DomainError::validation(
                "sharding.invalid_ring_config",
                "vnodes >= 1, replication_factor >= 1, and max_load_factor_bps >= 10000 required",
            ));
        }
        Ok(Self {
            vnodes_per_weight,
            replication_factor,
            max_load_factor_bps,
            state: RwLock::new(RingState::default()),
        })
    }

    /// Registers or updates a shard node and rebuilds its virtual tokens on the 64-bit ring.
    pub fn upsert_node(&self, node: ShardNode) {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = node.node_id.clone();
        guard.ring.retain(|_, owner| owner != &id);
        let total_vnodes = u32::from(self.vnodes_per_weight) * u32::from(node.weight);
        for vnode_idx in 0..total_vnodes {
            let label = format!("{id}#vnode-{vnode_idx}");
            let token = hash64_deterministic(label.as_bytes());
            guard.ring.insert(token, id.clone());
        }
        guard.inflight_loads.entry(id.clone()).or_insert(0);
        guard.nodes.insert(id, node);
    }

    /// Marks a node healthy or unhealthy without changing virtual ring topology.
    pub fn set_node_health(&self, node_id: &str, healthy: bool) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let node = guard.nodes.get_mut(node_id.trim()).ok_or_else(|| {
            DomainError::not_found(
                "sharding.unknown_node",
                format!("Shard node `{node_id}` is not registered"),
            )
        })?;
        node.healthy = healthy;
        Ok(())
    }

    /// Resolves key placement without mutating active bounded-load counters.
    pub fn resolve_key(&self, composite_key: &str) -> Result<ShardRoutePlan, DomainError> {
        let key_hash = hash64_deterministic(composite_key.as_bytes());
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.healthy_node_count() == 0 {
            return Err(DomainError::infrastructure(
                "sharding.no_healthy_shards",
                "ConsistentHashRing has zero healthy shard nodes",
            ));
        }

        for (&vtoken, node_id) in guard
            .ring
            .range(key_hash..)
            .chain(guard.ring.range(..key_hash))
        {
            if let Some(primary) = guard.nodes.get(node_id) {
                if primary.healthy {
                    let replicas =
                        guard.collect_az_diverse_replicas(vtoken, primary, self.replication_factor);
                    return Ok(ShardRoutePlan {
                        key_hash,
                        virtual_token: vtoken,
                        primary: primary.clone(),
                        replicas,
                        spilled_over: false,
                    });
                }
            }
        }
        Err(DomainError::infrastructure(
            "sharding.ring_empty",
            "Unable to resolve healthy shard node on ring",
        ))
    }

    /// Acquires a bounded-load slot for `composite_key`, spilling clockwise when the primary
    /// shard exceeds `ceil((total_inflight + 1) / healthy_nodes * max_load_factor)`.
    pub fn acquire_bounded_slot(&self, composite_key: &str) -> Result<ShardRoutePlan, DomainError> {
        let key_hash = hash64_deterministic(composite_key.as_bytes());
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let healthy = guard.healthy_node_count() as u64;
        if healthy == 0 {
            return Err(DomainError::infrastructure(
                "sharding.no_healthy_shards",
                "ConsistentHashRing has zero healthy shard nodes",
            ));
        }

        let next_total = guard.total_inflight.saturating_add(1);
        let num = next_total.saturating_mul(u64::from(self.max_load_factor_bps));
        let den = healthy.saturating_mul(u64::from(SHARD_LOAD_BPS_SCALE));
        let max_cap_per_node = num.div_ceil(den).max(1);

        let mut skipped_overloaded = false;
        let mut chosen: Option<(u64, ShardNode)> = None;
        for (&vtoken, node_id) in guard
            .ring
            .range(key_hash..)
            .chain(guard.ring.range(..key_hash))
        {
            if let Some(candidate) = guard.nodes.get(node_id) {
                if !candidate.healthy {
                    continue;
                }
                let current_load = guard.inflight_loads.get(node_id).copied().unwrap_or(0);
                if current_load < max_cap_per_node {
                    chosen = Some((vtoken, candidate.clone()));
                    break;
                }
                skipped_overloaded = true;
            }
        }

        let (virtual_token, primary) = chosen.ok_or_else(|| {
            DomainError::rate_limited("All healthy shards reached bounded-load capacity")
        })?;
        *guard
            .inflight_loads
            .entry(primary.node_id.clone())
            .or_insert(0) += 1;
        guard.total_inflight = next_total;
        let replicas =
            guard.collect_az_diverse_replicas(virtual_token, &primary, self.replication_factor);

        Ok(ShardRoutePlan {
            key_hash,
            virtual_token,
            primary,
            replicas,
            spilled_over: skipped_overloaded,
        })
    }

    /// Releases a previously acquired bounded-load slot on `node_id`.
    pub fn release_bounded_slot(&self, node_id: &str) {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(slot) = guard.inflight_loads.get_mut(node_id) {
            if *slot > 0 {
                *slot -= 1;
                guard.total_inflight = guard.total_inflight.saturating_sub(1);
            }
        }
    }

    /// Current active load on `node_id`.
    #[must_use]
    pub fn inflight_load(&self, node_id: &str) -> u64 {
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.inflight_loads.get(node_id).copied().unwrap_or(0)
    }
}

impl ShardRouterPort for ConsistentHashRing {
    fn route_tenant_key(
        &self,
        tenant_id: &str,
        entity_key: &str,
    ) -> Result<ShardRoutePlan, DomainError> {
        if tenant_id.trim().is_empty() || entity_key.trim().is_empty() {
            return Err(DomainError::validation(
                "sharding.empty_routing_key",
                "Both tenant_id and entity_key must be non-empty",
            ));
        }
        let composite = format!("{}:{}", tenant_id.trim(), entity_key.trim());
        self.resolve_key(&composite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consistent_ring_enforces_multi_zone_anti_affinity_and_minimal_key_movement() {
        let ring = ConsistentHashRing::new(64, 3, DEFAULT_BOUNDED_LOAD_BPS).expect("valid ring");
        ring.upsert_node(
            ShardNode::new("shard-0", "eu-west-1a", "http://10.0.1.10:8080", 1).unwrap(),
        );
        ring.upsert_node(
            ShardNode::new("shard-1", "eu-west-1b", "http://10.0.2.10:8080", 1).unwrap(),
        );
        ring.upsert_node(
            ShardNode::new("shard-2", "eu-west-1c", "http://10.0.3.10:8080", 1).unwrap(),
        );

        let mut initial_owners = Vec::with_capacity(1_000);
        for i in 0..1_000 {
            let plan = ring
                .route_tenant_key("tenant-alpha", &format!("order-{i}"))
                .expect("route plan");
            assert_eq!(plan.replicas.len(), 2);
            let mut zones = BTreeSet::new();
            zones.insert(plan.primary.zone.clone());
            for rep in &plan.replicas {
                assert!(
                    zones.insert(rep.zone.clone()),
                    "replicas must span distinct availability zones"
                );
            }
            initial_owners.push(plan.primary.node_id);
        }

        // Add a 4th shard node: theoretical remapping is ~1/4 (25%). Must stay well below 35%.
        ring.upsert_node(
            ShardNode::new("shard-3", "eu-west-1a", "http://10.0.4.10:8080", 1).unwrap(),
        );
        let mut moved = 0usize;
        for (i, prev_owner) in initial_owners.iter().enumerate() {
            let next_plan = ring
                .route_tenant_key("tenant-alpha", &format!("order-{i}"))
                .expect("post-scale route");
            if &next_plan.primary.node_id != prev_owner {
                moved += 1;
            }
        }
        assert!(
            (150..=350).contains(&moved),
            "expected ~250 moved keys out of 1000 on 3->4 scale-out, got {moved}"
        );

        // Verify stateless Jump Consistent Hash uniformity & determinism
        let b1 = jump_consistent_hash(hash64_deterministic(b"tenant-99"), 16).unwrap();
        let b2 = jump_consistent_hash(hash64_deterministic(b"tenant-99"), 16).unwrap();
        assert_eq!(b1, b2);
        assert!(b1 < 16);
        assert!(jump_consistent_hash(42, 0).is_err());
    }

    #[test]
    fn bounded_load_consistent_hashing_spills_hot_shard_within_epsilon_ceiling() {
        let ring = ConsistentHashRing::new(64, 2, 12_500).expect("valid bounded ring");
        for idx in 0..4 {
            ring.upsert_node(
                ShardNode::new(
                    format!("shard-{idx}"),
                    format!("zone-{}", idx % 2),
                    format!("http://10.0.{idx}.10:8080"),
                    1,
                )
                .unwrap(),
            );
        }

        // Hammer the exact same celebrity key 40 times concurrently:
        // With 4 shards and epsilon = 0.25, max capacity per shard at 40 total inflight is ceil(40/4 * 1.25) = 13.
        let mut spilled_count = 0usize;
        let mut assigned_nodes = Vec::with_capacity(40);
        for _ in 0..40 {
            let plan = ring
                .acquire_bounded_slot("celebrity-tenant:flash-sale")
                .expect("bounded slot");
            if plan.spilled_over {
                spilled_count += 1;
            }
            assigned_nodes.push(plan.primary.node_id);
        }

        assert!(spilled_count > 0, "hot key burst must spill clockwise");
        for idx in 0..4 {
            let load = ring.inflight_load(&format!("shard-{idx}"));
            assert!(
                load <= 13,
                "shard-{idx} load {load} exceeded bounded-load ceiling 13"
            );
        }
        for node_id in assigned_nodes {
            ring.release_bounded_slot(&node_id);
        }
        assert_eq!(ring.inflight_load("shard-0"), 0);
    }
}
