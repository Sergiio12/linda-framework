//! Power-of-Two-Choices (`P2C`) + Peak-EWMA Latency-Aware Load Balancer
//! (`linda_core::p2c_balancer`).
//!
//! Combines Mitzenmacher's Power-of-Two-Choices (`P2C`) randomized candidate pair sampling
//! with Finagle/Linkerd Peak-EWMA instantaneous load (`ewma_rtt_us * (in_flight + 1)`),
//! steering requests away from GC-paused or saturated nodes in $O(1)$ without global coordination.

use std::sync::Mutex;

use crate::architecture::DomainError;

/// Live health and Peak-EWMA load state of a backend node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendNodeLoad {
    pub node_id: String,
    pub endpoint: String,
    pub ewma_rtt_us: u64,
    pub in_flight: u32,
    pub healthy: bool,
}

impl BackendNodeLoad {
    /// Instantaneous Peak-EWMA load score: `ewma_rtt_us * (in_flight + 1)`.
    #[must_use]
    pub const fn load_score(&self) -> u64 {
        self.ewma_rtt_us
            .saturating_mul((self.in_flight as u64).saturating_add(1))
    }
}

/// Selected upstream backend returned by [`P2cPeakEwmaBalancer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedBackend {
    pub node_id: String,
    pub endpoint: String,
    pub load_score: u64,
}

/// Clean Architecture port for latency-aware upstream load balancing.
pub trait LoadBalancerPort: Send + Sync {
    fn upsert_backend(
        &self,
        node_id: &str,
        endpoint: &str,
        initial_rtt_us: u64,
    ) -> Result<(), DomainError>;
    fn set_backend_health(&self, node_id: &str, healthy: bool) -> Result<(), DomainError>;
    fn pick_backend(&self) -> Result<SelectedBackend, DomainError>;
    fn complete_request(
        &self,
        node_id: &str,
        observed_rtt_us: u64,
        success: bool,
    ) -> Result<(), DomainError>;
}

struct P2cState {
    nodes: Vec<BackendNodeLoad>,
    rng_state: u64,
}

impl P2cState {
    fn next_rand(&mut self) -> u64 {
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Thread-safe P2C + Peak-EWMA upstream load balancer.
pub struct P2cPeakEwmaBalancer {
    decay_alpha_bps: u16,
    state: Mutex<P2cState>,
}

impl P2cPeakEwmaBalancer {
    pub fn new(decay_alpha_bps: u16) -> Result<Self, DomainError> {
        if !(1..=10_000).contains(&decay_alpha_bps) {
            return Err(DomainError::validation(
                "p2c.invalid_alpha",
                "P2C decay_alpha_bps must be in 1..=10000 basis points",
            ));
        }
        Ok(Self {
            decay_alpha_bps,
            state: Mutex::new(P2cState {
                nodes: Vec::new(),
                rng_state: 0x243F_6A88_85A3_08D3,
            }),
        })
    }

    #[must_use]
    pub const fn decay_alpha_bps(&self) -> u16 {
        self.decay_alpha_bps
    }

    #[must_use]
    pub fn snapshot_backends(&self) -> Vec<BackendNodeLoad> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nodes
            .clone()
    }
}

impl LoadBalancerPort for P2cPeakEwmaBalancer {
    fn upsert_backend(
        &self,
        node_id: &str,
        endpoint: &str,
        initial_rtt_us: u64,
    ) -> Result<(), DomainError> {
        if node_id.trim().is_empty() || endpoint.trim().is_empty() {
            return Err(DomainError::validation(
                "p2c.invalid_backend",
                "backend node_id and endpoint must not be empty",
            ));
        }
        if initial_rtt_us == 0 {
            return Err(DomainError::validation(
                "p2c.invalid_rtt",
                "initial_rtt_us must be greater than zero",
            ));
        }
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = guard.nodes.iter_mut().find(|n| n.node_id == node_id) {
            existing.endpoint = endpoint.to_owned();
            existing.ewma_rtt_us = initial_rtt_us;
            existing.healthy = true;
        } else {
            guard.nodes.push(BackendNodeLoad {
                node_id: node_id.to_owned(),
                endpoint: endpoint.to_owned(),
                ewma_rtt_us: initial_rtt_us,
                in_flight: 0,
                healthy: true,
            });
        }
        Ok(())
    }

    fn set_backend_health(&self, node_id: &str, healthy: bool) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let node = guard
            .nodes
            .iter_mut()
            .find(|n| n.node_id == node_id)
            .ok_or_else(|| DomainError::not_found("p2c.backend", node_id))?;
        node.healthy = healthy;
        Ok(())
    }

    fn pick_backend(&self) -> Result<SelectedBackend, DomainError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let healthy_indices: Vec<usize> = guard
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, n)| n.healthy.then_some(idx))
            .collect();

        if healthy_indices.is_empty() {
            return Err(DomainError::conflict(
                "p2c.no_healthy_backends",
                "no healthy upstream backends available for P2C selection",
            ));
        }

        let winner_idx = if healthy_indices.len() == 1 {
            healthy_indices[0]
        } else {
            let count = healthy_indices.len();
            let pos_a = (guard.next_rand() as usize) % count;
            let step = 1 + ((guard.next_rand() as usize) % (count - 1));
            let pos_b = (pos_a + step) % count;
            let idx_a = healthy_indices[pos_a];
            let idx_b = healthy_indices[pos_b];
            if guard.nodes[idx_a].load_score() <= guard.nodes[idx_b].load_score() {
                idx_a
            } else {
                idx_b
            }
        };

        let chosen = &mut guard.nodes[winner_idx];
        let load_score = chosen.load_score();
        chosen.in_flight = chosen.in_flight.saturating_add(1);
        Ok(SelectedBackend {
            node_id: chosen.node_id.clone(),
            endpoint: chosen.endpoint.clone(),
            load_score,
        })
    }

    fn complete_request(
        &self,
        node_id: &str,
        observed_rtt_us: u64,
        success: bool,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let node = guard
            .nodes
            .iter_mut()
            .find(|n| n.node_id == node_id)
            .ok_or_else(|| DomainError::not_found("p2c.backend", node_id))?;

        node.in_flight = node.in_flight.saturating_sub(1);
        let sample_us = if success {
            observed_rtt_us.max(1)
        } else {
            observed_rtt_us
                .max(node.ewma_rtt_us)
                .saturating_mul(4)
                .max(50_000)
        };
        let alpha = u128::from(if sample_us > node.ewma_rtt_us {
            self.decay_alpha_bps.max(5_000)
        } else {
            self.decay_alpha_bps
        });
        let updated = ((u128::from(node.ewma_rtt_us) * (10_000 - alpha))
            + (u128::from(sample_us) * alpha))
            / 10_000;
        node.ewma_rtt_us = u64::try_from(updated).unwrap_or(u64::MAX).max(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p2c_peak_ewma_steers_traffic_away_from_high_latency_gc_paused_node() {
        let lb = P2cPeakEwmaBalancer::new(2_500).expect("valid p2c");
        lb.upsert_backend("node-fast-1", "10.0.1.11:8080", 800)
            .unwrap();
        lb.upsert_backend("node-fast-2", "10.0.1.12:8080", 900)
            .unwrap();
        lb.upsert_backend("node-slow-gc", "10.0.1.13:8080", 250_000)
            .unwrap();

        let mut slow_picks = 0usize;
        for _ in 0..30 {
            let picked = lb.pick_backend().unwrap();
            if picked.node_id == "node-slow-gc" {
                slow_picks += 1;
            }
            lb.complete_request(&picked.node_id, 850, true).unwrap();
        }
        // With 2 fast nodes + 1 250ms node, distinct-pair P2C NEVER prefers the 250ms node!
        assert_eq!(slow_picks, 0);
    }

    #[test]
    fn skips_unhealthy_nodes_and_penalizes_failed_responses_instantly() {
        let lb = P2cPeakEwmaBalancer::new(3_000).unwrap();
        lb.upsert_backend("n1", "10.0.0.1:8080", 1_000).unwrap();
        lb.upsert_backend("n2", "10.0.0.2:8080", 1_000).unwrap();

        lb.set_backend_health("n1", false).unwrap();
        let only = lb.pick_backend().unwrap();
        assert_eq!(only.node_id, "n2");
        lb.complete_request("n2", 5_000, false).unwrap();
        assert!(lb.snapshot_backends()[1].ewma_rtt_us >= 20_000);

        lb.set_backend_health("n2", false).unwrap();
        assert!(lb.pick_backend().is_err());
    }
}
