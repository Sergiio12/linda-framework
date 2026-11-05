//! Datacenter RDMA `RoCEv2` (`IBTA Annex A17` Queue Pair / `R_Key` Protection Domain),
//! `NVMe-oF/TCP` (`TP8000` Capsule PDU + `CRC-32C`), and `CXL 3.0` Tiered Memory Pool Planner.
//!
//! Surpasses `Apache Crail`, `DiSNI / jVerbs`, and JVM off-heap arenas with zero-GC RDMA
//! memory-region bounds enforcement, Castagnoli-verified NVMe/TCP capsules, and deterministic
//! `Local DDR5 Tier-0` / `CXL Fabric HDM-DB Tier-1` hot-cold page promotion/demotion.

use std::collections::BTreeMap;
use std::fmt;

/// Official IANA UDP destination port for IBTA `RoCEv2` (`4791`).
pub const ROCEV2_UDP_PORT: u16 = 4_791;
/// Official IANA TCP discovery/IO port for `NVMe-oF/TCP` (`4420`).
pub const NVMEOF_TCP_DEFAULT_PORT: u16 = 4_420;
/// 24-bit Packet Sequence Number (`PSN`) bitmask in IBTA Base Transport Header (`0x00FF_FFFF`).
pub const ROCEV2_PSN_MASK: u32 = 0x00FF_FFFF;
/// `NVMe-oF/TCP` `CapsuleCmd` PDU type (`0x04`) carrying a 64-byte NVMe Submission Queue Entry.
pub const NVMEOF_PDU_TYPE_CAPSULE_CMD: u8 = 0x04;
/// `NVMe-oF/TCP` Header Digest + Data Digest flags (`HDGSTF = 0x01 | DDGSTF = 0x02`).
pub const NVMEOF_FLAGS_HDGST_DDGST: u8 = 0x03;

/// Access permission bitmask for RDMA Protection Domain Memory Regions.
pub const RDMA_ACCESS_LOCAL_WRITE: u8 = 0x01;
pub const RDMA_ACCESS_REMOTE_READ: u8 = 0x02;
pub const RDMA_ACCESS_REMOTE_WRITE: u8 = 0x04;
pub const RDMA_ACCESS_REMOTE_ATOMIC: u8 = 0x08;

/// Domain error returned by the RoCEv2, NVMe-oF/TCP, and CXL 3.0 engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RdmaNvmeofCxlError {
    IllegalQpTransition { from: RoceQpState, to: RoceQpState },
    QpNotReadyForTraffic(RoceQpState),
    OutOfOrderRocePsn { expected_psn: u32, actual_psn: u32 },
    UnknownRdmaRemoteKey(u32),
    RdmaPermissionDenied { rkey: u32, required_flag: u8 },
    RdmaBoundsViolation { rkey: u32, addr: u64, len: u64 },
    TruncatedNvmeofPdu { actual: usize, minimum: usize },
    InvalidNvmeofHeaderDigest { expected: u32, actual: u32 },
    InvalidNvmeofDataDigest { expected: u32, actual: u32 },
    ZeroCxlTierCapacity,
}

impl fmt::Display for RdmaNvmeofCxlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IllegalQpTransition { from, to } => {
                write!(f, "illegal RoCEv2 Queue Pair transition `{from:?}` -> `{to:?}`")
            }
            Self::QpNotReadyForTraffic(st) => {
                write!(f, "RoCEv2 Queue Pair in state `{st:?}` cannot process RDMA ops")
            }
            Self::OutOfOrderRocePsn {
                expected_psn,
                actual_psn,
            } => write!(
                f,
                "out-of-order RoCEv2 24-bit PSN: expected `0x{expected_psn:06X}`, got `0x{actual_psn:06X}`"
            ),
            Self::UnknownRdmaRemoteKey(rkey) => {
                write!(f, "unknown RDMA Memory Region R_Key `0x{rkey:08X}`")
            }
            Self::RdmaPermissionDenied {
                rkey,
                required_flag,
            } => write!(
                f,
                "RDMA R_Key `0x{rkey:08X}` lacks access flag `0x{required_flag:02X}`"
            ),
            Self::RdmaBoundsViolation { rkey, addr, len } => write!(
                f,
                "RDMA out-of-bounds DMA access on R_Key `0x{rkey:08X}` at `0x{addr:X} + {len}`"
            ),
            Self::TruncatedNvmeofPdu { actual, minimum } => write!(
                f,
                "truncated NVMe-oF/TCP PDU: got {actual} bytes, expected >= {minimum}"
            ),
            Self::InvalidNvmeofHeaderDigest { expected, actual } => write!(
                f,
                "NVMe-oF/TCP Header CRC-32C mismatch: expected `0x{expected:08X}`, got `0x{actual:08X}`"
            ),
            Self::InvalidNvmeofDataDigest { expected, actual } => write!(
                f,
                "NVMe-oF/TCP Data CRC-32C mismatch: expected `0x{expected:08X}`, got `0x{actual:08X}`"
            ),
            Self::ZeroCxlTierCapacity => write!(f, "CXL Tier-0 hot page capacity must be >= 1"),
        }
    }
}

impl std::error::Error for RdmaNvmeofCxlError {}

/// IBTA Queue Pair (`QP`) operational states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoceQpState {
    Reset,
    Init,
    ReadyToReceive,
    ReadyToSend,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RegisteredMemoryRegion {
    base_va: u64,
    length_bytes: u64,
    access_flags: u8,
}

/// IBTA `RoCEv2` Queue Pair (`QP`) state machine + Protection Domain (`PD`) `R_Key` validator.
#[derive(Debug, Clone)]
pub struct RoceV2QueuePairEngine {
    qp_num: u32,
    state: RoceQpState,
    expected_rx_psn: u32,
    next_tx_psn: u32,
    memory_regions: BTreeMap<u32, RegisteredMemoryRegion>,
}

impl RoceV2QueuePairEngine {
    #[must_use]
    pub fn new(qp_num: u32, initial_psn: u32) -> Self {
        Self {
            qp_num,
            state: RoceQpState::Reset,
            expected_rx_psn: initial_psn & ROCEV2_PSN_MASK,
            next_tx_psn: initial_psn & ROCEV2_PSN_MASK,
            memory_regions: BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn qp_num(&self) -> u32 {
        self.qp_num
    }

    #[must_use]
    pub const fn state(&self) -> RoceQpState {
        self.state
    }

    /// Transitions the Queue Pair strictly along `Reset -> Init -> ReadyToReceive -> ReadyToSend`.
    pub fn transition_state(
        &mut self,
        next: RoceQpState,
    ) -> Result<RoceQpState, RdmaNvmeofCxlError> {
        let valid = matches!(
            (self.state, next),
            (RoceQpState::Reset, RoceQpState::Init)
                | (RoceQpState::Init, RoceQpState::ReadyToReceive)
                | (RoceQpState::ReadyToReceive, RoceQpState::ReadyToSend)
                | (_, RoceQpState::Error)
                | (RoceQpState::Error, RoceQpState::Reset)
        );
        if !valid {
            return Err(RdmaNvmeofCxlError::IllegalQpTransition {
                from: self.state,
                to: next,
            });
        }
        self.state = next;
        Ok(self.state)
    }

    /// Registers a pinned virtual memory region under `rkey` within the Protection Domain.
    pub fn register_memory_region(
        &mut self,
        rkey: u32,
        base_va: u64,
        length_bytes: u64,
        access_flags: u8,
    ) {
        self.memory_regions.insert(
            rkey,
            RegisteredMemoryRegion {
                base_va,
                length_bytes,
                access_flags,
            },
        );
    }

    /// Validates an incoming one-sided `RDMA WRITE` or `RDMA READ` packet (`PSN` + `R_Key` + bounds).
    pub fn validate_inbound_rdma_op(
        &mut self,
        packet_psn: u32,
        rkey: u32,
        remote_va: u64,
        transfer_len: u64,
        required_flag: u8,
    ) -> Result<u32, RdmaNvmeofCxlError> {
        if !matches!(
            self.state,
            RoceQpState::ReadyToReceive | RoceQpState::ReadyToSend
        ) {
            return Err(RdmaNvmeofCxlError::QpNotReadyForTraffic(self.state));
        }
        let masked_psn = packet_psn & ROCEV2_PSN_MASK;
        if masked_psn != self.expected_rx_psn {
            return Err(RdmaNvmeofCxlError::OutOfOrderRocePsn {
                expected_psn: self.expected_rx_psn,
                actual_psn: masked_psn,
            });
        }
        let mr = self
            .memory_regions
            .get(&rkey)
            .ok_or(RdmaNvmeofCxlError::UnknownRdmaRemoteKey(rkey))?;
        if (mr.access_flags & required_flag) == 0 {
            return Err(RdmaNvmeofCxlError::RdmaPermissionDenied {
                rkey,
                required_flag,
            });
        }
        let end_va =
            remote_va
                .checked_add(transfer_len)
                .ok_or(RdmaNvmeofCxlError::RdmaBoundsViolation {
                    rkey,
                    addr: remote_va,
                    len: transfer_len,
                })?;
        let mr_end = mr.base_va.saturating_add(mr.length_bytes);
        if remote_va < mr.base_va || end_va > mr_end {
            return Err(RdmaNvmeofCxlError::RdmaBoundsViolation {
                rkey,
                addr: remote_va,
                len: transfer_len,
            });
        }
        self.expected_rx_psn = (self.expected_rx_psn + 1) & ROCEV2_PSN_MASK;
        self.next_tx_psn = (self.next_tx_psn + 1) & ROCEV2_PSN_MASK;
        Ok(self.expected_rx_psn)
    }
}

/// Decoded `NVMe-oF/TCP` `CapsuleCmd` (`TP8000`) frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedNvmeofCapsuleCmd {
    pub command_id: u16,
    pub nvme_opcode: u8,
    pub nsid: u32,
    pub inline_data: Vec<u8>,
}

/// `NVMe-oF/TCP` (`TP8000`) `CapsuleCmd` framer with Castagnoli `CRC-32C` Header & Data digests.
#[derive(Debug, Clone, Copy, Default)]
pub struct NvmeOverFabricsTcpFramer;

impl NvmeOverFabricsTcpFramer {
    /// Encodes an `8 B` Common Header + `64 B` NVMe SQE + `4 B` `HDGST` (`CRC-32C`) + Inline Data + `4 B` `DDGST`.
    #[must_use]
    pub fn encode_capsule_cmd(
        nvme_opcode: u8,
        command_id: u16,
        nsid: u32,
        inline_data: &[u8],
    ) -> Vec<u8> {
        let hlen: u8 = 72; // 8B Common Header + 64B NVMe Submission Queue Entry
        let pdo: u8 = 76; // 72B header + 4B HDGST
        let plen: u32 = 76 + (inline_data.len() as u32) + 4;
        let mut wire = Vec::with_capacity(plen as usize);

        // 8-byte NVMe/TCP Common Header
        wire.push(NVMEOF_PDU_TYPE_CAPSULE_CMD);
        wire.push(NVMEOF_FLAGS_HDGST_DDGST);
        wire.push(hlen);
        wire.push(pdo);
        wire.extend_from_slice(&plen.to_le_bytes());

        // 64-byte NVMe Submission Queue Entry (SQE)
        let mut sqe = [0u8; 64];
        sqe[0] = nvme_opcode;
        sqe[2..4].copy_from_slice(&command_id.to_le_bytes());
        sqe[4..8].copy_from_slice(&nsid.to_le_bytes());
        wire.extend_from_slice(&sqe);

        // 4-byte Header Digest (CRC-32C over bytes 0..72)
        let hdgst = crc32c_castagnoli(&wire[0..72]);
        wire.extend_from_slice(&hdgst.to_le_bytes());

        // Inline data + 4-byte Data Digest (CRC-32C)
        wire.extend_from_slice(inline_data);
        let ddgst = crc32c_castagnoli(inline_data);
        wire.extend_from_slice(&ddgst.to_le_bytes());
        wire
    }

    /// Verifies both Header and Data `CRC-32C` digests and extracts the `NVMe-oF/TCP` `CapsuleCmd`.
    pub fn decode_capsule_cmd(wire: &[u8]) -> Result<DecodedNvmeofCapsuleCmd, RdmaNvmeofCxlError> {
        if wire.len() < 80 {
            return Err(RdmaNvmeofCxlError::TruncatedNvmeofPdu {
                actual: wire.len(),
                minimum: 80,
            });
        }
        let plen = u32::from_le_bytes([wire[4], wire[5], wire[6], wire[7]]) as usize;
        if wire.len() < plen || plen < 80 {
            return Err(RdmaNvmeofCxlError::TruncatedNvmeofPdu {
                actual: wire.len(),
                minimum: plen.max(80),
            });
        }
        let expected_hdgst = crc32c_castagnoli(&wire[0..72]);
        let actual_hdgst = u32::from_le_bytes([wire[72], wire[73], wire[74], wire[75]]);
        if expected_hdgst != actual_hdgst {
            return Err(RdmaNvmeofCxlError::InvalidNvmeofHeaderDigest {
                expected: expected_hdgst,
                actual: actual_hdgst,
            });
        }
        let data_end = plen - 4;
        let inline_data = &wire[76..data_end];
        let expected_ddgst = crc32c_castagnoli(inline_data);
        let actual_ddgst = u32::from_le_bytes([
            wire[data_end],
            wire[data_end + 1],
            wire[data_end + 2],
            wire[data_end + 3],
        ]);
        if expected_ddgst != actual_ddgst {
            return Err(RdmaNvmeofCxlError::InvalidNvmeofDataDigest {
                expected: expected_ddgst,
                actual: actual_ddgst,
            });
        }
        let sqe = &wire[8..72];
        let nvme_opcode = sqe[0];
        let command_id = u16::from_le_bytes([sqe[2], sqe[3]]);
        let nsid = u32::from_le_bytes([sqe[4], sqe[5], sqe[6], sqe[7]]);
        Ok(DecodedNvmeofCapsuleCmd {
            command_id,
            nvme_opcode,
            nsid,
            inline_data: inline_data.to_vec(),
        })
    }
}

/// Memory placement tier in a `CXL 3.0` Host-Managed Device Memory (`HDM-DB`) topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CxlMemoryTier {
    LocalDdr5Tier0,
    CxlFabricPoolTier1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CxlPageMeta {
    tier: CxlMemoryTier,
    epoch_hits: u32,
}

/// `CXL 3.0` Type-3 Memory Expander hot/cold page promotion & demotion governor.
#[derive(Debug, Clone)]
pub struct Cxl3TieredMemoryPlanner {
    tier0_hot_page_budget: usize,
    promote_hit_threshold: u32,
    pages: BTreeMap<u64, CxlPageMeta>,
}

impl Cxl3TieredMemoryPlanner {
    pub fn new(
        tier0_hot_page_budget: usize,
        promote_hit_threshold: u32,
    ) -> Result<Self, RdmaNvmeofCxlError> {
        if tier0_hot_page_budget == 0 {
            return Err(RdmaNvmeofCxlError::ZeroCxlTierCapacity);
        }
        Ok(Self {
            tier0_hot_page_budget,
            promote_hit_threshold: promote_hit_threshold.max(1),
            pages: BTreeMap::new(),
        })
    }

    /// Records a hardware PMU/PEBS memory access to `page_id` and returns its current tier.
    pub fn record_page_access(&mut self, page_id: u64) -> CxlMemoryTier {
        let tier0_count = self
            .pages
            .values()
            .filter(|m| m.tier == CxlMemoryTier::LocalDdr5Tier0)
            .count();
        let entry = self.pages.entry(page_id).or_insert_with(|| CxlPageMeta {
            tier: if tier0_count < self.tier0_hot_page_budget {
                CxlMemoryTier::LocalDdr5Tier0
            } else {
                CxlMemoryTier::CxlFabricPoolTier1
            },
            epoch_hits: 0,
        });
        entry.epoch_hits = entry.epoch_hits.saturating_add(1);
        entry.tier
    }

    /// Rebalances pages at the end of an access epoch: promotes hot `CXL Tier-1` pages above
    /// `promote_hit_threshold` while demoting the coldest `DDR5 Tier-0` pages to respect capacity,
    /// then halves all counters (`epoch_hits >>= 1`). Returns `(promoted_count, demoted_count)`.
    pub fn rebalance_epoch(&mut self) -> (usize, usize) {
        let mut promoted = 0usize;
        let mut demoted = 0usize;

        let hot_cxl_candidates: Vec<(u64, u32)> = self
            .pages
            .iter()
            .filter(|(_, m)| {
                m.tier == CxlMemoryTier::CxlFabricPoolTier1
                    && m.epoch_hits >= self.promote_hit_threshold
            })
            .map(|(&pid, m)| (pid, m.epoch_hits))
            .collect();

        for (cand_pid, cand_hits) in hot_cxl_candidates {
            let tier0_count = self
                .pages
                .values()
                .filter(|m| m.tier == CxlMemoryTier::LocalDdr5Tier0)
                .count();
            if tier0_count >= self.tier0_hot_page_budget {
                // Find coldest Tier-0 page strictly colder than candidate
                let coldest_t0 = self
                    .pages
                    .iter()
                    .filter(|(_, m)| m.tier == CxlMemoryTier::LocalDdr5Tier0)
                    .min_by_key(|(&pid, m)| (m.epoch_hits, pid))
                    .map(|(&pid, m)| (pid, m.epoch_hits));
                if let Some((victim_pid, victim_hits)) = coldest_t0 {
                    if cand_hits > victim_hits {
                        if let Some(v) = self.pages.get_mut(&victim_pid) {
                            v.tier = CxlMemoryTier::CxlFabricPoolTier1;
                            demoted += 1;
                        }
                        if let Some(c) = self.pages.get_mut(&cand_pid) {
                            c.tier = CxlMemoryTier::LocalDdr5Tier0;
                            promoted += 1;
                        }
                    }
                }
            } else if let Some(c) = self.pages.get_mut(&cand_pid) {
                c.tier = CxlMemoryTier::LocalDdr5Tier0;
                promoted += 1;
            }
        }

        for meta in self.pages.values_mut() {
            meta.epoch_hits >>= 1;
        }
        (promoted, demoted)
    }

    #[must_use]
    pub fn page_tier(&self, page_id: u64) -> Option<CxlMemoryTier> {
        self.pages.get(&page_id).map(|m| m.tier)
    }
}

fn crc32c_castagnoli(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_rocev2_qp_lifecycle_psn_ordering_and_rkey_memory_bounds() {
        let mut qp = RoceV2QueuePairEngine::new(0x104, 0x00FF_FFFE);
        // Cannot jump straight from Reset to ReadyToSend!
        assert!(qp.transition_state(RoceQpState::ReadyToSend).is_err());
        qp.transition_state(RoceQpState::Init).expect("INIT");
        qp.transition_state(RoceQpState::ReadyToReceive)
            .expect("RTR");
        qp.transition_state(RoceQpState::ReadyToSend).expect("RTS");

        qp.register_memory_region(
            0xDEAD_BEEF,
            0x7FFF_0000_0000,
            4_096,
            RDMA_ACCESS_LOCAL_WRITE | RDMA_ACCESS_REMOTE_WRITE,
        );

        // Valid RDMA WRITE #1 (PSN 0xFFFFFE -> 0xFFFFFF) and #2 (PSN 0xFFFFFF -> wraps 24-bit to 0x000000!)
        assert_eq!(
            qp.validate_inbound_rdma_op(
                0x00FF_FFFE,
                0xDEAD_BEEF,
                0x7FFF_0000_0000,
                1_024,
                RDMA_ACCESS_REMOTE_WRITE
            )
            .expect("op1"),
            0x00FF_FFFF
        );
        assert_eq!(
            qp.validate_inbound_rdma_op(
                0x00FF_FFFF,
                0xDEAD_BEEF,
                0x7FFF_0000_0400,
                1_024,
                RDMA_ACCESS_REMOTE_WRITE
            )
            .expect("op2 wrap"),
            0x0000_0000
        );

        // Out-of-bounds RDMA WRITE past 4096B MR rejected!
        assert!(matches!(
            qp.validate_inbound_rdma_op(
                0x0000_0000,
                0xDEAD_BEEF,
                0x7FFF_0000_0C00,
                2_048,
                RDMA_ACCESS_REMOTE_WRITE
            ),
            Err(RdmaNvmeofCxlError::RdmaBoundsViolation { .. })
        ));
    }

    #[test]
    fn frames_nvmeof_tcp_capsule_cmd_and_catches_crc32c_bit_rot() {
        let payload = b"ARROW1_COLUMNAR_PAGE_4K";
        let mut wire = NvmeOverFabricsTcpFramer::encode_capsule_cmd(0x01, 77, 1, payload);
        let decoded = NvmeOverFabricsTcpFramer::decode_capsule_cmd(&wire).expect("decode NVMe/TCP");
        assert_eq!(decoded.nvme_opcode, 0x01);
        assert_eq!(decoded.command_id, 77);
        assert_eq!(decoded.nsid, 1);
        assert_eq!(decoded.inline_data, payload);

        // Flip 1 bit in inline data -> DDGST CRC-32C catches corruption!
        wire[80] ^= 0x01;
        assert!(matches!(
            NvmeOverFabricsTcpFramer::decode_capsule_cmd(&wire),
            Err(RdmaNvmeofCxlError::InvalidNvmeofDataDigest { .. })
        ));
    }

    #[test]
    fn promotes_hot_cxl_tier1_pages_and_demotes_cold_local_ddr5_pages() {
        let mut planner = Cxl3TieredMemoryPlanner::new(2, 4).expect("CXL planner");
        // Pages 10 & 20 fill Local DDR5 Tier-0 (1 hit each); Page 30 lands on CXL Fabric Tier-1
        assert_eq!(
            planner.record_page_access(10),
            CxlMemoryTier::LocalDdr5Tier0
        );
        assert_eq!(
            planner.record_page_access(20),
            CxlMemoryTier::LocalDdr5Tier0
        );
        assert_eq!(
            planner.record_page_access(30),
            CxlMemoryTier::CxlFabricPoolTier1
        );

        // Heat up Page 30 to 5 hits and Page 20 to 3 hits (Page 10 stays cold at 1 hit)
        for _ in 0..4 {
            planner.record_page_access(30);
        }
        for _ in 0..2 {
            planner.record_page_access(20);
        }

        let (promoted, demoted) = planner.rebalance_epoch();
        assert_eq!((promoted, demoted), (1, 1));
        assert_eq!(planner.page_tier(30), Some(CxlMemoryTier::LocalDdr5Tier0));
        assert_eq!(
            planner.page_tier(10),
            Some(CxlMemoryTier::CxlFabricPoolTier1)
        );
    }
}
