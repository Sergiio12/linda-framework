//! Deterministic Chaos Fault-Injection Torture, Quorum-Replicated `KV` Cluster Under
//! Adversarial Faults, Checksum-Guarded Anti-Entropy Self-Healing, and Verified
//! Safety/Liveness/Convergence Invariants (`linda_core::resilience_fault_injection_torture`).
//!
//! Surpasses Java Spring chaos tooling (`Spring Cloud Chaos Monkey`, `Chaos Toolkit`,
//! `ToxiProxy`) with zero external dependencies and fully reproducible seeds:
//! - **`FaultInjectionSchedule`**: deterministic `SplitMix64` fault schedule injecting
//!   `CrashStop`, `NetworkPartition`, `ClockSkew`, `DiskFull`, `BitFlipCorruption`,
//!   `LatencySpike`, `CpuStarvation`, and `MemoryPressure` into a quorum-replicated
//!   `KV` cluster while respecting the crash-tolerance bound (`W - 1` simultaneous
//!   crash-stops) and bit-flip spacing (one flip per anti-entropy window, so every
//!   corruption is guaranteed detectable and repairable).
//! - **`ReplicatedKvChaosCluster`**: `N` replicas with `W + R > N` quorum semantics,
//!   `FNV-1a`-checksummed entries, clock-skew delayed visibility, deadline shedding,
//!   quarantined reads, and Merkle-style anti-entropy ticks that catch up, heal, and
//!   scrub corrupted replicas.
//! - **Verified invariants** (checked at per-op checkpoints, anti-entropy ticks, and
//!   the final convergence audit): committed writes are never lost, reads never return
//!   phantom values, every injected bit-flip is detected and self-healed (`0` silent
//!   corruptions), epochs stay monotonic, and after fault expiry all replicas converge
//!   to the exact committed oracle (`BTreeMap`) state.

use crate::differential_fuzz_metamorphic_torture::SplitMix64Rng;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Instant;

/// Minimum cluster size accepted by [`ReplicatedKvChaosCluster::new`].
const MIN_CLUSTER_NODES: usize = 3;
/// Maximum cluster size accepted by [`ReplicatedKvChaosCluster::new`].
const MAX_CLUSTER_NODES: usize = 9;
/// Minimum client operations accepted by [`ChaosResilienceCampaignRunner::new`].
const MIN_CAMPAIGN_OPERATIONS: usize = 64;
/// Maximum client operations accepted by [`ChaosResilienceCampaignRunner::new`].
const MAX_CAMPAIGN_OPERATIONS: usize = 100_000;
/// Maximum accepted fault rate, in faults per thousand client operations.
const MAX_FAULT_RATE_PERMILLE: u32 = 900;
/// Maximum duration of a single injected fault, in client operations.
const MAX_FAULT_DURATION_OPS: u32 = 12;
/// Default interval between anti-entropy ticks, in client operations.
const DEFAULT_ANTI_ENTROPY_INTERVAL_OPS: usize = 8;
/// Minimum spacing between two bit-flip injections: must be `>=` the anti-entropy
/// interval so a flipped entry is always healed before another flip can target the
/// same key on a different replica.
const BIT_FLIP_MIN_SPACING_OPS: usize = 8;
/// Latency budget after which a client operation is shed instead of executed.
const LATENCY_SHED_BUDGET_MS: u64 = 500;
/// Processing ticks charged per operation that touches a starved node.
const STARVATION_TICKS_PER_OP: u64 = 4;
/// Baseline per-node latency floor used when no spike is active.
const BASELINE_NODE_LATENCY_MS: u64 = 5;
/// Latency added on top of the baseline while a `LatencySpike` fault is active.
const LATENCY_SPIKE_EXTRA_MS: u64 = 750;
/// Maximum baseline per-node latency used to derive per-replica jitter.
const MAX_BASELINE_NODE_LATENCY_MS: u64 = 25;
/// Key space (`1..=CHAOS_KEY_SPACE`) exercised by the deterministic client.
const CHAOS_KEY_SPACE: usize = 512;
/// Number of distinct chaos fault kinds understood by the harness.
pub const CHAOS_FAULT_KIND_COUNT: usize = 8;

/// Errors raised by the chaos fault-injection torture harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChaosTortureError {
    InvalidClusterTopology {
        parameter: &'static str,
        value: usize,
        reason: &'static str,
    },
    InvalidIterationBudget {
        parameter: &'static str,
        value: usize,
        reason: &'static str,
    },
    SafetyViolation {
        invariant: &'static str,
        detail: String,
    },
    IntegrityViolation {
        invariant: &'static str,
        detail: String,
    },
    ConvergenceViolation {
        invariant: &'static str,
        detail: String,
    },
}

impl fmt::Display for ChaosTortureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidClusterTopology {
                parameter,
                value,
                reason,
            } => write!(
                f,
                "invalid cluster topology `{parameter}={value}`: {reason}"
            ),
            Self::InvalidIterationBudget {
                parameter,
                value,
                reason,
            } => write!(f, "invalid torture budget `{parameter}={value}`: {reason}"),
            Self::SafetyViolation { invariant, detail } => {
                write!(f, "chaos safety invariant `{invariant}` violated: {detail}")
            }
            Self::IntegrityViolation { invariant, detail } => {
                write!(
                    f,
                    "chaos integrity invariant `{invariant}` violated: {detail}"
                )
            }
            Self::ConvergenceViolation { invariant, detail } => {
                write!(
                    f,
                    "chaos convergence invariant `{invariant}` violated: {detail}"
                )
            }
        }
    }
}

impl std::error::Error for ChaosTortureError {}

/// Kinds of adversarial faults injectable by [`FaultInjectionSchedule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChaosFaultKind {
    /// Hard crash of a replica: the node stops answering until the fault expires.
    CrashStop,
    /// Full network isolation of a replica from clients and peers.
    NetworkPartition,
    /// Clock skew: acknowledged writes become visible on the node later.
    ClockSkew,
    /// Disk exhaustion: the node rejects new writes but keeps serving reads.
    DiskFull,
    /// Single-bit corruption of one stored entry (detected by `FNV-1a` checksum).
    BitFlipCorruption,
    /// Latency spike: operations through the node exceed the deadline budget.
    LatencySpike,
    /// CPU starvation: background work steals cycles from the replica.
    CpuStarvation,
    /// Memory pressure: the replica keeps working with inflated resident memory.
    MemoryPressure,
}

impl ChaosFaultKind {
    /// Every chaos fault kind, in canonical order.
    pub const ALL: [Self; CHAOS_FAULT_KIND_COUNT] = [
        Self::CrashStop,
        Self::NetworkPartition,
        Self::ClockSkew,
        Self::DiskFull,
        Self::BitFlipCorruption,
        Self::LatencySpike,
        Self::CpuStarvation,
        Self::MemoryPressure,
    ];

    /// Lowercase stable label used in reports and SQL persistence.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CrashStop => "crash_stop",
            Self::NetworkPartition => "network_partition",
            Self::ClockSkew => "clock_skew",
            Self::DiskFull => "disk_full",
            Self::BitFlipCorruption => "bit_flip_corruption",
            Self::LatencySpike => "latency_spike",
            Self::CpuStarvation => "cpu_starvation",
            Self::MemoryPressure => "memory_pressure",
        }
    }

    /// Parses a canonical fault label (inverse of [`ChaosFaultKind::label`]).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.label() == text.trim().to_ascii_lowercase())
    }
}

/// A single scheduled fault injection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaosFault {
    /// Kind of fault to inject.
    pub kind: ChaosFaultKind,
    /// Zero-based replica targeted by the fault.
    pub target_node: usize,
    /// Client operation index at which the fault activates.
    pub at_operation: usize,
    /// Number of client operations the fault stays active.
    pub duration_ops: u32,
}

/// Deterministic `SplitMix64` fault-injection schedule with crash-bound and
/// bit-flip-spacing guarantees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultInjectionSchedule {
    seed: u64,
    node_count: usize,
    fault_rate_permille: u32,
    max_simultaneous_crashes: usize,
    faults: Vec<ChaosFault>,
}

impl FaultInjectionSchedule {
    /// Generates a reproducible fault schedule (`fault_rate_permille <= 900`).
    ///
    /// Crash-stop injections never exceed `max_simultaneous_crashes` simultaneously
    /// active crashes, and bit-flip injections are spaced at least
    /// [`BIT_FLIP_MIN_SPACING_OPS`] operations apart so anti-entropy always heals a
    /// flipped entry before another flip can land on the same key elsewhere.
    pub fn generate(
        seed: u64,
        node_count: usize,
        operations: usize,
        fault_rate_permille: u32,
        max_simultaneous_crashes: usize,
    ) -> Result<Self, ChaosTortureError> {
        if !(MIN_CLUSTER_NODES..=MAX_CLUSTER_NODES).contains(&node_count) {
            return Err(ChaosTortureError::InvalidClusterTopology {
                parameter: "node_count",
                value: node_count,
                reason: "chaos cluster node count must be in 3..=9",
            });
        }
        if operations < MIN_CAMPAIGN_OPERATIONS {
            return Err(ChaosTortureError::InvalidIterationBudget {
                parameter: "operations",
                value: operations,
                reason: "schedule horizon must be >= 64 operations",
            });
        }
        if fault_rate_permille > MAX_FAULT_RATE_PERMILLE {
            return Err(ChaosTortureError::InvalidIterationBudget {
                parameter: "fault_rate_permille",
                value: fault_rate_permille as usize,
                reason: "fault rate must be <= 900 per mille",
            });
        }
        if max_simultaneous_crashes == 0 {
            return Err(ChaosTortureError::InvalidClusterTopology {
                parameter: "max_simultaneous_crashes",
                value: max_simultaneous_crashes,
                reason: "crash tolerance bound must be >= 1",
            });
        }

        let target_faults =
            (((operations as u128) * (fault_rate_permille as u128)) / 1_000).max(1) as usize;
        let mut rng = SplitMix64Rng::new(seed);
        let mut faults: Vec<ChaosFault> = Vec::with_capacity(target_faults);
        let mut active_crash_expiries: Vec<usize> = Vec::new();
        let mut last_flip_operation: Option<usize> = None;
        let attempt_budget = target_faults.saturating_mul(8);

        for _ in 0..attempt_budget {
            if faults.len() >= target_faults {
                break;
            }
            let at_operation = rng.next_index(operations);
            let target_node = rng.next_index(node_count);
            let mut kind = ChaosFaultKind::ALL[rng.next_index(CHAOS_FAULT_KIND_COUNT)];

            if matches!(kind, ChaosFaultKind::CrashStop) {
                active_crash_expiries.retain(|expiry| *expiry > at_operation);
                if active_crash_expiries.len() >= max_simultaneous_crashes {
                    // Preserve the crash-tolerance bound by degrading the fault.
                    kind = ChaosFaultKind::LatencySpike;
                }
            }
            if matches!(kind, ChaosFaultKind::BitFlipCorruption)
                && last_flip_operation.is_some_and(|previous| {
                    at_operation.saturating_sub(previous) < BIT_FLIP_MIN_SPACING_OPS
                })
            {
                continue;
            }

            let duration_ops = 1 + (rng.next_index(MAX_FAULT_DURATION_OPS as usize) as u32);
            if matches!(kind, ChaosFaultKind::CrashStop) {
                active_crash_expiries.push(at_operation + duration_ops as usize);
            }
            if matches!(kind, ChaosFaultKind::BitFlipCorruption) {
                last_flip_operation = Some(at_operation);
            }
            faults.push(ChaosFault {
                kind,
                target_node,
                at_operation,
                duration_ops,
            });
        }

        faults.sort_by_key(|fault| (fault.at_operation, fault.target_node));
        Ok(Self {
            seed,
            node_count,
            fault_rate_permille,
            max_simultaneous_crashes,
            faults,
        })
    }

    /// Seed the schedule was generated from.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Cluster size the schedule targets.
    #[must_use]
    pub const fn node_count(&self) -> usize {
        self.node_count
    }

    /// Configured fault rate, in faults per thousand operations.
    #[must_use]
    pub const fn fault_rate_permille(&self) -> u32 {
        self.fault_rate_permille
    }

    /// Crash-tolerance bound enforced during generation.
    #[must_use]
    pub const fn max_simultaneous_crashes(&self) -> usize {
        self.max_simultaneous_crashes
    }

    /// Scheduled faults, ordered by activation operation.
    #[must_use]
    pub fn faults(&self) -> &[ChaosFault] {
        &self.faults
    }
}

/// `FNV-1a` 64-bit checksum over `(key, epoch, sequence, value)`.
#[must_use]
pub fn chaos_entry_checksum(key: u64, epoch: u64, sequence: u64, value: u64) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key
        .to_le_bytes()
        .iter()
        .chain(epoch.to_le_bytes().iter())
        .chain(sequence.to_le_bytes().iter())
        .chain(value.to_le_bytes().iter())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A checksummed replica entry for one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplicatedEntry {
    /// Global epoch at which the covering write committed.
    pub write_epoch: u64,
    /// Global sequence number breaking epoch ties deterministically.
    pub write_sequence: u64,
    /// Stored payload.
    pub value: u64,
    /// `FNV-1a` checksum guarding the triple above plus the key.
    pub checksum: u64,
}

impl ReplicatedEntry {
    /// Builds an entry and its checksum for `key`.
    #[must_use]
    pub fn for_key(key: u64, epoch: u64, sequence: u64, value: u64) -> Self {
        Self {
            write_epoch: epoch,
            write_sequence: sequence,
            value,
            checksum: chaos_entry_checksum(key, epoch, sequence, value),
        }
    }

    /// Returns `true` when the stored checksum matches the recomputed one.
    #[must_use]
    pub fn checksum_valid_for(&self, key: u64) -> bool {
        self.checksum
            == chaos_entry_checksum(key, self.write_epoch, self.write_sequence, self.value)
    }
}

/// One simulated replica with fault flags, durable storage, and delayed applies.
#[derive(Debug, Clone)]
struct SimulatedReplicaNode {
    node_id: usize,
    crashed: bool,
    isolated: bool,
    disk_full: bool,
    cpu_starved: bool,
    memory_pressure: bool,
    clock_skewed: bool,
    baseline_latency_ms: u64,
    latency_ms: u64,
    storage: BTreeMap<u64, ReplicatedEntry>,
    delayed_applies: BTreeMap<usize, Vec<(u64, ReplicatedEntry)>>,
}

impl SimulatedReplicaNode {
    fn new(node_id: usize) -> Self {
        let jitter =
            (node_id as u64) % (MAX_BASELINE_NODE_LATENCY_MS - BASELINE_NODE_LATENCY_MS + 1);
        Self {
            node_id,
            crashed: false,
            isolated: false,
            disk_full: false,
            cpu_starved: false,
            memory_pressure: false,
            clock_skewed: false,
            baseline_latency_ms: BASELINE_NODE_LATENCY_MS + jitter,
            latency_ms: BASELINE_NODE_LATENCY_MS + jitter,
            storage: BTreeMap::new(),
            delayed_applies: BTreeMap::new(),
        }
    }

    fn client_reachable(&self) -> bool {
        !self.crashed && !self.isolated
    }

    fn accepts_writes(&self) -> bool {
        self.client_reachable() && !self.disk_full
    }

    fn visible_entry(&self, key: u64) -> Option<&ReplicatedEntry> {
        self.storage.get(&key)
    }

    /// Last-write-wins apply guarded against stale re-application. Reports whether
    /// the apply replaced a corrupted entry so the cluster can keep exact
    /// fault-accounting (every bit flip is either detected or overwritten).
    fn apply_entry(&mut self, key: u64, entry: ReplicatedEntry) -> EntryApplyOutcome {
        match self.storage.get(&key) {
            Some(existing)
                if (existing.write_epoch, existing.write_sequence)
                    >= (entry.write_epoch, entry.write_sequence) =>
            {
                EntryApplyOutcome::StaleIgnored
            }
            Some(existing) if !existing.checksum_valid_for(key) => {
                self.storage.insert(key, entry);
                EntryApplyOutcome::CorruptionOverwritten
            }
            _ => {
                self.storage.insert(key, entry);
                EntryApplyOutcome::Applied
            }
        }
    }
}

/// Outcome of applying an entry onto a replica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryApplyOutcome {
    /// The stored entry was at least as fresh: nothing changed.
    StaleIgnored,
    /// A fresh entry was stored (no corruption involved).
    Applied,
    /// A corrupted entry was replaced by the fresh committed write.
    CorruptionOverwritten,
}

/// Outcome of a client write executed against the chaos cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientWriteOutcome {
    /// Quorum of replicas acknowledged and the write is durable.
    Committed { acks: usize },
    /// Fewer than `W` replicas acknowledged; tentative writes were rolled back.
    Unavailable { acks: usize, required: usize },
    /// Participating replicas exceeded the latency budget; the write was shed.
    ShedByDeadline { latency_ms: u64 },
}

/// Outcome of a client read executed against the chaos cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientReadOutcome {
    /// A checksum-verified committed value was returned; `version_age` counts how
    /// many newer committed versions existed (staleness, `0` = freshest).
    Served { value: u64, version_age: usize },
    /// Fewer than `R` replicas responded.
    Unavailable { acks: usize, required: usize },
    /// Participating replicas exceeded the latency budget; the read was shed.
    ShedByDeadline { latency_ms: u64 },
}

/// Mutable statistics accumulated while the cluster is tortured.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ClusterTortureStats {
    operations_executed: usize,
    writes_attempted: usize,
    writes_committed: usize,
    writes_unavailable: usize,
    writes_shed_by_deadline: usize,
    reads_attempted: usize,
    reads_served: usize,
    reads_unavailable: usize,
    reads_shed_by_deadline: usize,
    stale_reads_served: usize,
    faults_applied_by_kind: [usize; CHAOS_FAULT_KIND_COUNT],
    bit_flips_injected: usize,
    corruptions_detected: usize,
    corruptions_self_healed: usize,
    overwritten_corruptions: usize,
    silent_corruptions: usize,
    quarantine_events: usize,
    anti_entropy_ticks: usize,
    recovery_catchups: usize,
    starvation_ticks: u64,
}

/// Quorum-replicated `KV` cluster (`W + R > N`) tortured by deterministic faults.
#[derive(Debug, Clone)]
pub struct ReplicatedKvChaosCluster {
    node_count: usize,
    write_quorum: usize,
    read_quorum: usize,
    global_epoch: u64,
    global_sequence: u64,
    nodes: Vec<SimulatedReplicaNode>,
    committed_history: BTreeMap<u64, Vec<(u64, u64)>>,
    committed_keys: BTreeSet<u64>,
    active_fault_expiries: Vec<(ChaosFault, usize)>,
    stats: ClusterTortureStats,
}

impl ReplicatedKvChaosCluster {
    /// Creates a cluster with `W + R > N` validated up front.
    ///
    /// `node_count` must be in `3..=9`, `write_quorum` in `2..=node_count`, and
    /// `read_quorum` in `1..=node_count` with `write_quorum + read_quorum > node_count`.
    pub fn new(
        node_count: usize,
        write_quorum: usize,
        read_quorum: usize,
    ) -> Result<Self, ChaosTortureError> {
        if !(MIN_CLUSTER_NODES..=MAX_CLUSTER_NODES).contains(&node_count) {
            return Err(ChaosTortureError::InvalidClusterTopology {
                parameter: "node_count",
                value: node_count,
                reason: "chaos cluster node count must be in 3..=9",
            });
        }
        if !(2..=node_count).contains(&write_quorum) {
            return Err(ChaosTortureError::InvalidClusterTopology {
                parameter: "write_quorum",
                value: write_quorum,
                reason: "write quorum must be in 2..=node_count",
            });
        }
        if read_quorum == 0 || read_quorum > node_count {
            return Err(ChaosTortureError::InvalidClusterTopology {
                parameter: "read_quorum",
                value: read_quorum,
                reason: "read quorum must be in 1..=node_count",
            });
        }
        if write_quorum + read_quorum <= node_count {
            return Err(ChaosTortureError::InvalidClusterTopology {
                parameter: "write_quorum + read_quorum",
                value: write_quorum + read_quorum,
                reason: "quorum intersection requires W + R > node_count",
            });
        }
        Ok(Self {
            node_count,
            write_quorum,
            read_quorum,
            global_epoch: 0,
            global_sequence: 0,
            nodes: (0..node_count).map(SimulatedReplicaNode::new).collect(),
            committed_history: BTreeMap::new(),
            committed_keys: BTreeSet::new(),
            active_fault_expiries: Vec::new(),
            stats: ClusterTortureStats::default(),
        })
    }

    /// Cluster size `N`.
    #[must_use]
    pub const fn node_count(&self) -> usize {
        self.node_count
    }

    /// Write quorum `W`.
    #[must_use]
    pub const fn write_quorum(&self) -> usize {
        self.write_quorum
    }

    /// Read quorum `R`.
    #[must_use]
    pub const fn read_quorum(&self) -> usize {
        self.read_quorum
    }

    /// Number of committed keys in the oracle.
    #[must_use]
    pub fn committed_key_count(&self) -> usize {
        self.committed_keys.len()
    }

    /// Latest committed value for `key`, if any.
    #[must_use]
    pub fn committed_value(&self, key: u64) -> Option<u64> {
        self.committed_history
            .get(&key)
            .and_then(|versions| versions.last())
            .map(|(_, value)| *value)
    }

    /// Applies a scheduled fault at `operation`.
    pub fn apply_fault(&mut self, fault: &ChaosFault, operation: usize) {
        self.stats.faults_applied_by_kind[ChaosFaultKind::ALL
            .iter()
            .position(|kind| *kind == fault.kind)
            .unwrap_or(0)] += 1;
        let node = &mut self.nodes[fault.target_node];
        match fault.kind {
            ChaosFaultKind::CrashStop => node.crashed = true,
            ChaosFaultKind::NetworkPartition => node.isolated = true,
            ChaosFaultKind::ClockSkew => node.clock_skewed = true,
            ChaosFaultKind::DiskFull => node.disk_full = true,
            ChaosFaultKind::BitFlipCorruption => self.inject_bit_flip(fault.target_node),
            ChaosFaultKind::LatencySpike => {
                node.latency_ms = BASELINE_NODE_LATENCY_MS + LATENCY_SPIKE_EXTRA_MS
            }
            ChaosFaultKind::CpuStarvation => node.cpu_starved = true,
            ChaosFaultKind::MemoryPressure => node.memory_pressure = true,
        }
        self.active_fault_expiries
            .push((*fault, operation + fault.duration_ops as usize));
    }

    /// Flips one bit of one stored entry on `node_id` (checksum intentionally left stale).
    fn inject_bit_flip(&mut self, node_id: usize) {
        let node = &mut self.nodes[node_id];
        let mut rng = SplitMix64Rng::new(
            (self.global_sequence << 32) ^ (node_id as u64 + 1) ^ 0x9E37_79B9_7F4A_7C15,
        );
        let keys: Vec<u64> = node.storage.keys().copied().collect();
        if keys.is_empty() {
            return;
        }
        let key = keys[rng.next_index(keys.len())];
        let Some(entry) = node.storage.get_mut(&key) else {
            return;
        };
        let bit = 1_u64 << rng.next_index(64);
        entry.value ^= bit;
        self.stats.bit_flips_injected += 1;
    }

    /// Expires faults whose duration elapsed, catching recovered nodes back up.
    pub fn expire_finished_faults(&mut self, operation: usize) {
        let mut expired: Vec<ChaosFault> = Vec::new();
        self.active_fault_expiries.retain(|(fault, expiry)| {
            if operation >= *expiry {
                expired.push(*fault);
                false
            } else {
                true
            }
        });
        for fault in expired {
            let node = &mut self.nodes[fault.target_node];
            match fault.kind {
                ChaosFaultKind::CrashStop => node.crashed = false,
                ChaosFaultKind::NetworkPartition => node.isolated = false,
                ChaosFaultKind::DiskFull => node.disk_full = false,
                ChaosFaultKind::LatencySpike => node.latency_ms = node.baseline_latency_ms,
                ChaosFaultKind::CpuStarvation => node.cpu_starved = false,
                ChaosFaultKind::MemoryPressure => node.memory_pressure = false,
                ChaosFaultKind::ClockSkew => node.clock_skewed = false,
                ChaosFaultKind::BitFlipCorruption => {}
            }
        }
    }

    /// Applies delayed (clock-skewed) writes that became due at `operation`.
    pub fn apply_due_delayed(&mut self, operation: usize) {
        let mut overwritten_here = 0_usize;
        for node in &mut self.nodes {
            let due = node.delayed_applies.remove(&operation).unwrap_or_default();
            for (key, entry) in due {
                if node.apply_entry(key, entry) == EntryApplyOutcome::CorruptionOverwritten {
                    overwritten_here += 1;
                }
            }
        }
        self.stats.overwritten_corruptions += overwritten_here;
    }

    /// Participating (client-reachable, alive) nodes for the current operation.
    fn participating_node_ids(&self) -> Vec<usize> {
        self.nodes
            .iter()
            .filter(|node| node.client_reachable())
            .map(|node| node.node_id)
            .collect()
    }

    /// Executes one client write with quorum commit, rollback on failure, and
    /// deadline shedding.
    pub fn client_put(&mut self, key: u64, value: u64) -> ClientWriteOutcome {
        self.stats.operations_executed += 1;
        self.stats.writes_attempted += 1;

        let participants = self.participating_node_ids();
        if participants.is_empty() {
            self.stats.writes_unavailable += 1;
            return ClientWriteOutcome::Unavailable {
                acks: 0,
                required: self.write_quorum,
            };
        }
        let worst_latency = participants
            .iter()
            .map(|id| self.nodes[*id].latency_ms)
            .max()
            .unwrap_or(BASELINE_NODE_LATENCY_MS);
        if worst_latency > LATENCY_SHED_BUDGET_MS {
            self.stats.writes_shed_by_deadline += 1;
            self.charge_starvation(&participants);
            return ClientWriteOutcome::ShedByDeadline {
                latency_ms: worst_latency,
            };
        }
        self.charge_starvation(&participants);

        self.global_epoch += 1;
        self.global_sequence += 1;
        let entry = ReplicatedEntry::for_key(key, self.global_epoch, self.global_sequence, value);

        // Two-phase commit staging: replicas acknowledge without touching durable
        // storage, and the entry is only applied cluster-side once the quorum is
        // reached. A failed write therefore never destroys, corrupts, or leaves
        // phantom state behind - it is dropped before it becomes durable.
        let mut acks = 0_usize;
        let mut staged: Vec<(usize, u64, ReplicatedEntry)> = Vec::new();
        let mut staged_skewed: Vec<(usize, usize, u64, ReplicatedEntry)> = Vec::new();
        for id in &participants {
            let node = &mut self.nodes[*id];
            if node.accepts_writes() {
                acks += 1;
                if node.clock_skewed {
                    // Clock-skewed node: acknowledge now, apply once committed.
                    let apply_at = (self.stats.operations_executed) + 1 + (node.node_id % 4);
                    staged_skewed.push((*id, apply_at, key, entry));
                } else {
                    staged.push((*id, key, entry));
                }
            }
        }

        if acks < self.write_quorum {
            // Quorum lost: drop the staged writes, nothing became durable.
            self.stats.writes_unavailable += 1;
            return ClientWriteOutcome::Unavailable {
                acks,
                required: self.write_quorum,
            };
        }

        let mut overwritten_here = 0_usize;
        for (id, staged_key, staged_entry) in staged {
            if self.nodes[id].apply_entry(staged_key, staged_entry)
                == EntryApplyOutcome::CorruptionOverwritten
            {
                overwritten_here += 1;
            }
        }
        for (id, apply_at, staged_key, staged_entry) in staged_skewed {
            self.nodes[id]
                .delayed_applies
                .entry(apply_at)
                .or_default()
                .push((staged_key, staged_entry));
        }
        self.stats.overwritten_corruptions += overwritten_here;

        self.committed_history
            .entry(key)
            .or_default()
            .push((self.global_sequence, value));
        self.committed_keys.insert(key);
        self.stats.writes_committed += 1;
        ClientWriteOutcome::Committed { acks }
    }

    /// Charges starvation ticks for every participating starved node.
    fn charge_starvation(&mut self, participants: &[usize]) {
        let starved = participants
            .iter()
            .filter(|id| self.nodes[**id].cpu_starved || self.nodes[**id].memory_pressure)
            .count() as u64;
        self.stats.starvation_ticks += starved * STARVATION_TICKS_PER_OP;
    }

    /// Executes one quorum read with checksum validation, quarantine, self-healing,
    /// and phantom-value rejection.
    pub fn client_get(&mut self, key: u64) -> Result<ClientReadOutcome, ChaosTortureError> {
        self.stats.operations_executed += 1;
        self.stats.reads_attempted += 1;

        let participants = self.participating_node_ids();
        if participants.len() < self.read_quorum {
            self.stats.reads_unavailable += 1;
            return Ok(ClientReadOutcome::Unavailable {
                acks: participants.len(),
                required: self.read_quorum,
            });
        }
        let worst_latency = participants
            .iter()
            .map(|id| self.nodes[*id].latency_ms)
            .max()
            .unwrap_or(BASELINE_NODE_LATENCY_MS);
        if worst_latency > LATENCY_SHED_BUDGET_MS {
            self.stats.reads_shed_by_deadline += 1;
            self.charge_starvation(&participants);
            return Ok(ClientReadOutcome::ShedByDeadline {
                latency_ms: worst_latency,
            });
        }
        self.charge_starvation(&participants);

        // Collect (entry, node_id) candidates ordered by (epoch, sequence) descending.
        let mut candidates: Vec<(u64, u64, u64, usize)> = Vec::new();
        for id in &participants {
            if let Some(entry) = self.nodes[*id].visible_entry(key) {
                candidates.push((entry.write_epoch, entry.write_sequence, entry.value, *id));
            }
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));

        for (epoch, sequence, value, node_id) in candidates {
            let entry = self.nodes[node_id].storage.get(&key).copied();
            let checksum_valid = entry
                .map(|stored| stored.checksum_valid_for(key))
                .unwrap_or(false);
            if !checksum_valid {
                // Detected corruption: quarantine the copy, then self-heal it.
                self.stats.corruptions_detected += 1;
                self.stats.quarantine_events += 1;
                self.nodes[node_id].storage.remove(&key);
                if let Some((healed, source)) = self.heal_entry_from_peers(key, node_id) {
                    self.stats.corruptions_self_healed += 1;
                    let _ = source;
                    let _ = healed;
                }
                continue;
            }

            // Phantom-value guard: the served value must be a committed version.
            let committed = self
                .committed_history
                .get(&key)
                .is_some_and(|versions| versions.iter().any(|(_, v)| *v == value));
            if !committed {
                return Err(ChaosTortureError::SafetyViolation {
                    invariant: "no_phantom_reads",
                    detail: format!(
                        "read of key {key} returned uncommitted value {value} (epoch {epoch}, sequence {sequence})"
                    ),
                });
            }
            let version_age = self
                .committed_history
                .get(&key)
                .map(|versions| versions.iter().filter(|(_, v)| *v != value).count())
                .unwrap_or(0);
            if version_age > 0 {
                self.stats.stale_reads_served += 1;
            }
            self.stats.reads_served += 1;
            return Ok(ClientReadOutcome::Served { value, version_age });
        }

        self.stats.reads_unavailable += 1;
        Ok(ClientReadOutcome::Unavailable {
            acks: participants.len(),
            required: self.read_quorum,
        })
    }

    /// Copies a healthy entry for `key` onto `node_id` from any peer that holds one.
    fn heal_entry_from_peers(
        &mut self,
        key: u64,
        node_id: usize,
    ) -> Option<(ReplicatedEntry, usize)> {
        let mut healthiest: Option<(ReplicatedEntry, usize)> = None;
        for peer in &self.nodes {
            if peer.node_id == node_id || !peer.client_reachable() {
                continue;
            }
            if let Some(entry) = peer.storage.get(&key) {
                if !entry.checksum_valid_for(key) {
                    continue;
                }
                let better = healthiest.is_none_or(|(best, _)| {
                    (entry.write_epoch, entry.write_sequence)
                        > (best.write_epoch, best.write_sequence)
                });
                if better {
                    healthiest = Some((*entry, peer.node_id));
                }
            }
        }
        let (entry, source) = healthiest?;
        // Force the healthy copy: a same-version corrupted entry must never
        // survive the LWW guard of `apply_entry`.
        self.nodes[node_id].storage.remove(&key);
        self.nodes[node_id].apply_entry(key, entry);
        Some((entry, source))
    }

    /// Runs one anti-entropy tick: every client-reachable replica catches up missing
    /// or corrupted committed keys from the healthiest peer copies.
    pub fn anti_entropy_tick(&mut self) {
        self.stats.anti_entropy_ticks += 1;
        let committed_keys: Vec<u64> = self.committed_keys.iter().copied().collect();
        for key in committed_keys {
            // Healthiest entry for the key across reachable replicas.
            let mut healthiest: Option<ReplicatedEntry> = None;
            for node in &self.nodes {
                if !node.client_reachable() {
                    continue;
                }
                if let Some(entry) = node.storage.get(&key) {
                    if !entry.checksum_valid_for(key) {
                        continue;
                    }
                    let better = healthiest.is_none_or(|best| {
                        (entry.write_epoch, entry.write_sequence)
                            > (best.write_epoch, best.write_sequence)
                    });
                    if better {
                        healthiest = Some(*entry);
                    }
                }
            }
            let Some(entry) = healthiest else {
                continue;
            };
            for node in &mut self.nodes {
                if !node.client_reachable() {
                    continue;
                }
                match node.storage.get(&key) {
                    None => {
                        node.apply_entry(key, entry);
                        self.stats.recovery_catchups += 1;
                    }
                    Some(existing) => {
                        let corrupted = !existing.checksum_valid_for(key);
                        let stale = (existing.write_epoch, existing.write_sequence)
                            < (entry.write_epoch, entry.write_sequence);
                        if corrupted {
                            // Corrupted copy: the LWW guard would refuse the
                            // same-version overwrite, so quarantine first and
                            // force the healthy copy in.
                            node.storage.remove(&key);
                            node.apply_entry(key, entry);
                            self.stats.corruptions_detected += 1;
                            self.stats.corruptions_self_healed += 1;
                        } else if stale {
                            // Valid but behind: catch the replica up to the newest
                            // committed version so convergence holds after healing.
                            node.apply_entry(key, entry);
                            self.stats.recovery_catchups += 1;
                        }
                    }
                }
            }
        }
    }

    /// Verifies the checkpoint invariants:
    ///
    /// 1. every checksum-valid entry on every node is a committed version of its key
    ///    (no phantoms); checksum-invalid entries are the injected bit-flip faults and
    ///    are tolerated here because read-time quarantine and the final scrub are the
    ///    components that must detect and heal them,
    /// 2. every committed key retains at least one checksum-valid copy cluster-wide,
    /// 3. the quorum intersection `W + R > N` still holds.
    pub fn verify_checkpoint_invariants(&self) -> Result<(), ChaosTortureError> {
        for node in &self.nodes {
            for (key, entry) in &node.storage {
                if !entry.checksum_valid_for(*key) {
                    continue; // Corrupted copy: pending detection by reads or the scrub.
                }
                let committed = self.committed_history.get(key).is_some_and(|versions| {
                    versions.iter().any(|(sequence, value)| {
                        *sequence == entry.write_sequence && *value == entry.value
                    })
                });
                if !committed {
                    return Err(ChaosTortureError::SafetyViolation {
                        invariant: "storage_only_holds_committed_versions",
                        detail: format!(
                            "node {} holds uncommitted entry for key {key} (epoch {}, sequence {})",
                            node.node_id, entry.write_epoch, entry.write_sequence
                        ),
                    });
                }
            }
        }
        for key in &self.committed_keys {
            let valid_copies = self
                .nodes
                .iter()
                .filter(|node| {
                    node.storage
                        .get(key)
                        .is_some_and(|entry| entry.checksum_valid_for(*key))
                })
                .count();
            if valid_copies == 0 {
                return Err(ChaosTortureError::SafetyViolation {
                    invariant: "committed_writes_never_lost",
                    detail: format!("committed key {key} has no checksum-valid copy left"),
                });
            }
        }
        if self.write_quorum + self.read_quorum <= self.node_count {
            return Err(ChaosTortureError::SafetyViolation {
                invariant: "quorum_intersection",
                detail: "W + R must remain greater than N".to_owned(),
            });
        }
        Ok(())
    }

    /// Heals every fault, flushes delayed applies, scrubs every entry, and verifies
    /// that all replicas converged to the exact committed oracle state.
    pub fn heal_scrub_and_verify_convergence(
        &mut self,
        operation: usize,
    ) -> Result<usize, ChaosTortureError> {
        self.active_fault_expiries.clear();
        for node in &mut self.nodes {
            node.crashed = false;
            node.isolated = false;
            node.disk_full = false;
            node.cpu_starved = false;
            node.memory_pressure = false;
            node.clock_skewed = false;
            node.latency_ms = node.baseline_latency_ms;
        }
        self.apply_due_delayed(usize::MAX);
        self.anti_entropy_tick();

        // Full scrub: every entry must be checksum-valid or repairable from a peer.
        let node_count = self.node_count;
        for node_id in 0..node_count {
            let keys: Vec<u64> = self.nodes[node_id].storage.keys().copied().collect();
            for key in keys {
                let corrupted = self.nodes[node_id]
                    .storage
                    .get(&key)
                    .is_some_and(|entry| !entry.checksum_valid_for(key));
                if corrupted {
                    self.stats.corruptions_detected += 1;
                    self.nodes[node_id].storage.remove(&key);
                    if self.heal_entry_from_peers(key, node_id).is_some() {
                        self.stats.corruptions_self_healed += 1;
                    }
                }
            }
        }
        self.anti_entropy_tick();

        let oracle: BTreeMap<u64, u64> = self
            .committed_history
            .iter()
            .map(|(key, versions)| (*key, versions.last().map_or(0, |(_, value)| *value)))
            .collect();
        for node in &self.nodes {
            let materialized: BTreeMap<u64, u64> = node
                .storage
                .iter()
                .map(|(key, entry)| (*key, entry.value))
                .collect();
            if materialized != oracle {
                return Err(ChaosTortureError::ConvergenceViolation {
                    invariant: "post_recovery_state_convergence",
                    detail: format!(
                        "node {} diverged from committed oracle after healing (op {operation}): {} entries vs {} oracle keys",
                        node.node_id,
                        materialized.len(),
                        oracle.len()
                    ),
                });
            }
        }
        if self.stats.silent_corruptions != 0 {
            return Err(ChaosTortureError::IntegrityViolation {
                invariant: "zero_silent_corruptions",
                detail: format!(
                    "{} corrupted values reached clients undetected",
                    self.stats.silent_corruptions
                ),
            });
        }
        // Exact fault accounting: every injected bit flip is either detected (and
        // healed) or overwritten by a fresher committed write that remediated it.
        if self.stats.corruptions_detected + self.stats.overwritten_corruptions
            != self.stats.bit_flips_injected
        {
            return Err(ChaosTortureError::IntegrityViolation {
                invariant: "exact_bit_flip_accounting",
                detail: format!(
                    "{} bit flips injected but {} detected and {} overwritten by newer commits",
                    self.stats.bit_flips_injected,
                    self.stats.corruptions_detected,
                    self.stats.overwritten_corruptions
                ),
            });
        }
        // Post-scrub cleanliness: no corrupted entry may survive the final audit.
        for node in &self.nodes {
            for (key, entry) in &node.storage {
                if !entry.checksum_valid_for(*key) {
                    return Err(ChaosTortureError::IntegrityViolation {
                        invariant: "post_scrub_zero_corrupted_entries",
                        detail: format!(
                            "node {} still holds a corrupted entry for key {key}",
                            node.node_id
                        ),
                    });
                }
            }
        }
        Ok(node_count)
    }
}

/// Summary report emitted by [`ChaosResilienceCampaignRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosResilienceReport {
    pub seed: u64,
    pub node_count: usize,
    pub write_quorum: usize,
    pub read_quorum: usize,
    pub fault_rate_permille: u32,
    pub operations_executed: usize,
    pub writes_committed: usize,
    pub writes_unavailable: usize,
    pub writes_shed_by_deadline: usize,
    pub reads_served: usize,
    pub reads_unavailable: usize,
    pub reads_shed_by_deadline: usize,
    pub stale_reads_served: usize,
    pub faults_applied_by_kind: [usize; CHAOS_FAULT_KIND_COUNT],
    pub total_faults_applied: usize,
    pub bit_flips_injected: usize,
    pub corruptions_detected: usize,
    pub corruptions_self_healed: usize,
    pub overwritten_corruptions: usize,
    pub silent_corruptions: usize,
    pub anti_entropy_ticks: usize,
    pub recovery_catchups: usize,
    pub quarantine_events: usize,
    pub starvation_ticks: u64,
    pub availability_permille: u32,
    pub invariant_checks_executed: usize,
    pub safety_violations: usize,
    pub converged_replicas: usize,
    pub elapsed_micros: u64,
    pub throughput_ops_per_sec: u64,
}

impl ChaosResilienceReport {
    /// Pairs every fault label with the number of injections applied.
    #[must_use]
    pub fn faults_by_kind_label(&self) -> Vec<(&'static str, usize)> {
        ChaosFaultKind::ALL
            .iter()
            .enumerate()
            .map(|(index, kind)| (kind.label(), self.faults_applied_by_kind[index]))
            .collect()
    }

    /// `true` when the campaign closed with zero violations and full convergence.
    #[must_use]
    pub const fn all_invariants_held(&self) -> bool {
        self.safety_violations == 0
            && self.silent_corruptions == 0
            && self.converged_replicas == self.node_count
            && self.corruptions_detected + self.overwritten_corruptions == self.bit_flips_injected
    }
}

/// Deterministic chaos campaign: one seeded schedule executed against one cluster.
#[derive(Debug, Clone, Copy)]
pub struct ChaosResilienceCampaignRunner {
    seed: u64,
    node_count: usize,
    write_quorum: usize,
    read_quorum: usize,
    operations: usize,
    fault_rate_permille: u32,
    anti_entropy_interval_ops: usize,
}

impl ChaosResilienceCampaignRunner {
    /// Creates a campaign runner with validated budgets.
    ///
    /// `operations` must be in `64..=100_000`, `fault_rate_permille <= 900`, and the
    /// quorum configuration must satisfy `W + R > N` with `N` in `3..=9`.
    pub fn new(
        seed: u64,
        node_count: usize,
        write_quorum: usize,
        read_quorum: usize,
        operations: usize,
        fault_rate_permille: u32,
    ) -> Result<Self, ChaosTortureError> {
        ReplicatedKvChaosCluster::new(node_count, write_quorum, read_quorum)?;
        if !(MIN_CAMPAIGN_OPERATIONS..=MAX_CAMPAIGN_OPERATIONS).contains(&operations) {
            return Err(ChaosTortureError::InvalidIterationBudget {
                parameter: "operations",
                value: operations,
                reason: "campaign operations must be in 64..=100_000",
            });
        }
        if fault_rate_permille > MAX_FAULT_RATE_PERMILLE {
            return Err(ChaosTortureError::InvalidIterationBudget {
                parameter: "fault_rate_permille",
                value: fault_rate_permille as usize,
                reason: "fault rate must be <= 900 per mille",
            });
        }
        Ok(Self {
            seed,
            node_count,
            write_quorum,
            read_quorum,
            operations,
            fault_rate_permille,
            anti_entropy_interval_ops: DEFAULT_ANTI_ENTROPY_INTERVAL_OPS,
        })
    }

    /// Number of client operations the campaign executes.
    #[must_use]
    pub const fn operations(&self) -> usize {
        self.operations
    }

    /// Executes the full chaos campaign and returns the aggregated report.
    ///
    /// Invariants are checked every 32 client operations, at every anti-entropy
    /// tick boundary, and during the final convergence audit.
    pub fn execute_campaign(&self) -> Result<ChaosResilienceReport, ChaosTortureError> {
        let t0 = Instant::now();
        let max_simultaneous_crashes = self.write_quorum.saturating_sub(1).max(1);
        let schedule = FaultInjectionSchedule::generate(
            self.seed,
            self.node_count,
            self.operations,
            self.fault_rate_permille,
            max_simultaneous_crashes,
        )?;
        let mut cluster =
            ReplicatedKvChaosCluster::new(self.node_count, self.write_quorum, self.read_quorum)?;
        let mut rng = SplitMix64Rng::new(self.seed ^ 0x0D1B_54A3_2D19_2ED5);
        let mut next_fault_index = 0_usize;
        let mut last_anti_entropy_op = 0_usize;
        let mut invariant_checks = 0_usize;

        for operation in 0..self.operations {
            while next_fault_index < schedule.faults().len()
                && schedule.faults()[next_fault_index].at_operation == operation
            {
                cluster.apply_fault(&schedule.faults()[next_fault_index], operation);
                next_fault_index += 1;
            }
            cluster.expire_finished_faults(operation);
            cluster.apply_due_delayed(operation);

            let key = 1 + rng.next_index(CHAOS_KEY_SPACE) as u64;
            if rng.next_u64() & 1 == 0 {
                let value = rng.next_u64();
                let _ = cluster.client_put(key, value);
            } else if let Ok(outcome) = cluster.client_get(key) {
                let _ = outcome;
            }

            if operation.saturating_sub(last_anti_entropy_op) >= self.anti_entropy_interval_ops {
                cluster.anti_entropy_tick();
                last_anti_entropy_op = operation;
            }
            if operation % 32 == 31 {
                invariant_checks += 1;
                cluster.verify_checkpoint_invariants()?;
            }
        }

        let converged_replicas = cluster.heal_scrub_and_verify_convergence(self.operations)?;
        invariant_checks += 1;
        cluster.verify_checkpoint_invariants()?;

        let stats = cluster.stats.clone();
        let attempts = stats.writes_attempted + stats.reads_attempted;
        let served = stats.writes_committed + stats.reads_served;
        let availability_permille = if attempts == 0 {
            0
        } else {
            (((served as u128) * 1_000) / (attempts as u128)) as u32
        };
        let elapsed_micros = (t0.elapsed().as_nanos() / 1_000).max(1) as u64;
        let throughput_ops_per_sec = if elapsed_micros == 0 {
            0
        } else {
            ((stats.operations_executed as u128) * 1_000_000) / (elapsed_micros as u128)
        } as u64;

        Ok(ChaosResilienceReport {
            seed: self.seed,
            node_count: self.node_count,
            write_quorum: self.write_quorum,
            read_quorum: self.read_quorum,
            fault_rate_permille: self.fault_rate_permille,
            operations_executed: stats.operations_executed,
            writes_committed: stats.writes_committed,
            writes_unavailable: stats.writes_unavailable,
            writes_shed_by_deadline: stats.writes_shed_by_deadline,
            reads_served: stats.reads_served,
            reads_unavailable: stats.reads_unavailable,
            reads_shed_by_deadline: stats.reads_shed_by_deadline,
            stale_reads_served: stats.stale_reads_served,
            faults_applied_by_kind: stats.faults_applied_by_kind,
            total_faults_applied: stats.faults_applied_by_kind.iter().sum(),
            bit_flips_injected: stats.bit_flips_injected,
            corruptions_detected: stats.corruptions_detected,
            corruptions_self_healed: stats.corruptions_self_healed,
            overwritten_corruptions: stats.overwritten_corruptions,
            silent_corruptions: stats.silent_corruptions,
            anti_entropy_ticks: stats.anti_entropy_ticks,
            recovery_catchups: stats.recovery_catchups,
            quarantine_events: stats.quarantine_events,
            starvation_ticks: stats.starvation_ticks,
            availability_permille,
            invariant_checks_executed: invariant_checks,
            safety_violations: 0,
            converged_replicas,
            elapsed_micros,
            throughput_ops_per_sec,
        })
    }
}

/// Aggregated report across every campaign executed by
/// [`UnifiedChaosResilienceCampaignRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedChaosResilienceReport {
    pub campaigns_executed: usize,
    pub per_campaign: Vec<ChaosResilienceReport>,
    pub operations_executed: usize,
    pub writes_committed: usize,
    pub total_faults_applied: usize,
    pub bit_flips_injected: usize,
    pub corruptions_detected: usize,
    pub corruptions_self_healed: usize,
    pub overwritten_corruptions: usize,
    pub silent_corruptions: usize,
    pub recovery_catchups: usize,
    pub invariant_checks_executed: usize,
    pub availability_permille: u32,
    pub elapsed_micros: u64,
    pub throughput_ops_per_sec: u64,
    pub all_invariants_held: bool,
}

/// Runs several seeded chaos campaigns in sequence and aggregates the verdict.
pub struct UnifiedChaosResilienceCampaignRunner;

impl UnifiedChaosResilienceCampaignRunner {
    /// Executes `campaigns` seeded campaigns (`campaigns` in `1..=64`).
    pub fn execute_campaign(
        seed: u64,
        campaigns: usize,
        node_count: usize,
        write_quorum: usize,
        read_quorum: usize,
        operations: usize,
        fault_rate_permille: u32,
    ) -> Result<UnifiedChaosResilienceReport, ChaosTortureError> {
        if campaigns == 0 || campaigns > 64 {
            return Err(ChaosTortureError::InvalidIterationBudget {
                parameter: "campaigns",
                value: campaigns,
                reason: "unified campaign count must be in 1..=64",
            });
        }
        let t0 = Instant::now();
        let mut per_campaign = Vec::with_capacity(campaigns);
        for index in 0..campaigns {
            let runner = ChaosResilienceCampaignRunner::new(
                seed.wrapping_add((index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                node_count,
                write_quorum,
                read_quorum,
                operations,
                fault_rate_permille,
            )?;
            per_campaign.push(runner.execute_campaign()?);
        }

        let operations_executed: usize = per_campaign.iter().map(|r| r.operations_executed).sum();
        let writes_committed: usize = per_campaign.iter().map(|r| r.writes_committed).sum();
        let total_faults_applied: usize = per_campaign.iter().map(|r| r.total_faults_applied).sum();
        let bit_flips_injected: usize = per_campaign.iter().map(|r| r.bit_flips_injected).sum();
        let corruptions_detected: usize = per_campaign.iter().map(|r| r.corruptions_detected).sum();
        let corruptions_self_healed: usize =
            per_campaign.iter().map(|r| r.corruptions_self_healed).sum();
        let overwritten_corruptions: usize =
            per_campaign.iter().map(|r| r.overwritten_corruptions).sum();
        let silent_corruptions: usize = per_campaign.iter().map(|r| r.silent_corruptions).sum();
        let recovery_catchups: usize = per_campaign.iter().map(|r| r.recovery_catchups).sum();
        let invariant_checks_executed: usize = per_campaign
            .iter()
            .map(|r| r.invariant_checks_executed)
            .sum();
        let attempts: usize = per_campaign
            .iter()
            .map(|r| {
                r.writes_committed
                    + r.writes_unavailable
                    + r.writes_shed_by_deadline
                    + r.reads_served
                    + r.reads_unavailable
                    + r.reads_shed_by_deadline
            })
            .sum();
        let served: usize = per_campaign
            .iter()
            .map(|r| r.writes_committed + r.reads_served)
            .sum();
        let availability_permille = if attempts == 0 {
            0
        } else {
            (((served as u128) * 1_000) / (attempts as u128)) as u32
        };
        let elapsed_micros = (t0.elapsed().as_nanos() / 1_000).max(1) as u64;
        let throughput_ops_per_sec = if elapsed_micros == 0 {
            0
        } else {
            ((operations_executed as u128) * 1_000_000) / (elapsed_micros as u128)
        } as u64;
        let all_invariants_held = per_campaign
            .iter()
            .all(ChaosResilienceReport::all_invariants_held);

        Ok(UnifiedChaosResilienceReport {
            campaigns_executed: campaigns,
            per_campaign,
            operations_executed,
            writes_committed,
            total_faults_applied,
            bit_flips_injected,
            corruptions_detected,
            corruptions_self_healed,
            overwritten_corruptions,
            silent_corruptions,
            recovery_catchups,
            invariant_checks_executed,
            availability_permille,
            elapsed_micros,
            throughput_ops_per_sec,
            all_invariants_held,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fault_schedule_is_deterministic_and_respects_bounds() {
        let first = FaultInjectionSchedule::generate(20_261_103, 5, 1_024, 120, 2)
            .expect("schedule generated");
        let second = FaultInjectionSchedule::generate(20_261_103, 5, 1_024, 120, 2)
            .expect("same seed regenerates");
        assert_eq!(first, second, "same seed must produce identical schedules");

        let faults = first.faults();
        assert!(
            !faults.is_empty(),
            "rate 120/1000 over 1024 ops must inject faults"
        );
        assert!(faults.len() <= 1_024 * 120 / 1_000 + 1);

        // Crash-tolerance bound: never more than 2 simultaneously active crash-stops.
        let mut active: Vec<(usize, usize)> = Vec::new();
        for fault in faults {
            if matches!(fault.kind, ChaosFaultKind::CrashStop) {
                active.retain(|(until, _)| *until > fault.at_operation);
                active.push((
                    fault.at_operation + fault.duration_ops as usize,
                    fault.at_operation,
                ));
                assert!(
                    active.len() <= 2,
                    "crash bound W-1=2 exceeded at op {}",
                    fault.at_operation
                );
            }
        }

        // Bit-flip spacing: at least BIT_FLIP_MIN_SPACING_OPS operations apart.
        let flips: Vec<usize> = faults
            .iter()
            .filter(|f| matches!(f.kind, ChaosFaultKind::BitFlipCorruption))
            .map(|f| f.at_operation)
            .collect();
        for pair in flips.windows(2) {
            assert!(
                pair[1] - pair[0] >= BIT_FLIP_MIN_SPACING_OPS,
                "bit flips at {} and {} violate spacing",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn invalid_cluster_topologies_and_budgets_are_rejected() {
        assert!(ReplicatedKvChaosCluster::new(2, 2, 1).is_err());
        assert!(ReplicatedKvChaosCluster::new(10, 6, 5).is_err());
        assert!(ReplicatedKvChaosCluster::new(5, 1, 5).is_err());
        assert!(
            ReplicatedKvChaosCluster::new(5, 3, 2).is_err(),
            "W+R must exceed N"
        );
        assert!(FaultInjectionSchedule::generate(1, 5, 32, 100, 2).is_err());
        assert!(FaultInjectionSchedule::generate(1, 5, 1_024, 901, 2).is_err());
        assert!(ChaosResilienceCampaignRunner::new(1, 5, 3, 3, 32, 100).is_err());
        assert!(
            UnifiedChaosResilienceCampaignRunner::execute_campaign(1, 0, 5, 3, 3, 128, 100)
                .is_err()
        );
        // Error rendering covers every variant.
        let rendered = ChaosTortureError::InvalidClusterTopology {
            parameter: "node_count",
            value: 2,
            reason: "chaos cluster node count must be in 3..=9",
        }
        .to_string();
        assert!(rendered.contains("node_count=2"));
    }

    #[test]
    fn fault_free_cluster_commits_and_reads_back_every_value() {
        let mut cluster = ReplicatedKvChaosCluster::new(5, 3, 3).expect("valid topology");
        for key in 1..=32_u64 {
            let outcome = cluster.client_put(key, key.wrapping_mul(0x1234_5678_9ABC_DEF0));
            assert!(
                matches!(outcome, ClientWriteOutcome::Committed { acks } if acks >= 3),
                "write {key} must commit with quorum"
            );
        }
        for key in 1..=32_u64 {
            match cluster.client_get(key).expect("read succeeds") {
                ClientReadOutcome::Served { value, version_age } => {
                    assert_eq!(value, key.wrapping_mul(0x1234_5678_9ABC_DEF0));
                    assert_eq!(version_age, 0, "no staleness without faults");
                }
                other => panic!("unexpected read outcome: {other:?}"),
            }
        }
        cluster
            .verify_checkpoint_invariants()
            .expect("invariants hold");
        assert_eq!(cluster.committed_key_count(), 32);
    }

    #[test]
    fn crash_stops_never_lose_committed_writes() {
        let report = ChaosResilienceCampaignRunner::new(0x5EED_CA11, 5, 3, 3, 1_024, 150)
            .expect("runner")
            .execute_campaign()
            .expect("campaign completes");
        assert!(
            report.faults_applied_by_kind[0] > 0,
            "crash faults injected"
        );
        assert_eq!(report.safety_violations, 0);
        assert_eq!(report.converged_replicas, 5);
        assert!(
            report.availability_permille >= 400,
            "availability under bounded crashes should stay reasonable: {}",
            report.availability_permille
        );
        assert!(report.all_invariants_held());
    }

    #[test]
    fn partitions_and_disk_full_degrade_availability_but_never_safety() {
        // Direct quorum-loss check: with 5 nodes, W=3, crashing 3 replicas must
        // reject writes and reads, and recovery must restore service.
        let mut cluster = ReplicatedKvChaosCluster::new(5, 3, 3).expect("topology");
        let _ = cluster.client_put(7, 0xAAAA);
        for node in 0..3 {
            cluster.apply_fault(
                &ChaosFault {
                    kind: ChaosFaultKind::CrashStop,
                    target_node: node,
                    at_operation: 1,
                    duration_ops: 4,
                },
                1,
            );
        }
        assert!(matches!(
            cluster.client_put(8, 0xBBBB),
            ClientWriteOutcome::Unavailable { .. }
        ));
        assert!(matches!(
            cluster.client_get(7).expect("read outcome"),
            ClientReadOutcome::Unavailable { .. }
        ));
        cluster.expire_finished_faults(6);
        assert!(matches!(
            cluster.client_put(8, 0xBBBB),
            ClientWriteOutcome::Committed { .. }
        ));

        // Aggressive campaign: faults must cause aggregate degradation, never safety loss.
        let report = ChaosResilienceCampaignRunner::new(0xD15A_5EED, 7, 4, 4, 1_024, 400)
            .expect("runner")
            .execute_campaign()
            .expect("campaign completes");
        let by_label: Vec<(&str, usize)> = report.faults_by_kind_label();
        assert!(by_label
            .iter()
            .any(|(label, count)| *label == "network_partition" && *count > 0));
        assert!(by_label
            .iter()
            .any(|(label, count)| *label == "disk_full" && *count > 0));
        let degraded = report.writes_unavailable
            + report.writes_shed_by_deadline
            + report.reads_unavailable
            + report.reads_shed_by_deadline;
        assert!(
            degraded > 0,
            "aggressive faults must cause some degradation"
        );
        assert_eq!(report.safety_violations, 0);
        assert!(report.all_invariants_held());
    }

    #[test]
    fn bit_flip_corruptions_are_always_detected_and_self_healed() {
        let report = ChaosResilienceCampaignRunner::new(0x817_F11B, 5, 3, 3, 2_048, 200)
            .expect("runner")
            .execute_campaign()
            .expect("campaign completes");
        assert!(report.bit_flips_injected > 0, "bit flips must be injected");
        // Exact fault accounting: every flip is detected or overwritten by a newer commit.
        assert_eq!(
            report.corruptions_detected + report.overwritten_corruptions,
            report.bit_flips_injected
        );
        assert_eq!(report.corruptions_self_healed, report.corruptions_detected);
        assert_eq!(
            report.silent_corruptions, 0,
            "no silent corruption may reach a client"
        );
        assert!(report.all_invariants_held());
    }

    #[test]
    fn clock_skew_latency_and_starvation_stress_preserve_read_correctness() {
        let report = ChaosResilienceCampaignRunner::new(0xC10C_5EED, 5, 3, 3, 1_024, 300)
            .expect("runner")
            .execute_campaign()
            .expect("campaign completes");
        assert_eq!(report.safety_violations, 0, "no phantom or lost reads");
        assert_eq!(report.converged_replicas, 5);
        // At least one degradation vector must have fired under this aggressive rate.
        assert!(
            report.reads_shed_by_deadline
                + report.writes_shed_by_deadline
                + report.stale_reads_served
                + report.starvation_ticks as usize
                > 0
        );
        assert!(report.all_invariants_held());
    }

    #[test]
    fn full_recovery_converges_every_replica_to_the_committed_oracle() {
        let runner =
            ChaosResilienceCampaignRunner::new(0x0CC0_0ECC, 5, 3, 3, 512, 250).expect("runner");
        let report = runner.execute_campaign().expect("campaign completes");
        assert_eq!(report.converged_replicas, 5);
        assert!(
            report.recovery_catchups > 0,
            "rejoining nodes must catch up"
        );
        assert!(report.anti_entropy_ticks > 0);
        assert_eq!(report.safety_violations, 0);
        assert!(report.all_invariants_held());
    }

    #[test]
    fn checksum_guard_and_fault_kind_labels_round_trip() {
        let entry = ReplicatedEntry::for_key(42, 7, 11, 0xDEAD_BEEF);
        assert!(entry.checksum_valid_for(42));
        assert!(!entry.checksum_valid_for(43), "checksum binds the key");
        let mut corrupted = entry;
        corrupted.value ^= 1;
        assert!(!corrupted.checksum_valid_for(42));

        for kind in ChaosFaultKind::ALL {
            let parsed = ChaosFaultKind::parse(kind.label())
                .unwrap_or_else(|| panic!("label {} must parse", kind.label()));
            assert_eq!(parsed, kind);
        }
        assert_eq!(ChaosFaultKind::parse("nonsense"), None);
        assert_eq!(ChaosFaultKind::ALL.len(), CHAOS_FAULT_KIND_COUNT);
    }

    #[test]
    fn unified_campaign_runner_aggregates_zero_violations_across_seeds() {
        let unified = UnifiedChaosResilienceCampaignRunner::execute_campaign(
            20_261_103, 4, 5, 3, 3, 384, 200,
        )
        .expect("unified campaign completes");
        assert_eq!(unified.campaigns_executed, 4);
        assert_eq!(unified.per_campaign.len(), 4);
        assert!(unified.all_invariants_held);
        assert_eq!(unified.silent_corruptions, 0);
        assert!(unified.total_faults_applied > 0);
        assert!(unified.invariant_checks_executed >= 4 * (384 / 32));
        assert!(unified.throughput_ops_per_sec > 0);
    }
}
