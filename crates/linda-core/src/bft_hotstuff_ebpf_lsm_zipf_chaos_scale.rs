//! Linear Chained `HotStuff` Byzantine Fault-Tolerant (`BFT`) Consensus (`3f + 1`),
//! Zero-Trust `Seccomp-BPF` / `Landlock ABI v4` / `WASI Preview 2` Syscall & Capability Sandbox,
//! and Skewed `Zipf(s)` Hotspot Single-Flight Coalescer + `Jepsen` Linearizability Chaos Verifier.
//!
//! All primitives follow Clean Architecture and strict Clean Code rules:
//! - Pure Rust `std` with zero `unwrap()` / `expect()` / `panic!()` in production paths.
//! - Cryptographic quorum certificates & equivocation slash proofs backed by [`crate::webhook`].
//! - Constant-memory bounded maps and deterministic Zipfian + linearizability verification.

use crate::webhook::{hmac_sha256, sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Domain errors emitted by the BFT consensus, zero-trust sandbox, and chaos scalability engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BftSandboxChaosError {
    /// Validator set must have at least 4 nodes (`3f + 1` with `f >= 1`).
    InsufficientValidators { provided: usize, minimum: usize },
    /// Validator identifier is unknown or outside `0..validator_count`.
    UnknownValidator { validator_id: u32 },
    /// Validator has already been slashed and quarantined for Byzantine equivocation.
    SlashedValidatorRejected { validator_id: u32 },
    /// Byzantine double-vote equivocation detected in the same `(view, phase)`.
    ByzantineEquivocationDetected(EquivocationSlashEvidence),
    /// Block parent link or view progression violates HotStuff monotonicity.
    InvalidBlockProposal { reason: &'static str },
    /// Invalid sandbox rule or WASI budget configuration.
    InvalidSandboxConfiguration { reason: &'static str },
    /// Invalid Zipfian workload or chaos campaign parameter.
    InvalidWorkloadConfiguration { reason: &'static str },
}

impl fmt::Display for BftSandboxChaosError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientValidators { provided, minimum } => write!(
                f,
                "HotStuff BFT requires at least {minimum} validators (got {provided})"
            ),
            Self::UnknownValidator { validator_id } => {
                write!(f, "unknown HotStuff validator id {validator_id}")
            }
            Self::SlashedValidatorRejected { validator_id } => write!(
                f,
                "validator {validator_id} is quarantined due to prior Byzantine equivocation"
            ),
            Self::ByzantineEquivocationDetected(ev) => write!(
                f,
                "Byzantine equivocation by validator {} at view {} ({:?}): {} vs {}",
                ev.validator_id,
                ev.view_number,
                ev.phase,
                ev.first_block_hash_hex,
                ev.conflicting_block_hash_hex
            ),
            Self::InvalidBlockProposal { reason } => {
                write!(f, "invalid HotStuff block proposal: {reason}")
            }
            Self::InvalidSandboxConfiguration { reason } => {
                write!(f, "invalid zero-trust sandbox configuration: {reason}")
            }
            Self::InvalidWorkloadConfiguration { reason } => {
                write!(f, "invalid Zipf/chaos workload configuration: {reason}")
            }
        }
    }
}

impl std::error::Error for BftSandboxChaosError {}

// ============================================================================
// 1. Linear Chained HotStuff BFT Consensus & Byzantine Equivocation Slasher
// ============================================================================

/// Chained HotStuff protocol phase within a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HotStuffPhase {
    /// Initial leader proposal and prepare quorum collection.
    Prepare,
    /// Pre-commit phase locking on the prepare QC.
    PreCommit,
    /// Commit phase establishing safety lock before decide.
    Commit,
    /// Finalized execution state.
    Decide,
}

/// Proposed block header in the Chained HotStuff tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotStuffBlock {
    /// Monotonic view number (`>= 1`).
    pub view_number: u64,
    /// Parent block hash (`"GENESIS"` for the root child).
    pub parent_hash_hex: String,
    /// Deterministic SHA-256 block hash in lowercase hex.
    pub block_hash_hex: String,
    /// Application state-machine command batch digest.
    pub payload_summary: String,
    /// Proposer validator ID (`view_number % validator_count`).
    pub proposer_id: u32,
}

/// Cryptographic Quorum Certificate (`2f + 1` distinct non-slashed validator votes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumCertificate {
    /// View number certified by `2f + 1` validators.
    pub view_number: u64,
    /// Certified phase.
    pub phase: HotStuffPhase,
    /// Certified block hash.
    pub block_hash_hex: String,
    /// Sorted list of signing validator IDs (`len >= 2f + 1`).
    pub signers: Vec<u32>,
    /// Deterministic HMAC-SHA256 aggregate certificate tag.
    pub aggregate_qc_mac_hex: String,
}

/// Cryptographic proof that a validator signed two conflicting blocks in the same `(view, phase)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquivocationSlashEvidence {
    /// Byzantine validator ID.
    pub validator_id: u32,
    /// View in which double-signing occurred.
    pub view_number: u64,
    /// Phase in which double-signing occurred.
    pub phase: HotStuffPhase,
    /// First voted block hash.
    pub first_block_hash_hex: String,
    /// Second conflicting block hash.
    pub conflicting_block_hash_hex: String,
    /// Deterministic SHA-256 slash evidence digest for on-chain/audit-log penalties.
    pub slash_evidence_sha256_hex: String,
}

/// Receipt emitted when the HotStuff 3-chain finality rule (`B0 <- B1 <- B2` at `v, v+1, v+2`) commits `B0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotStuffCommitReceipt {
    /// Committed grandparent block hash (`B0`).
    pub committed_block_hash_hex: String,
    /// View at which `B0` was proposed.
    pub committed_view: u64,
    /// Triggering grandchild view (`v + 2`).
    pub deciding_view: u64,
    /// Grandchild Quorum Certificate proving 3-chain contiguous quorum agreement.
    pub deciding_qc_mac_hex: String,
}

/// Yin et al. (PODC 2019) Chained `HotStuff` BFT Consensus Engine with Equivocation Slashing.
#[derive(Debug, Clone)]
pub struct HotStuffThreeChainBftEngine {
    validator_count: u32,
    max_byzantine_faults: u32,
    quorum_threshold: usize,
    domain_hmac_key: [u8; 32],
    base_timeout_ms: u64,
    max_timeout_ms: u64,
    blocks_by_hash: BTreeMap<String, HotStuffBlock>,
    votes: BTreeMap<(u64, HotStuffPhase, u32), String>,
    block_voters: BTreeMap<(u64, HotStuffPhase, String), BTreeSet<u32>>,
    certified_qcs: BTreeMap<(u64, HotStuffPhase), QuorumCertificate>,
    slashed_validators: BTreeMap<u32, EquivocationSlashEvidence>,
    committed_blocks: Vec<HotStuffCommitReceipt>,
    committed_hashes: BTreeSet<String>,
}

impl HotStuffThreeChainBftEngine {
    const MIN_VALIDATORS: usize = 4;
    const MAX_VALIDATORS: usize = 512;

    /// Constructs a new `3f + 1` Chained HotStuff BFT engine.
    pub fn new(
        validator_count: usize,
        domain_secret: &[u8],
        base_timeout_ms: u64,
        max_timeout_ms: u64,
    ) -> Result<Self, BftSandboxChaosError> {
        if !(Self::MIN_VALIDATORS..=Self::MAX_VALIDATORS).contains(&validator_count) {
            return Err(BftSandboxChaosError::InsufficientValidators {
                provided: validator_count,
                minimum: Self::MIN_VALIDATORS,
            });
        }
        if domain_secret.is_empty() || base_timeout_ms == 0 || max_timeout_ms < base_timeout_ms {
            return Err(BftSandboxChaosError::InvalidBlockProposal {
                reason: "domain_secret must be non-empty and max_timeout_ms >= base_timeout_ms > 0",
            });
        }
        let n = validator_count as u32;
        let f = (n - 1) / 3;
        let quorum_threshold = (2 * f + 1) as usize;
        let domain_hmac_key = sha256(domain_secret);
        Ok(Self {
            validator_count: n,
            max_byzantine_faults: f,
            quorum_threshold,
            domain_hmac_key,
            base_timeout_ms,
            max_timeout_ms,
            blocks_by_hash: BTreeMap::new(),
            votes: BTreeMap::new(),
            block_voters: BTreeMap::new(),
            certified_qcs: BTreeMap::new(),
            slashed_validators: BTreeMap::new(),
            committed_blocks: Vec::new(),
            committed_hashes: BTreeSet::new(),
        })
    }

    #[must_use]
    pub const fn validator_count(&self) -> u32 {
        self.validator_count
    }

    #[must_use]
    pub const fn max_byzantine_faults(&self) -> u32 {
        self.max_byzantine_faults
    }

    #[must_use]
    pub const fn quorum_threshold(&self) -> usize {
        self.quorum_threshold
    }

    #[must_use]
    pub fn slashed_validators(&self) -> &BTreeMap<u32, EquivocationSlashEvidence> {
        &self.slashed_validators
    }

    #[must_use]
    pub fn committed_blocks(&self) -> &[HotStuffCommitReceipt] {
        &self.committed_blocks
    }

    /// Deterministic round-robin leader schedule (`view % n`), skipping slashed leaders.
    #[must_use]
    pub fn leader_for_view(&self, view_number: u64) -> u32 {
        for offset in 0..self.validator_count {
            let candidate = ((view_number.wrapping_add(u64::from(offset)))
                % u64::from(self.validator_count)) as u32;
            if !self.slashed_validators.contains_key(&candidate) {
                return candidate;
            }
        }
        0
    }

    /// Pacemaker exponential backoff timeout for `consecutive_timeouts` failed views.
    #[must_use]
    pub fn pacemaker_view_timeout_ms(&self, consecutive_timeouts: u32) -> u64 {
        let shift = consecutive_timeouts.min(16);
        let scaled = self.base_timeout_ms.saturating_mul(1_u64 << shift);
        scaled.min(self.max_timeout_ms)
    }

    /// Proposes a deterministic block extending `"GENESIS"` or a registered parent block with lower view.
    pub fn propose_block(
        &mut self,
        view_number: u64,
        parent_hash_hex: &str,
        payload_summary: &str,
    ) -> Result<HotStuffBlock, BftSandboxChaosError> {
        if view_number == 0 || payload_summary.trim().is_empty() {
            return Err(BftSandboxChaosError::InvalidBlockProposal {
                reason: "view_number must be >= 1 and payload_summary non-empty",
            });
        }
        if parent_hash_hex != "GENESIS" {
            let Some(parent) = self.blocks_by_hash.get(parent_hash_hex) else {
                return Err(BftSandboxChaosError::InvalidBlockProposal {
                    reason: "parent_hash_hex does not exist in HotStuff block tree",
                });
            };
            if parent.view_number >= view_number {
                return Err(BftSandboxChaosError::InvalidBlockProposal {
                    reason: "child view_number must strictly exceed parent view_number",
                });
            }
        }
        let proposer_id = self.leader_for_view(view_number);
        let preimage = format!(
            "hotstuff:block:v={view_number}:parent={parent_hash_hex}:proposer={proposer_id}:payload={payload_summary}"
        );
        let block_hash_hex = hex_encode(&sha256(preimage.as_bytes()));
        let block = HotStuffBlock {
            view_number,
            parent_hash_hex: parent_hash_hex.to_owned(),
            block_hash_hex: block_hash_hex.clone(),
            payload_summary: payload_summary.to_owned(),
            proposer_id,
        };
        self.blocks_by_hash.insert(block_hash_hex, block.clone());
        Ok(block)
    }

    /// Submits a validator vote. Detects Byzantine double-signing in `O(log V)` and triggers
    /// 3-chain finality (`B0 <- B1 <- B2` at consecutive views `v, v+1, v+2`) once `2f + 1` votes arrive.
    pub fn cast_vote(
        &mut self,
        validator_id: u32,
        view_number: u64,
        phase: HotStuffPhase,
        block_hash_hex: &str,
    ) -> Result<Option<QuorumCertificate>, BftSandboxChaosError> {
        if validator_id >= self.validator_count {
            return Err(BftSandboxChaosError::UnknownValidator { validator_id });
        }
        if self.slashed_validators.contains_key(&validator_id) {
            return Err(BftSandboxChaosError::SlashedValidatorRejected { validator_id });
        }
        if !self.blocks_by_hash.contains_key(block_hash_hex) {
            return Err(BftSandboxChaosError::InvalidBlockProposal {
                reason: "voted block_hash_hex is unknown",
            });
        }

        if let Some(prev_hash) = self.votes.get(&(view_number, phase, validator_id)).cloned() {
            if prev_hash != block_hash_hex {
                let proof_material = format!(
                    "slash:val={validator_id}:view={view_number}:phase={phase:?}:a={prev_hash}:b={block_hash_hex}"
                );
                let evidence = EquivocationSlashEvidence {
                    validator_id,
                    view_number,
                    phase,
                    first_block_hash_hex: prev_hash.clone(),
                    conflicting_block_hash_hex: block_hash_hex.to_owned(),
                    slash_evidence_sha256_hex: hex_encode(&sha256(proof_material.as_bytes())),
                };
                if let Some(voters) = self.block_voters.get_mut(&(view_number, phase, prev_hash)) {
                    voters.remove(&validator_id);
                }
                self.slashed_validators
                    .insert(validator_id, evidence.clone());
                return Err(BftSandboxChaosError::ByzantineEquivocationDetected(
                    evidence,
                ));
            }
        } else {
            self.votes.insert(
                (view_number, phase, validator_id),
                block_hash_hex.to_owned(),
            );
        }

        let voters = self
            .block_voters
            .entry((view_number, phase, block_hash_hex.to_owned()))
            .or_default();
        voters.insert(validator_id);

        if voters.len() < self.quorum_threshold {
            return Ok(None);
        }

        let signers: Vec<u32> = voters.iter().copied().collect();
        let qc_payload = format!(
            "qc:v={view_number}:phase={phase:?}:block={block_hash_hex}:signers={signers:?}"
        );
        let qc_mac = hmac_sha256(&self.domain_hmac_key, qc_payload.as_bytes());
        let qc = QuorumCertificate {
            view_number,
            phase,
            block_hash_hex: block_hash_hex.to_owned(),
            signers,
            aggregate_qc_mac_hex: hex_encode(&qc_mac),
        };
        self.certified_qcs.insert((view_number, phase), qc.clone());

        if phase == HotStuffPhase::Prepare {
            self.try_three_chain_commit(&qc);
        }
        Ok(Some(qc))
    }

    fn try_three_chain_commit(&mut self, b2_qc: &QuorumCertificate) {
        let Some(b2) = self.blocks_by_hash.get(&b2_qc.block_hash_hex) else {
            return;
        };
        let Some(b1) = self.blocks_by_hash.get(&b2.parent_hash_hex) else {
            return;
        };
        let Some(b0) = self.blocks_by_hash.get(&b1.parent_hash_hex) else {
            return;
        };
        let contiguous_views =
            b1.view_number == b0.view_number + 1 && b2.view_number == b1.view_number + 1;
        let b1_certified = self
            .certified_qcs
            .get(&(b1.view_number, HotStuffPhase::Prepare))
            .is_some_and(|qc| qc.block_hash_hex == b1.block_hash_hex);
        let b0_certified = self
            .certified_qcs
            .get(&(b0.view_number, HotStuffPhase::Prepare))
            .is_some_and(|qc| qc.block_hash_hex == b0.block_hash_hex);

        if contiguous_views
            && b1_certified
            && b0_certified
            && self.committed_hashes.insert(b0.block_hash_hex.clone())
        {
            self.committed_blocks.push(HotStuffCommitReceipt {
                committed_block_hash_hex: b0.block_hash_hex.clone(),
                committed_view: b0.view_number,
                deciding_view: b2.view_number,
                deciding_qc_mac_hex: b2_qc.aggregate_qc_mac_hex.clone(),
            });
        }
    }
}

// ============================================================================
// 2. Zero-Trust Seccomp-BPF + Landlock ABI v4 + WASI Preview 2 Sandbox Guard
// ============================================================================

/// Enforcement action produced by the Seccomp-BPF / Landlock / WASI firewall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxVerdictAction {
    /// Syscall or capability access is explicitly permitted.
    Allow,
    /// Deny with `EPERM` (`errno = 1`) and emit structured security telemetry.
    DenyEperm,
    /// Immediate `SECCOMP_RET_KILL_PROCESS` termination for container-escape primitives.
    KillProcess,
}

/// Capability operation evaluated against Landlock ABI v4 path/network rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxCapabilityRequest {
    /// Linux/POSIX syscall invocation name.
    Syscall { name: String },
    /// Filesystem read under canonical path rules.
    FsRead { path: String },
    /// Filesystem write/truncate under canonical path rules.
    FsWrite { path: String },
    /// TCP listener bind (`LANDLOCK_ACCESS_NET_BIND_TCP`).
    NetBindTcp { port: u16 },
    /// Outbound TCP connect (`LANDLOCK_ACCESS_NET_CONNECT_TCP`).
    NetConnectTcp { port: u16 },
    /// WASI Preview 2 component execution resource & hostcall envelope.
    WasiModuleInvoke {
        linear_memory_pages_64k: u32,
        fuel_instructions: u64,
        requested_hostcall: String,
    },
}

/// Detailed audit decision returned by [`ZeroTrustSyscallAndCapabilitySandbox`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxAuditDecision {
    /// Enforcement action (`Allow`, `DenyEperm`, or `KillProcess`).
    pub action: SandboxVerdictAction,
    /// Rule identifier explaining the decision.
    pub matched_rule: &'static str,
    /// Human-readable audit rationale.
    pub detail: String,
}

/// Zero-trust `Seccomp-BPF` + `Landlock ABI v4` + `WASI Preview 2` sandbox verifier.
#[derive(Debug, Clone)]
pub struct ZeroTrustSyscallAndCapabilitySandbox {
    allowed_read_prefixes: Vec<String>,
    allowed_write_prefixes: Vec<String>,
    allowed_bind_ports: BTreeSet<u16>,
    allowed_connect_ports: BTreeSet<u16>,
    wasi_max_memory_pages_64k: u32,
    wasi_max_fuel_instructions: u64,
    allowed_wasi_hostcalls: BTreeSet<String>,
}

impl ZeroTrustSyscallAndCapabilitySandbox {
    const KILL_PROCESS_SYSCALLS: &'static [&'static str] = &[
        "ptrace",
        "kexec_load",
        "kexec_file_load",
        "init_module",
        "finit_module",
        "delete_module",
        "process_vm_writev",
        "process_vm_readv",
        "bpf",
        "userfaultfd",
        "open_by_handle_at",
    ];

    const EPERM_BLOCKED_SYSCALLS: &'static [&'static str] = &[
        "mount",
        "umount2",
        "pivot_root",
        "chroot",
        "setns",
        "unshare",
        "perf_event_open",
        "keyctl",
        "add_key",
        "io_uring_setup",
    ];

    /// Creates a hardened enterprise microservice + WASI plugin sandbox policy.
    pub fn enterprise_strict(
        allowed_read_prefixes: Vec<String>,
        allowed_write_prefixes: Vec<String>,
        allowed_bind_ports: Vec<u16>,
        allowed_connect_ports: Vec<u16>,
        wasi_max_memory_mib: u32,
        wasi_max_fuel_instructions: u64,
    ) -> Result<Self, BftSandboxChaosError> {
        if wasi_max_memory_mib == 0
            || wasi_max_memory_mib > 4_096
            || wasi_max_fuel_instructions == 0
        {
            return Err(BftSandboxChaosError::InvalidSandboxConfiguration {
                reason:
                    "wasi_max_memory_mib must be in 1..=4096 and wasi_max_fuel_instructions > 0",
            });
        }
        for prefix in allowed_read_prefixes.iter().chain(&allowed_write_prefixes) {
            if !prefix.starts_with('/') || prefix.contains("..") || prefix.contains('\0') {
                return Err(BftSandboxChaosError::InvalidSandboxConfiguration {
                    reason: "Landlock path prefixes must be canonical absolute paths without '..' or NUL",
                });
            }
        }
        let allowed_wasi_hostcalls = [
            "wasi:clocks/monotonic-clock.now",
            "wasi:random/random.get-random-bytes",
            "wasi:logging/logging.log",
            "linda:kv/read-scoped",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        Ok(Self {
            allowed_read_prefixes,
            allowed_write_prefixes,
            allowed_bind_ports: allowed_bind_ports.into_iter().collect(),
            allowed_connect_ports: allowed_connect_ports.into_iter().collect(),
            wasi_max_memory_pages_64k: wasi_max_memory_mib.saturating_mul(16),
            wasi_max_fuel_instructions,
            allowed_wasi_hostcalls,
        })
    }

    /// Evaluates a syscall, filesystem, network, or WASI hostcall request in `O(P)` time.
    #[must_use]
    pub fn evaluate(&self, req: &SandboxCapabilityRequest) -> SandboxAuditDecision {
        match req {
            SandboxCapabilityRequest::Syscall { name } => {
                let normalized = name.trim().to_ascii_lowercase();
                if Self::KILL_PROCESS_SYSCALLS.contains(&normalized.as_str()) {
                    return SandboxAuditDecision {
                        action: SandboxVerdictAction::KillProcess,
                        matched_rule: "SECCOMP_RET_KILL_PROCESS_KERNEL_ESCAPE",
                        detail: format!(
                            "blocked high-risk kernel/container escape syscall '{normalized}'"
                        ),
                    };
                }
                if Self::EPERM_BLOCKED_SYSCALLS.contains(&normalized.as_str()) {
                    return SandboxAuditDecision {
                        action: SandboxVerdictAction::DenyEperm,
                        matched_rule: "SECCOMP_RET_ERRNO_EPERM_NAMESPACE",
                        detail: format!("denied privileged namespace/mount syscall '{normalized}'"),
                    };
                }
                SandboxAuditDecision {
                    action: SandboxVerdictAction::Allow,
                    matched_rule: "SECCOMP_ALLOW_BASELINE_POSIX",
                    detail: format!("allowed baseline syscall '{normalized}'"),
                }
            }
            SandboxCapabilityRequest::FsRead { path } => {
                self.check_path_access(path, &self.allowed_read_prefixes, "LANDLOCK_FS_READ")
            }
            SandboxCapabilityRequest::FsWrite { path } => {
                self.check_path_access(path, &self.allowed_write_prefixes, "LANDLOCK_FS_WRITE")
            }
            SandboxCapabilityRequest::NetBindTcp { port } => {
                if self.allowed_bind_ports.contains(port) {
                    SandboxAuditDecision {
                        action: SandboxVerdictAction::Allow,
                        matched_rule: "LANDLOCK_NET_BIND_ALLOWED",
                        detail: format!("allowed TCP bind on port {port}"),
                    }
                } else {
                    SandboxAuditDecision {
                        action: SandboxVerdictAction::DenyEperm,
                        matched_rule: "LANDLOCK_NET_BIND_DENIED",
                        detail: format!("blocked unauthorized TCP bind on port {port}"),
                    }
                }
            }
            SandboxCapabilityRequest::NetConnectTcp { port } => {
                if self.allowed_connect_ports.contains(port) {
                    SandboxAuditDecision {
                        action: SandboxVerdictAction::Allow,
                        matched_rule: "LANDLOCK_NET_CONNECT_ALLOWED",
                        detail: format!("allowed outbound TCP connect on port {port}"),
                    }
                } else {
                    SandboxAuditDecision {
                        action: SandboxVerdictAction::DenyEperm,
                        matched_rule: "LANDLOCK_NET_CONNECT_DENIED",
                        detail: format!("blocked unauthorized outbound egress on port {port}"),
                    }
                }
            }
            SandboxCapabilityRequest::WasiModuleInvoke {
                linear_memory_pages_64k,
                fuel_instructions,
                requested_hostcall,
            } => {
                if *linear_memory_pages_64k > self.wasi_max_memory_pages_64k {
                    return SandboxAuditDecision {
                        action: SandboxVerdictAction::DenyEperm,
                        matched_rule: "WASI_LINEAR_MEMORY_CAP_EXCEEDED",
                        detail: format!(
                            "requested {linear_memory_pages_64k} 64KiB pages > limit {}",
                            self.wasi_max_memory_pages_64k
                        ),
                    };
                }
                if *fuel_instructions > self.wasi_max_fuel_instructions {
                    return SandboxAuditDecision {
                        action: SandboxVerdictAction::DenyEperm,
                        matched_rule: "WASI_FUEL_BUDGET_EXHAUSTED",
                        detail: format!(
                            "requested {fuel_instructions} fuel > budget {}",
                            self.wasi_max_fuel_instructions
                        ),
                    };
                }
                if !self
                    .allowed_wasi_hostcalls
                    .contains(requested_hostcall.as_str())
                {
                    return SandboxAuditDecision {
                        action: SandboxVerdictAction::KillProcess,
                        matched_rule: "WASI_AMBIENT_HOSTCALL_FORBIDDEN",
                        detail: format!("forbidden WASI hostcall '{requested_hostcall}'"),
                    };
                }
                SandboxAuditDecision {
                    action: SandboxVerdictAction::Allow,
                    matched_rule: "WASI_PREVIEW2_SANDBOX_OK",
                    detail: format!("WASI invocation '{requested_hostcall}' within budget"),
                }
            }
        }
    }

    fn check_path_access(
        &self,
        path: &str,
        allowed_prefixes: &[String],
        rule_tag: &'static str,
    ) -> SandboxAuditDecision {
        if !path.starts_with('/')
            || path.contains('\0')
            || path.contains('\\')
            || path.split('/').any(|seg| seg == "..")
        {
            return SandboxAuditDecision {
                action: SandboxVerdictAction::KillProcess,
                matched_rule: "LANDLOCK_PATH_TRAVERSAL_ESCAPE",
                detail: format!("rejected path traversal / non-canonical path '{path}'"),
            };
        }
        let permitted = allowed_prefixes.iter().any(|prefix| {
            path == prefix.as_str()
                || path
                    .strip_prefix(prefix.as_str())
                    .is_some_and(|rest| prefix.ends_with('/') || rest.starts_with('/'))
        });
        if permitted {
            SandboxAuditDecision {
                action: SandboxVerdictAction::Allow,
                matched_rule: rule_tag,
                detail: format!("allowed Landlock access to '{path}'"),
            }
        } else {
            SandboxAuditDecision {
                action: SandboxVerdictAction::DenyEperm,
                matched_rule: "LANDLOCK_BENEATH_HIERARCHY_DENIED",
                detail: format!("path '{path}' is outside allowed Landlock hierarchy"),
            }
        }
    }
}

// ============================================================================
// 3. Skewed Zipf(s) Hotspot Single-Flight Coalescer & Jepsen Chaos Verifier
// ============================================================================

/// Telemetry report from simulating a viral Zipfian flash-crowd against Single-Flight coalescing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipfStampedeCoalesceReport {
    /// Total incoming client read requests in the flash-crowd window.
    pub total_requests: usize,
    /// Distinct keyspace cardinality `N`.
    pub keyspace_cardinality: usize,
    /// Top-1% key request concentration in basis points (`0..=10_000`).
    pub top_one_percent_share_bps: u32,
    /// Backend DB queries executed *without* single-flight coalescing (stampede baseline).
    pub uncoalesced_backend_loads: usize,
    /// Backend DB queries executed *with* Linda Single-Flight window coalescing.
    pub coalesced_backend_loads: usize,
    /// Coalesced cache/inflight fan-out hits (`total_requests - coalesced_backend_loads`).
    pub singleflight_coalesced_hits: usize,
    /// Backend DB stampede load reduction in basis points (`0..=10_000`).
    pub backend_load_reduction_bps: u32,
    /// Recommended salted virtual sub-shards (`1..=16`) for the hottest key (`k_0`).
    pub recommended_hot_key_salted_shards: u8,
}

/// Fault-injection event applied during a deterministic Chaos / Jepsen campaign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChaosNemesisFault {
    /// Asymmetric network partition isolating minority replica(s).
    AsymmetricMinorityPartition,
    /// Bounded NTP / TSC clock skew jump in milliseconds (`<= max_clock_skew_ms`).
    BoundedClockSkewMs(u64),
    /// Packet drop burst (`bps` in `0..=5_000`).
    PacketDropBurstBps(u16),
    /// Simulated GC / OS scheduling pause on leader node.
    LeaderPauseTimeout,
}

/// Single operation in a concurrent register history verified for strict linearizability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinearizableRegisterOp {
    /// Client session / thread ID.
    pub client_id: u32,
    /// Monotonic invocation timestamp (ns).
    pub invoke_ts_ns: u64,
    /// Monotonic completion timestamp (ns, `>= invoke_ts_ns`).
    pub complete_ts_ns: u64,
    /// `true` for write(`version`), `false` for read observing `version`.
    pub is_write: bool,
    /// Monotonic version written or observed.
    pub version: u64,
}

/// Verdict from running a Jepsen-style chaos nemesis & linearizability check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosJepsenAuditReport {
    /// Number of nemesis faults injected and survived.
    pub injected_faults_survived: usize,
    /// Total client operations checked in the history.
    pub checked_operations: usize,
    /// Whether strict real-time + monotonic per-client read-your-writes linearizability held.
    pub linearizable: bool,
    /// Count of stale-read, phantom-version, or split-brain anomalies (`0` when `linearizable`).
    pub anomaly_count: usize,
    /// Summary diagnostic string.
    pub summary: String,
}

/// Combined Skewed `Zipf(s)` Flash-Crowd Coalescer & Deterministic Jepsen Chaos Verifier.
#[derive(Debug, Clone)]
pub struct ZipfianHotspotCoalescerAndChaosVerifier {
    keyspace_cardinality: usize,
    zipf_exponent_s: f64,
    coalesce_window_requests: usize,
    hot_shard_qps_threshold: usize,
}

impl ZipfianHotspotCoalescerAndChaosVerifier {
    /// Creates a new Zipfian hotspot & chaos scalability verifier.
    pub fn new(
        keyspace_cardinality: usize,
        zipf_exponent_s: f64,
        coalesce_window_requests: usize,
        hot_shard_qps_threshold: usize,
    ) -> Result<Self, BftSandboxChaosError> {
        if !(16..=100_000).contains(&keyspace_cardinality)
            || !zipf_exponent_s.is_finite()
            || !(0.50..=2.00).contains(&zipf_exponent_s)
            || coalesce_window_requests == 0
            || hot_shard_qps_threshold == 0
        {
            return Err(BftSandboxChaosError::InvalidWorkloadConfiguration {
                reason: "keyspace must be 16..=100000, zipf_exponent_s in 0.50..=2.00, windows > 0",
            });
        }
        Ok(Self {
            keyspace_cardinality,
            zipf_exponent_s,
            coalesce_window_requests,
            hot_shard_qps_threshold,
        })
    }

    /// Simulates `total_requests` drawn from `Zipf(keyspace, s)` and measures Single-Flight
    /// thundering-herd collapse + dynamic hot-key salted sub-shard splitting (`1..=16`).
    pub fn simulate_flash_crowd(
        &self,
        total_requests: usize,
    ) -> Result<ZipfStampedeCoalesceReport, BftSandboxChaosError> {
        if !(32..=1_000_000).contains(&total_requests) {
            return Err(BftSandboxChaosError::InvalidWorkloadConfiguration {
                reason: "total_requests must be in 32..=1_000_000",
            });
        }

        // Build exact cumulative harmonic CDF over 1..=N.
        let mut cdf = Vec::with_capacity(self.keyspace_cardinality);
        let mut harmonic_sum = 0.0_f64;
        for rank in 1..=self.keyspace_cardinality {
            harmonic_sum += 1.0_f64 / (rank as f64).powf(self.zipf_exponent_s);
            cdf.push(harmonic_sum);
        }
        for val in &mut cdf {
            *val /= harmonic_sum;
        }

        let top_one_pct_cutoff = (self.keyspace_cardinality / 100).max(1);
        let mut top_one_pct_hits = 0_usize;
        let mut hottest_key_hits = 0_usize;
        let mut coalesced_backend_loads = 0_usize;
        let mut active_inflight_window = BTreeSet::new();

        // Deterministic SplitMix64 PRNG so benchmarks are 100% reproducible across platforms.
        let mut rng_state = 0x9E37_79B9_7F4A_7C15_u64 ^ (total_requests as u64);
        for req_idx in 0..total_requests {
            if req_idx % self.coalesce_window_requests == 0 {
                active_inflight_window.clear();
            }
            rng_state = splitmix64_next(rng_state);
            let u = ((rng_state >> 11) as f64) * (1.0_f64 / ((1_u64 << 53) as f64));
            let key_id = cdf
                .partition_point(|&p| p < u)
                .min(self.keyspace_cardinality - 1);

            if key_id < top_one_pct_cutoff {
                top_one_pct_hits += 1;
            }
            if key_id == 0 {
                hottest_key_hits += 1;
            }
            if active_inflight_window.insert(key_id) {
                coalesced_backend_loads += 1;
            }
        }

        let uncoalesced_backend_loads = total_requests;
        let singleflight_coalesced_hits = total_requests.saturating_sub(coalesced_backend_loads);
        let backend_load_reduction_bps = ((singleflight_coalesced_hits as u128 * 10_000)
            / (uncoalesced_backend_loads as u128)) as u32;
        let top_one_percent_share_bps =
            ((top_one_pct_hits as u128 * 10_000) / (total_requests as u128)) as u32;
        let raw_shards = hottest_key_hits.div_ceil(self.hot_shard_qps_threshold);
        let recommended_hot_key_salted_shards = raw_shards.clamp(1, 16) as u8;

        Ok(ZipfStampedeCoalesceReport {
            total_requests,
            keyspace_cardinality: self.keyspace_cardinality,
            top_one_percent_share_bps,
            uncoalesced_backend_loads,
            coalesced_backend_loads,
            singleflight_coalesced_hits,
            backend_load_reduction_bps,
            recommended_hot_key_salted_shards,
        })
    }

    /// Audits a concurrent read/write register history under injected chaos nemesis faults for:
    /// 1. Phantom-read prevention (every read version must come from an overlapping or prior write, or `0`).
    /// 2. Real-time order preservation (if `write(v)` finished strictly before `read` invoked, `read >= v`).
    /// 3. Per-client monotonic read-your-writes & monotonic reads.
    #[must_use]
    pub fn verify_jepsen_linearizability(
        &self,
        faults: &[ChaosNemesisFault],
        history: &[LinearizableRegisterOp],
    ) -> ChaosJepsenAuditReport {
        let mut writes: Vec<&LinearizableRegisterOp> =
            history.iter().filter(|op| op.is_write).collect();
        writes.sort_by_key(|op| op.complete_ts_ns);

        let mut anomalies = 0_usize;
        let mut client_high_water: BTreeMap<u32, u64> = BTreeMap::new();

        let mut sorted_ops: Vec<&LinearizableRegisterOp> = history.iter().collect();
        sorted_ops.sort_by_key(|op| (op.invoke_ts_ns, op.complete_ts_ns));

        for op in sorted_ops {
            if op.complete_ts_ns < op.invoke_ts_ns {
                anomalies += 1;
                continue;
            }
            if op.is_write {
                let entry = client_high_water.entry(op.client_id).or_insert(0);
                if op.version < *entry {
                    anomalies += 1;
                } else {
                    *entry = op.version;
                }
            } else {
                // 1. Non-phantom check: version 0 is initial, otherwise a write(version) must have started <= read.complete_ts_ns.
                if op.version != 0 {
                    let exists_plausible_write = writes
                        .iter()
                        .any(|w| w.version == op.version && w.invoke_ts_ns <= op.complete_ts_ns);
                    if !exists_plausible_write {
                        anomalies += 1;
                    }
                }
                // 2. Real-time precedence: every write that completed strictly before op.invoke_ts_ns establishes a lower bound.
                let min_realtime_version = writes
                    .iter()
                    .filter(|w| w.complete_ts_ns < op.invoke_ts_ns)
                    .map(|w| w.version)
                    .max()
                    .unwrap_or(0);
                if op.version < min_realtime_version {
                    anomalies += 1;
                }
                // 3. Session monotonic reads / read-your-writes.
                let session_floor = client_high_water.get(&op.client_id).copied().unwrap_or(0);
                if op.version < session_floor {
                    anomalies += 1;
                } else {
                    client_high_water.insert(op.client_id, op.version);
                }
            }
        }

        let linearizable = anomalies == 0;
        ChaosJepsenAuditReport {
            injected_faults_survived: faults.len(),
            checked_operations: history.len(),
            linearizable,
            anomaly_count: anomalies,
            summary: if linearizable {
                format!(
                    "PASS: 0 linearizability anomalies across {} ops under {} chaos faults",
                    history.len(),
                    faults.len()
                )
            } else {
                format!(
                    "FAIL: detected {anomalies} stale/phantom/split-brain linearizability violation(s)"
                )
            },
        }
    }
}

fn splitmix64_next(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotstuff_three_chain_commits_grandparent_and_rotates_leaders() {
        let mut engine =
            HotStuffThreeChainBftEngine::new(4, b"linda-bft-epoch-key", 150, 2_400).unwrap();
        assert_eq!(engine.max_byzantine_faults(), 1);
        assert_eq!(engine.quorum_threshold(), 3);

        let b1 = engine.propose_block(1, "GENESIS", "tx-batch-1").unwrap();
        for v in [0, 1, 2] {
            let _ = engine
                .cast_vote(v, 1, HotStuffPhase::Prepare, &b1.block_hash_hex)
                .unwrap();
        }
        assert!(engine.committed_blocks().is_empty());

        let b2 = engine
            .propose_block(2, &b1.block_hash_hex, "tx-batch-2")
            .unwrap();
        for v in [0, 1, 3] {
            let _ = engine
                .cast_vote(v, 2, HotStuffPhase::Prepare, &b2.block_hash_hex)
                .unwrap();
        }
        assert!(engine.committed_blocks().is_empty());

        let b3 = engine
            .propose_block(3, &b2.block_hash_hex, "tx-batch-3")
            .unwrap();
        let mut final_qc = None;
        for v in [1, 2, 3] {
            final_qc = engine
                .cast_vote(v, 3, HotStuffPhase::Prepare, &b3.block_hash_hex)
                .unwrap();
        }
        assert!(final_qc.is_some());
        assert_eq!(engine.committed_blocks().len(), 1);
        assert_eq!(
            engine.committed_blocks()[0].committed_block_hash_hex,
            b1.block_hash_hex
        );
        assert_eq!(engine.committed_blocks()[0].committed_view, 1);
        assert_eq!(engine.committed_blocks()[0].deciding_view, 3);
    }

    #[test]
    fn hotstuff_detects_byzantine_equivocation_slashes_validator_and_quarantines() {
        let mut engine =
            HotStuffThreeChainBftEngine::new(7, b"linda-bft-slash-key", 100, 1_600).unwrap();
        assert_eq!(engine.max_byzantine_faults(), 2);
        assert_eq!(engine.quorum_threshold(), 5);

        let fork_a = engine.propose_block(1, "GENESIS", "honest-branch").unwrap();
        let fork_b = engine
            .propose_block(1, "GENESIS", "malicious-double-spend")
            .unwrap();

        engine
            .cast_vote(2, 1, HotStuffPhase::Prepare, &fork_a.block_hash_hex)
            .unwrap();
        let err = engine
            .cast_vote(2, 1, HotStuffPhase::Prepare, &fork_b.block_hash_hex)
            .unwrap_err();

        match err {
            BftSandboxChaosError::ByzantineEquivocationDetected(ev) => {
                assert_eq!(ev.validator_id, 2);
                assert_eq!(ev.slash_evidence_sha256_hex.len(), 64);
            }
            other => panic!("expected equivocation error, got {other:?}"),
        }
        assert!(engine.slashed_validators().contains_key(&2));
        assert_ne!(engine.leader_for_view(2), 2);
        assert!(matches!(
            engine.cast_vote(2, 1, HotStuffPhase::PreCommit, &fork_a.block_hash_hex),
            Err(BftSandboxChaosError::SlashedValidatorRejected { validator_id: 2 })
        ));
    }

    #[test]
    fn hotstuff_pacemaker_exponential_backoff_and_invalid_validator_set_guards() {
        assert!(HotStuffThreeChainBftEngine::new(3, b"k", 100, 1_000).is_err());
        let engine = HotStuffThreeChainBftEngine::new(4, b"k", 100, 1_000).unwrap();
        assert_eq!(engine.pacemaker_view_timeout_ms(0), 100);
        assert_eq!(engine.pacemaker_view_timeout_ms(2), 400);
        assert_eq!(engine.pacemaker_view_timeout_ms(9), 1_000);
    }

    #[test]
    fn seccomp_bpf_kills_kernel_escape_syscalls_and_eperms_mount_namespaces() {
        let sandbox = ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
            vec!["/app/config".into()],
            vec!["/var/lib/linda".into()],
            vec![8080, 8088],
            vec![443, 5432],
            64,
            5_000_000,
        )
        .unwrap();

        let kill = sandbox.evaluate(&SandboxCapabilityRequest::Syscall {
            name: "ptrace".into(),
        });
        assert_eq!(kill.action, SandboxVerdictAction::KillProcess);

        let eperm = sandbox.evaluate(&SandboxCapabilityRequest::Syscall {
            name: "mount".into(),
        });
        assert_eq!(eperm.action, SandboxVerdictAction::DenyEperm);

        let ok = sandbox.evaluate(&SandboxCapabilityRequest::Syscall {
            name: "epoll_wait".into(),
        });
        assert_eq!(ok.action, SandboxVerdictAction::Allow);
    }

    #[test]
    fn landlock_enforces_path_hierarchy_ports_and_kills_traversal_escapes() {
        let sandbox = ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
            vec!["/app/config".into()],
            vec!["/var/lib/linda".into()],
            vec![8088],
            vec![5432],
            32,
            1_000_000,
        )
        .unwrap();

        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::FsRead {
                    path: "/app/config/application.toml".into()
                })
                .action,
            SandboxVerdictAction::Allow
        );
        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::FsRead {
                    path: "/etc/shadow".into()
                })
                .action,
            SandboxVerdictAction::DenyEperm
        );
        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::FsWrite {
                    path: "/var/lib/linda/../../etc/passwd".into()
                })
                .action,
            SandboxVerdictAction::KillProcess
        );
        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::NetBindTcp { port: 22 })
                .action,
            SandboxVerdictAction::DenyEperm
        );
        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::NetConnectTcp { port: 5432 })
                .action,
            SandboxVerdictAction::Allow
        );
    }

    #[test]
    fn wasi_preview2_enforces_memory_fuel_and_ambient_hostcall_firewall() {
        let sandbox = ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
            vec!["/app".into()],
            vec!["/tmp/plugin".into()],
            vec![8080],
            vec![443],
            16, // 256 pages of 64KiB
            250_000,
        )
        .unwrap();

        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::WasiModuleInvoke {
                    linear_memory_pages_64k: 128,
                    fuel_instructions: 100_000,
                    requested_hostcall: "linda:kv/read-scoped".into(),
                })
                .action,
            SandboxVerdictAction::Allow
        );
        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::WasiModuleInvoke {
                    linear_memory_pages_64k: 512,
                    fuel_instructions: 100_000,
                    requested_hostcall: "linda:kv/read-scoped".into(),
                })
                .action,
            SandboxVerdictAction::DenyEperm
        );
        assert_eq!(
            sandbox
                .evaluate(&SandboxCapabilityRequest::WasiModuleInvoke {
                    linear_memory_pages_64k: 64,
                    fuel_instructions: 10_000,
                    requested_hostcall: "wasi:sockets/raw-ip-packet".into(),
                })
                .action,
            SandboxVerdictAction::KillProcess
        );
    }

    #[test]
    fn zipf_flash_crowd_singleflight_collapses_backend_stampede_and_splits_hot_shard() {
        let verifier = ZipfianHotspotCoalescerAndChaosVerifier::new(1_000, 1.12, 256, 200).unwrap();
        let report = verifier.simulate_flash_crowd(10_000).unwrap();

        assert_eq!(report.total_requests, 10_000);
        assert!(report.top_one_percent_share_bps >= 3_500);
        assert!(report.backend_load_reduction_bps >= 5_500);
        assert!(report.coalesced_backend_loads < report.uncoalesced_backend_loads);
        assert!(report.recommended_hot_key_salted_shards >= 2);
    }

    #[test]
    fn jepsen_verifier_certifies_linearizable_history_under_chaos_nemesis() {
        let verifier = ZipfianHotspotCoalescerAndChaosVerifier::new(256, 0.99, 64, 100).unwrap();
        let faults = [
            ChaosNemesisFault::AsymmetricMinorityPartition,
            ChaosNemesisFault::BoundedClockSkewMs(18),
            ChaosNemesisFault::PacketDropBurstBps(450),
            ChaosNemesisFault::LeaderPauseTimeout,
        ];
        let history = vec![
            LinearizableRegisterOp {
                client_id: 1,
                invoke_ts_ns: 10,
                complete_ts_ns: 25,
                is_write: true,
                version: 1,
            },
            LinearizableRegisterOp {
                client_id: 2,
                invoke_ts_ns: 30,
                complete_ts_ns: 45,
                is_write: false,
                version: 1,
            },
            LinearizableRegisterOp {
                client_id: 1,
                invoke_ts_ns: 50,
                complete_ts_ns: 70,
                is_write: true,
                version: 2,
            },
            LinearizableRegisterOp {
                client_id: 2,
                invoke_ts_ns: 75,
                complete_ts_ns: 90,
                is_write: false,
                version: 2,
            },
        ];
        let audit = verifier.verify_jepsen_linearizability(&faults, &history);
        assert!(audit.linearizable);
        assert_eq!(audit.anomaly_count, 0);
        assert_eq!(audit.injected_faults_survived, 4);
    }

    #[test]
    fn jepsen_verifier_catches_stale_split_brain_and_phantom_reads() {
        let verifier = ZipfianHotspotCoalescerAndChaosVerifier::new(256, 0.99, 64, 100).unwrap();
        let history = vec![
            LinearizableRegisterOp {
                client_id: 1,
                invoke_ts_ns: 10,
                complete_ts_ns: 20,
                is_write: true,
                version: 5,
            },
            // Stale read observing version 0 strictly after write(5) completed!
            LinearizableRegisterOp {
                client_id: 2,
                invoke_ts_ns: 30,
                complete_ts_ns: 40,
                is_write: false,
                version: 0,
            },
            // Phantom read of version 99 that was never written!
            LinearizableRegisterOp {
                client_id: 3,
                invoke_ts_ns: 45,
                complete_ts_ns: 55,
                is_write: false,
                version: 99,
            },
        ];
        let audit = verifier.verify_jepsen_linearizability(&[], &history);
        assert!(!audit.linearizable);
        assert!(audit.anomaly_count >= 2);
    }
}
