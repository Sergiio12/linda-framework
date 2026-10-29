//! Planet-scale SWIM Gossip Cluster Membership, Incarnation Refutation & Hayashibara
//! $\Phi$-Accrual Failure Detector (`linda_core::swim_gossip`).
//!
//! Replaces $O(N^2)$ all-to-all heartbeats with $O(1)$ per-node gossip dissemination and
//! adaptive suspicion scoring $\phi(t)$ resilient to transient GC/network jitter.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, VecDeque};
use std::sync::RwLock;

/// Lifecycle state of a peer in the SWIM membership protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemberLifecycleState {
    Alive,
    Suspect,
    Left,
    ConfirmDead,
}

/// Snapshot of a cluster peer's gossip state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterMemberRecord {
    pub node_id: String,
    pub endpoint: String,
    pub zone: String,
    pub incarnation: u64,
    pub state: MemberLifecycleState,
    pub last_seen_ms: u64,
}

/// Clean Architecture port for cluster membership & failure-detection gossip.
pub trait ClusterMembershipPort: Send + Sync {
    fn alive_members(&self) -> Vec<ClusterMemberRecord>;
    fn local_node_id(&self) -> &str;
}

/// Hayashibara $\Phi$-Accrual failure detector over a bounded sliding window of inter-arrival intervals.
#[derive(Debug, Clone)]
pub struct PhiAccrualDetector {
    max_samples: usize,
    min_std_dev_ms: f64,
    last_heartbeat_ms: Option<u64>,
    intervals_ms: VecDeque<f64>,
}

impl PhiAccrualDetector {
    pub fn new(max_samples: usize, min_std_dev_ms: f64) -> Result<Self, DomainError> {
        if max_samples < 4 || !min_std_dev_ms.is_finite() || min_std_dev_ms <= 0.0 {
            return Err(DomainError::validation(
                "swim.invalid_phi_detector",
                "max_samples >= 4 and finite min_std_dev_ms > 0.0 required",
            ));
        }
        Ok(Self {
            max_samples,
            min_std_dev_ms,
            last_heartbeat_ms: None,
            intervals_ms: VecDeque::with_capacity(max_samples),
        })
    }

    pub fn record_heartbeat(&mut self, now_ms: u64) {
        if let Some(prev) = self.last_heartbeat_ms {
            let delta = now_ms.saturating_sub(prev).max(1) as f64;
            if self.intervals_ms.len() >= self.max_samples {
                self.intervals_ms.pop_front();
            }
            self.intervals_ms.push_back(delta);
        }
        self.last_heartbeat_ms = Some(now_ms);
    }

    /// Computes $\phi(t_{\text{now}}) = -\log_{10}(P_{\text{later}}(t_{\text{now}} - T_{\text{last}}))$
    /// using Hayashibara/Akka's numerically stable logistic normal-tail approximation.
    #[must_use]
    pub fn phi_at(&self, now_ms: u64) -> f64 {
        let Some(last_ms) = self.last_heartbeat_ms else {
            return 0.0;
        };
        if self.intervals_ms.is_empty() {
            return 0.0;
        }
        let elapsed = now_ms.saturating_sub(last_ms) as f64;
        let n = self.intervals_ms.len() as f64;
        let mean = self.intervals_ms.iter().sum::<f64>() / n;
        let variance = self
            .intervals_ms
            .iter()
            .map(|&x| {
                let d = x - mean;
                d * d
            })
            .sum::<f64>()
            / n;
        let std_dev = variance.sqrt().max(self.min_std_dev_ms);
        let y = (elapsed - mean) / std_dev;
        let exponent = -y * (1.5976 + 0.070566 * y * y);
        if exponent < -200.0 {
            return 100.0;
        }
        let e = exponent.exp();
        let p_later = if elapsed > mean {
            e / (1.0 + e)
        } else {
            1.0 - 1.0 / (1.0 + e)
        };
        if p_later <= 1e-100 {
            100.0
        } else {
            (-p_later.log10()).clamp(0.0, 100.0)
        }
    }
}

struct PeerSlot {
    record: ClusterMemberRecord,
    detector: PhiAccrualDetector,
}

/// Thread-safe SWIM Gossip Membership Engine with incarnation-based false-suspicion refutation.
pub struct SwimGossipEngine {
    local_node_id: String,
    suspect_phi: f64,
    dead_phi: f64,
    peers: RwLock<BTreeMap<String, PeerSlot>>,
}

impl SwimGossipEngine {
    pub fn new(
        local_node_id: impl Into<String>,
        local_endpoint: impl Into<String>,
        local_zone: impl Into<String>,
        suspect_phi: f64,
        dead_phi: f64,
        now_ms: u64,
    ) -> Result<Self, DomainError> {
        let id = local_node_id.into().trim().to_owned();
        let ep = local_endpoint.into().trim().to_owned();
        let zn = local_zone.into().trim().to_owned();
        if id.is_empty()
            || ep.is_empty()
            || zn.is_empty()
            || !suspect_phi.is_finite()
            || !dead_phi.is_finite()
            || suspect_phi <= 0.0
            || dead_phi <= suspect_phi
        {
            return Err(DomainError::validation(
                "swim.invalid_engine_config",
                "non-empty node_id/endpoint/zone and 0 < suspect_phi < dead_phi required",
            ));
        }
        let mut det = PhiAccrualDetector::new(64, 25.0)?;
        det.record_heartbeat(now_ms);
        let mut map = BTreeMap::new();
        map.insert(
            id.clone(),
            PeerSlot {
                record: ClusterMemberRecord {
                    node_id: id.clone(),
                    endpoint: ep,
                    zone: zn,
                    incarnation: 0,
                    state: MemberLifecycleState::Alive,
                    last_seen_ms: now_ms,
                },
                detector: det,
            },
        );
        Ok(Self {
            local_node_id: id,
            suspect_phi,
            dead_phi,
            peers: RwLock::new(map),
        })
    }

    /// Applies an incoming gossip rumour (`Alive`, `Suspect`, `ConfirmDead`, `Left`),
    /// enforcing SWIM precedence rules and automatic self-refutation (`incarnation + 1`)
    /// when a remote peer falsely suspects `local_node_id`.
    pub fn apply_rumour(
        &self,
        peer_id: &str,
        endpoint: &str,
        zone: &str,
        incarnation: u64,
        state: MemberLifecycleState,
        now_ms: u64,
    ) -> Result<ClusterMemberRecord, DomainError> {
        let pid = peer_id.trim();
        let ep = endpoint.trim();
        let zn = zone.trim();
        if pid.is_empty() || ep.is_empty() || zn.is_empty() {
            return Err(DomainError::validation(
                "swim.empty_peer_identity",
                "peer_id, endpoint, and zone must be non-empty",
            ));
        }

        let mut guard = self
            .peers
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if pid == self.local_node_id {
            let slot = guard
                .get_mut(pid)
                .expect("local_node_id always seeded in SwimGossipEngine");
            if state != MemberLifecycleState::Alive && incarnation >= slot.record.incarnation {
                slot.record.incarnation = incarnation.saturating_add(1);
                slot.record.state = MemberLifecycleState::Alive;
                slot.record.last_seen_ms = now_ms;
            }
            return Ok(slot.record.clone());
        }

        if let Some(slot) = guard.get_mut(pid) {
            if incarnation > slot.record.incarnation
                || (incarnation == slot.record.incarnation && state > slot.record.state)
            {
                slot.record.incarnation = incarnation;
                slot.record.state = state;
                slot.record.endpoint = ep.to_owned();
                slot.record.zone = zn.to_owned();
                slot.record.last_seen_ms = now_ms;
                if state == MemberLifecycleState::Alive {
                    slot.detector.record_heartbeat(now_ms);
                }
            } else if incarnation == slot.record.incarnation
                && state == MemberLifecycleState::Alive
                && slot.record.state == MemberLifecycleState::Alive
            {
                slot.record.last_seen_ms = now_ms;
                slot.detector.record_heartbeat(now_ms);
            }
            return Ok(slot.record.clone());
        }

        let mut det = PhiAccrualDetector::new(64, 25.0)?;
        if state == MemberLifecycleState::Alive {
            det.record_heartbeat(now_ms);
        }
        let rec = ClusterMemberRecord {
            node_id: pid.to_owned(),
            endpoint: ep.to_owned(),
            zone: zn.to_owned(),
            incarnation,
            state,
            last_seen_ms: now_ms,
        };
        guard.insert(
            pid.to_owned(),
            PeerSlot {
                record: rec.clone(),
                detector: det,
            },
        );
        Ok(rec)
    }

    /// Evaluates $\phi(t_{\text{now}})$ across all remote peers, transitioning `Alive -> Suspect -> ConfirmDead`.
    pub fn sweep_accrual(&self, now_ms: u64) -> Vec<ClusterMemberRecord> {
        let mut guard = self
            .peers
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut changed = Vec::new();
        for (node_id, slot) in guard.iter_mut() {
            if node_id == &self.local_node_id {
                continue;
            }
            if matches!(
                slot.record.state,
                MemberLifecycleState::Left | MemberLifecycleState::ConfirmDead
            ) {
                continue;
            }
            let phi = slot.detector.phi_at(now_ms);
            let next_state = if phi >= self.dead_phi {
                MemberLifecycleState::ConfirmDead
            } else if phi >= self.suspect_phi {
                MemberLifecycleState::Suspect
            } else {
                slot.record.state
            };
            if next_state != slot.record.state {
                slot.record.state = next_state;
                changed.push(slot.record.clone());
            }
        }
        changed
    }

    #[must_use]
    pub fn get_member(&self, node_id: &str) -> Option<ClusterMemberRecord> {
        let guard = self
            .peers
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.get(node_id).map(|s| s.record.clone())
    }
}

impl ClusterMembershipPort for SwimGossipEngine {
    fn alive_members(&self) -> Vec<ClusterMemberRecord> {
        let guard = self
            .peers
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .values()
            .filter(|s| s.record.state == MemberLifecycleState::Alive)
            .map(|s| s.record.clone())
            .collect()
    }

    fn local_node_id(&self) -> &str {
        &self.local_node_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phi_accrual_detector_adapts_to_jitter_and_flags_stalled_peers() {
        let mut det = PhiAccrualDetector::new(32, 20.0).expect("valid detector");
        let mut t = 1_000u64;
        for step in [100u64, 105, 95, 102, 98, 100, 104, 96] {
            t += step;
            det.record_heartbeat(t);
        }
        let healthy_phi = det.phi_at(t + 110);
        assert!(healthy_phi < 2.0, "expected low phi, got {healthy_phi}");

        let stalled_phi = det.phi_at(t + 1_500);
        assert!(
            stalled_phi >= 8.0,
            "expected stalled phi >= 8.0, got {stalled_phi}"
        );
    }

    #[test]
    fn swim_gossip_converges_cluster_membership_and_refutes_false_suspicion() {
        let engine =
            SwimGossipEngine::new("node-eu-1", "10.0.1.10:7946", "eu-west-1a", 3.0, 8.0, 1_000)
                .expect("valid swim engine");

        let self_refuted = engine
            .apply_rumour(
                "node-eu-1",
                "10.0.1.10:7946",
                "eu-west-1a",
                0,
                MemberLifecycleState::Suspect,
                1_050,
            )
            .expect("refute self");
        assert_eq!(self_refuted.state, MemberLifecycleState::Alive);
        assert_eq!(self_refuted.incarnation, 1);

        for step in 0..8 {
            engine
                .apply_rumour(
                    "node-us-2",
                    "10.0.2.20:7946",
                    "us-east-1b",
                    1,
                    MemberLifecycleState::Alive,
                    2_000 + step * 100,
                )
                .unwrap();
        }
        assert_eq!(engine.alive_members().len(), 2);

        let _ = engine.sweep_accrual(5_200);
        let dead_peer = engine.get_member("node-us-2").expect("peer record");
        assert_eq!(dead_peer.state, MemberLifecycleState::ConfirmDead);
        assert_eq!(engine.alive_members().len(), 1);
    }
}
