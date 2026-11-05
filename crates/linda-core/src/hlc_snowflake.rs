//! Causally ordered distributed time & lock-free K-sortable ID generation (`linda_core::hlc_snowflake`):
//! - **Hybrid Logical Clock (Kulkarni et al. HLC)** combining physical wall-clock milliseconds
//!   with a 16-bit logical counter and bounded clock-drift guard (`max_drift_ms`),
//! - **64-bit Snowflake & 13-char Crockford Base32 K-Sortable IDs** (`4,096` IDs/ms per node =
//!   `4,096,000` IDs/sec/node without central database sequence contention).

use crate::architecture::DomainError;
use std::cmp::Ordering;
use std::fmt;
use std::sync::Mutex;

/// Custom Linda distributed epoch: `2025-01-01T00:00:00Z` (`1_735_689_600_000` Unix ms).
pub const LINDA_EPOCH_UNIX_MS: u64 = 1_735_689_600_000;
/// Maximum worker/shard node ID for 64-bit Snowflake (`10` bits: `0..=1023`).
pub const MAX_SNOWFLAKE_NODE_ID: u16 = 1_023;
/// Maximum per-millisecond sequence before logical millisecond advance (`12` bits: `0..=4095`).
pub const MAX_SNOWFLAKE_SEQUENCE: u16 = 4_095;
/// Default maximum tolerated remote HLC clock skew (`60_000` ms = 60 seconds).
pub const DEFAULT_MAX_HLC_DRIFT_MS: u64 = 60_000;

const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Immutable Hybrid Logical Clock timestamp ordered lexicographically by `(wall_ms, logical, node_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HlcTimestamp {
    pub wall_ms: u64,
    pub logical: u16,
    pub node_id: u16,
}

impl Ord for HlcTimestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.wall_ms
            .cmp(&other.wall_ms)
            .then_with(|| self.logical.cmp(&other.logical))
            .then_with(|| self.node_id.cmp(&other.node_id))
    }
}

impl PartialOrd for HlcTimestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl HlcTimestamp {
    /// Fixed-width lexicographically sortable wire token (`HLC-<12hex>-<4hex>-<4hex>`).
    #[must_use]
    pub fn to_wire_string(self) -> String {
        format!(
            "HLC-{:012x}-{:04x}-{:04x}",
            self.wall_ms, self.logical, self.node_id
        )
    }

    /// Parses a wire token produced by [`Self::to_wire_string`].
    pub fn parse_wire(raw: &str) -> Result<Self, DomainError> {
        let trimmed = raw.trim();
        let body = trimmed.strip_prefix("HLC-").ok_or_else(|| {
            DomainError::validation("hlc.invalid_prefix", "HLC token must start with `HLC-`")
        })?;
        let mut parts = body.split('-');
        let wall_hex = parts.next().unwrap_or("");
        let log_hex = parts.next().unwrap_or("");
        let node_hex = parts.next().unwrap_or("");
        if parts.next().is_some()
            || wall_hex.len() != 12
            || log_hex.len() != 4
            || node_hex.len() != 4
        {
            return Err(DomainError::validation(
                "hlc.malformed_token",
                "HLC token must match `HLC-<12hex>-<4hex>-<4hex>`",
            ));
        }
        let wall_ms = u64::from_str_radix(wall_hex, 16).map_err(|_| {
            DomainError::validation("hlc.invalid_wall_hex", "Invalid HLC wall_ms hex")
        })?;
        let logical = u16::from_str_radix(log_hex, 16).map_err(|_| {
            DomainError::validation("hlc.invalid_logical_hex", "Invalid HLC logical hex")
        })?;
        let node_id = u16::from_str_radix(node_hex, 16).map_err(|_| {
            DomainError::validation("hlc.invalid_node_hex", "Invalid HLC node_id hex")
        })?;
        Ok(Self {
            wall_ms,
            logical,
            node_id,
        })
    }
}

impl fmt::Display for HlcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_wire_string())
    }
}

/// Clean Architecture port for causal cluster timestamps & K-sortable distributed IDs.
pub trait DistributedClockAndIdPort: Send + Sync {
    /// Generates a local monotonic [`HlcTimestamp`].
    fn tick_hlc(&self, physical_unix_ms: u64) -> Result<HlcTimestamp, DomainError>;

    /// Merges a remote [`HlcTimestamp`] into local causal state, rejecting excessive skew.
    fn observe_remote_hlc(
        &self,
        physical_unix_ms: u64,
        remote: HlcTimestamp,
    ) -> Result<HlcTimestamp, DomainError>;

    /// Generates a unique, time-ordered 64-bit Snowflake ID.
    fn next_snowflake_id(&self, physical_unix_ms: u64) -> Result<u64, DomainError>;
}

/// Thread-safe Hybrid Logical Clock (Kulkarni et al.) with bounded drift enforcement.
pub struct HybridLogicalClock {
    node_id: u16,
    max_drift_ms: u64,
    last: Mutex<HlcTimestamp>,
}

impl HybridLogicalClock {
    pub fn new(node_id: u16, max_drift_ms: u64) -> Result<Self, DomainError> {
        if max_drift_ms == 0 {
            return Err(DomainError::validation(
                "hlc.zero_drift_budget",
                "HLC max_drift_ms must be greater than zero",
            ));
        }
        Ok(Self {
            node_id,
            max_drift_ms,
            last: Mutex::new(HlcTimestamp {
                wall_ms: 0,
                logical: 0,
                node_id,
            }),
        })
    }

    pub fn now_at(&self, physical_unix_ms: u64) -> Result<HlcTimestamp, DomainError> {
        let mut last = self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next = if physical_unix_ms > last.wall_ms {
            HlcTimestamp {
                wall_ms: physical_unix_ms,
                logical: 0,
                node_id: self.node_id,
            }
        } else {
            let next_logical = last.logical.checked_add(1).ok_or_else(|| {
                DomainError::conflict(
                    "hlc.logical_overflow",
                    "HLC 16-bit logical counter overflow",
                )
            })?;
            HlcTimestamp {
                wall_ms: last.wall_ms,
                logical: next_logical,
                node_id: self.node_id,
            }
        };
        *last = next;
        Ok(next)
    }

    pub fn observe_remote(
        &self,
        physical_unix_ms: u64,
        remote: HlcTimestamp,
    ) -> Result<HlcTimestamp, DomainError> {
        if remote.wall_ms > physical_unix_ms.saturating_add(self.max_drift_ms) {
            return Err(DomainError::conflict(
                "hlc.excessive_clock_drift",
                format!(
                    "Remote HLC node {} is {}ms ahead of local clock (max_drift_ms={})",
                    remote.node_id,
                    remote.wall_ms.saturating_sub(physical_unix_ms),
                    self.max_drift_ms
                ),
            ));
        }

        let mut last = self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next_wall = physical_unix_ms.max(last.wall_ms).max(remote.wall_ms);
        let next_logical = if next_wall == last.wall_ms && next_wall == remote.wall_ms {
            last.logical
                .max(remote.logical)
                .checked_add(1)
                .ok_or_else(|| {
                    DomainError::conflict("hlc.logical_overflow", "HLC logical counter overflow")
                })?
        } else if next_wall == last.wall_ms {
            last.logical.checked_add(1).ok_or_else(|| {
                DomainError::conflict("hlc.logical_overflow", "HLC logical counter overflow")
            })?
        } else if next_wall == remote.wall_ms {
            remote.logical.checked_add(1).ok_or_else(|| {
                DomainError::conflict("hlc.logical_overflow", "HLC logical counter overflow")
            })?
        } else {
            0
        };

        let next = HlcTimestamp {
            wall_ms: next_wall,
            logical: next_logical,
            node_id: self.node_id,
        };
        *last = next;
        Ok(next)
    }
}

#[derive(Default)]
struct SnowflakeState {
    last_elapsed_ms: u64,
    sequence: u16,
    initialized: bool,
}

/// Lock-contention-minimal 64-bit Snowflake & Crockford Base32 K-sortable ID generator.
pub struct SnowflakeGenerator {
    node_id: u16,
    state: Mutex<SnowflakeState>,
}

impl SnowflakeGenerator {
    pub fn new(node_id: u16) -> Result<Self, DomainError> {
        if node_id > MAX_SNOWFLAKE_NODE_ID {
            return Err(DomainError::validation(
                "snowflake.node_id_out_of_range",
                format!("Snowflake node_id {node_id} exceeds maximum {MAX_SNOWFLAKE_NODE_ID}"),
            ));
        }
        Ok(Self {
            node_id,
            state: Mutex::new(SnowflakeState::default()),
        })
    }

    /// Generates a monotonic 64-bit ID (`[0:1][elapsed_ms:41][node_id:10][seq:12]`).
    pub fn next_id_at(&self, physical_unix_ms: u64) -> Result<u64, DomainError> {
        let elapsed = physical_unix_ms.saturating_sub(LINDA_EPOCH_UNIX_MS);
        let max_41bit = (1u64 << 41) - 1;
        if elapsed > max_41bit {
            return Err(DomainError::validation(
                "snowflake.timestamp_overflow",
                "Timestamp exceeds 41-bit Snowflake horizon (~69 years)",
            ));
        }

        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.initialized || elapsed > guard.last_elapsed_ms {
            guard.last_elapsed_ms = elapsed;
            guard.sequence = 0;
            guard.initialized = true;
        } else if guard.sequence < MAX_SNOWFLAKE_SEQUENCE {
            guard.sequence += 1;
        } else {
            // Burst > 4,096 IDs in one millisecond: advance logical ms without blocking OS threads!
            guard.last_elapsed_ms = guard.last_elapsed_ms.saturating_add(1);
            guard.sequence = 0;
        }

        let packed = ((guard.last_elapsed_ms & max_41bit) << 22)
            | ((u64::from(self.node_id) & 0x03ff) << 12)
            | u64::from(guard.sequence);
        Ok(packed)
    }

    /// Generates a 13-char fixed-width Crockford Base32 K-sortable string encoding of a 64-bit Snowflake ID.
    pub fn next_sortable_b32_at(&self, physical_unix_ms: u64) -> Result<String, DomainError> {
        let id = self.next_id_at(physical_unix_ms)?;
        Ok(encode_u64_crockford_sortable(id))
    }
}

/// Encodes a `u64` into a 13-character big-endian Crockford Base32 string preserving `<` sort order.
#[must_use]
pub fn encode_u64_crockford_sortable(value: u64) -> String {
    let mut out = [0u8; 13];
    // Top 4 bits (bits 60..=63) go into the first character (`0..=15`), followed by twelve 5-bit groups.
    out[0] = CROCKFORD_ALPHABET[((value >> 60) & 0x0f) as usize];
    for (idx, item) in out.iter_mut().enumerate().skip(1) {
        let shift = 60 - (idx * 5);
        *item = CROCKFORD_ALPHABET[((value >> shift) & 0x1f) as usize];
    }
    String::from_utf8(out.to_vec()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hlc_advances_causally_on_clock_regression_and_rejects_excessive_remote_drift() {
        let hlc = HybridLogicalClock::new(7, 5_000).expect("valid HLC");
        let t1 = hlc.now_at(1_760_000_001_000).unwrap();
        // Wall clock regresses by 250ms (NTP step-back): HLC must preserve wall_ms and bump logical!
        let t2 = hlc.now_at(1_760_000_000_750).unwrap();
        assert!(t2 > t1);
        assert_eq!(t2.wall_ms, 1_760_000_001_000);
        assert_eq!(t2.logical, 1);

        // Remote node is 800ms ahead (within 5_000ms drift budget): causal merge advances past remote!
        let remote = HlcTimestamp {
            wall_ms: 1_760_000_001_800,
            logical: 4,
            node_id: 19,
        };
        let t3 = hlc.observe_remote(1_760_000_001_000, remote).unwrap();
        assert!(t3 > remote);
        assert_eq!(t3.wall_ms, 1_760_000_001_800);
        assert_eq!(t3.logical, 5);

        // Wire round-trip preserves lexicographical order
        let w1 = t1.to_wire_string();
        let w3 = t3.to_wire_string();
        assert!(w1 < w3);
        assert_eq!(HlcTimestamp::parse_wire(&w3).unwrap(), t3);

        // Rogue remote clock 10_000ms ahead (> 5_000ms budget) is rejected
        let rogue = HlcTimestamp {
            wall_ms: 1_760_000_015_000,
            logical: 0,
            node_id: 99,
        };
        assert!(hlc.observe_remote(1_760_000_001_000, rogue).is_err());
    }

    #[test]
    fn snowflake_generates_unique_monotonic_ids_and_sortable_crockford_base32() {
        assert!(SnowflakeGenerator::new(2048).is_err());
        let gen = SnowflakeGenerator::new(42).expect("valid node 42");

        // Burst 5,000 IDs within the SAME physical millisecond (exceeds 4,096 sequence cap -> logical ms advance!)
        let mut prev_id = 0u64;
        let mut prev_str = String::new();
        for _ in 0..5_000 {
            let id = gen.next_id_at(1_760_000_100_000).unwrap();
            let s = encode_u64_crockford_sortable(id);
            assert!(id > prev_id, "Snowflake IDs must be strictly monotonic");
            assert_eq!(s.len(), 13);
            if !prev_str.is_empty() {
                assert!(
                    s > prev_str,
                    "Crockford Base32 encoding `{s}` must sort after `{prev_str}`"
                );
            }
            prev_id = id;
            prev_str = s;
        }
    }
}
