// SPDX-License-Identifier: MIT OR Apache-2.0
//! 3GPP 5G Standalone (`5G SA`) Service-Based Architecture (`SBA`) Network Slicing,
//! `NAS-5GS` `COUNT` Anti-Replay / `SUCI` Privacy Guard, and GSMA Open Gateway `CAMARA QoD`.
//!
//! Pure-Rust deterministic primitives with zero external dependencies and zero panics (`AUD-07`):
//! - [`SbaNrfSliceAdmissionEngine`]: 3GPP TS 23.501 / TS 29.510 `S-NSSAI` (`SST` + 24-bit `SD`)
//!   PDU session & GBR bandwidth admission control with TS 33.501 OAuth 2.0 NF scope validation.
//! - [`Nas5gsCountSecurityEngine`]: 3GPP TS 24.501 / TS 33.501 24-bit `NAS COUNT` anti-replay,
//!   constant-time 32-bit `5G-IA2` MAC verification, and `SUCI` (`suci-0-...`) concealment guard
//!   blocking cleartext `IMSI` privacy leaks.
//! - [`CamaraQodSessionManager`]: GSMA Open Gateway `CAMARA Quality-on-Demand v1.0` session
//!   lifecycle state machine (`REQUESTED -> AVAILABLE -> TERMINATED`).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Maximum 24-bit Slice Differentiator (`SD`) value per 3GPP TS 23.003 (`0xFFFFFF` = no SD).
pub const MAX_3GPP_SLICE_DIFFERENTIATOR: u32 = 0x00FF_FFFE;
/// Maximum 24-bit 5G NAS uplink/downlink `COUNT` (`16-bit OVERFLOW || 8-bit SQN`).
pub const MAX_NAS_5GS_COUNT_24BIT: u32 = 0x00FF_FFFF;

/// Domain errors emitted by the 5G SA SBA Slicing, NAS-5GS Security, and CAMARA QoD engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Telco5gSaSliceError {
    InvalidSstValue(u8),
    InvalidSliceDifferentiator(u32),
    InvalidSliceCapacity,
    UnknownNetworkSlice(String),
    MissingNfOauthScope {
        required: String,
    },
    Unsupported5QiValue(u8),
    SlicePduSessionQuotaExceeded {
        slice_urn: String,
        max_sessions: u32,
    },
    SliceGbrBandwidthExceeded {
        slice_urn: String,
        requested_kbps: u64,
        available_kbps: u64,
    },
    InvalidMasterIntegrityKeyLength(usize),
    CleartextSupiImsiForbidden {
        raw_identifier: String,
    },
    NasCountOutOfRange(u32),
    NasCountReplayDetected {
        ue_suci: String,
        received_count: u32,
        last_accepted_count: u32,
    },
    NasMacIntegrityMismatch,
    InvalidCamaraDurationSeconds(u32),
    UnknownCamaraSession(String),
    IllegalCamaraStateTransition {
        from: CamaraQodStatus,
        to: CamaraQodStatus,
    },
}

impl fmt::Display for Telco5gSaSliceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSstValue(sst) => {
                write!(f, "3GPP S-NSSAI SST `{sst}` must be in standardized/operator range 1..=254")
            }
            Self::InvalidSliceDifferentiator(sd) => {
                write!(f, "3GPP S-NSSAI 24-bit SD `{sd:#x}` exceeds 0x00FFFFFE")
            }
            Self::InvalidSliceCapacity => {
                write!(f, "5G slice capacity limits (max_pdu_sessions, max_gbr_kbps) must be > 0")
            }
            Self::UnknownNetworkSlice(urn) => {
                write!(f, "3GPP S-NSSAI network slice `{urn}` is not registered in NRF")
            }
            Self::MissingNfOauthScope { required } => {
                write!(f, "3GPP TS 33.501 NF OAuth2 CCA access token missing scope `{required}`")
            }
            Self::Unsupported5QiValue(qi) => {
                write!(f, "3GPP TS 23.501 5QI `{qi}` is not a valid standardized QoS identifier")
            }
            Self::SlicePduSessionQuotaExceeded {
                slice_urn,
                max_sessions,
            } => write!(
                f,
                "network slice `{slice_urn}` exhausted max PDU session quota ({max_sessions})"
            ),
            Self::SliceGbrBandwidthExceeded {
                slice_urn,
                requested_kbps,
                available_kbps,
            } => write!(
                f,
                "network slice `{slice_urn}` GBR admission denied: requested {requested_kbps} kbps > available {available_kbps} kbps"
            ),
            Self::InvalidMasterIntegrityKeyLength(len) => {
                write!(f, "5G K_NASint key must be at least 16 bytes (got {len})")
            }
            Self::CleartextSupiImsiForbidden { raw_identifier } => write!(
                f,
                "3GPP TS 33.501 privacy violation: cleartext SUPI/IMSI `{raw_identifier}` rejected; SUCI (`suci-0-...`) required"
            ),
            Self::NasCountOutOfRange(c) => {
                write!(f, "5G NAS 24-bit COUNT `{c:#x}` exceeds 0x00FFFFFF")
            }
            Self::NasCountReplayDetected {
                ue_suci,
                received_count,
                last_accepted_count,
            } => write!(
                f,
                "5G NAS replay blocked for `{ue_suci}`: received COUNT {received_count} <= watermark {last_accepted_count}"
            ),
            Self::NasMacIntegrityMismatch => {
                write!(f, "3GPP NAS-5GS 32-bit 5G-IA2 MAC verification failed")
            }
            Self::InvalidCamaraDurationSeconds(sec) => {
                write!(f, "CAMARA QoD duration `{sec}s` must be within 60..=86400 seconds")
            }
            Self::UnknownCamaraSession(id) => {
                write!(f, "CAMARA QoD session `{id}` not found")
            }
            Self::IllegalCamaraStateTransition { from, to } => {
                write!(f, "illegal CAMARA QoD transition from {from:?} to {to:?}")
            }
        }
    }
}

impl Error for Telco5gSaSliceError {}

/// 3GPP TS 23.501 Single Network Slice Selection Assistance Information (`S-NSSAI`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SnssaiSliceId {
    /// Slice/Service Type (`1 = eMBB`, `2 = URLLC`, `3 = MIoT`, `4 = V2X`).
    pub sst: u8,
    /// Optional 24-bit Slice Differentiator (`0x000000..=0xFFFFFE`).
    pub sd: Option<u32>,
}

impl SnssaiSliceId {
    pub fn new(sst: u8, sd: Option<u32>) -> Result<Self, Telco5gSaSliceError> {
        if sst == 0 || sst == u8::MAX {
            return Err(Telco5gSaSliceError::InvalidSstValue(sst));
        }
        if let Some(val) = sd {
            if val > MAX_3GPP_SLICE_DIFFERENTIATOR {
                return Err(Telco5gSaSliceError::InvalidSliceDifferentiator(val));
            }
        }
        Ok(Self { sst, sd })
    }

    /// Renders canonical 3GPP TS 29.571 S-NSSAI string (`"<sst>-<6hex>"` or `"<sst>"`).
    pub fn render_3gpp_urn(&self) -> String {
        match self.sd {
            Some(sd) => format!("{}-{:06X}", self.sst, sd),
            None => self.sst.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
struct SliceQuotaState {
    max_pdu_sessions: u32,
    active_pdu_sessions: u32,
    max_gbr_kbps: u64,
    allocated_gbr_kbps: u64,
}

/// 3GPP TS 29.510 / TS 23.501 SBA NRF & SMF Network Slice Admission Controller.
#[derive(Debug, Clone, Default)]
pub struct SbaNrfSliceAdmissionEngine {
    slices: BTreeMap<String, SliceQuotaState>,
}

impl SbaNrfSliceAdmissionEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_slice(
        &mut self,
        snssai: SnssaiSliceId,
        max_pdu_sessions: u32,
        max_gbr_kbps: u64,
    ) -> Result<String, Telco5gSaSliceError> {
        if max_pdu_sessions == 0 || max_gbr_kbps == 0 {
            return Err(Telco5gSaSliceError::InvalidSliceCapacity);
        }
        let urn = snssai.render_3gpp_urn();
        self.slices.insert(
            urn.clone(),
            SliceQuotaState {
                max_pdu_sessions,
                active_pdu_sessions: 0,
                max_gbr_kbps,
                allocated_gbr_kbps: 0,
            },
        );
        Ok(urn)
    }

    /// Validates NF OAuth 2.0 CCA scopes (`nsmf-pdusession`), standardized `5QI`, and GBR quotas.
    pub fn admit_pdu_session(
        &mut self,
        snssai: SnssaiSliceId,
        nf_oauth_scopes: &BTreeSet<String>,
        five_qi: u8,
        requested_gbr_kbps: u64,
    ) -> Result<u64, Telco5gSaSliceError> {
        if !nf_oauth_scopes.contains("nsmf-pdusession") {
            return Err(Telco5gSaSliceError::MissingNfOauthScope {
                required: "nsmf-pdusession".to_owned(),
            });
        }
        let valid_5qi = (1..=9).contains(&five_qi)
            || (65..=70).contains(&five_qi)
            || (79..=85).contains(&five_qi);
        if !valid_5qi {
            return Err(Telco5gSaSliceError::Unsupported5QiValue(five_qi));
        }

        let urn = snssai.render_3gpp_urn();
        let state = self
            .slices
            .get_mut(&urn)
            .ok_or_else(|| Telco5gSaSliceError::UnknownNetworkSlice(urn.clone()))?;
        if state.active_pdu_sessions >= state.max_pdu_sessions {
            return Err(Telco5gSaSliceError::SlicePduSessionQuotaExceeded {
                slice_urn: urn,
                max_sessions: state.max_pdu_sessions,
            });
        }
        let available_kbps = state.max_gbr_kbps.saturating_sub(state.allocated_gbr_kbps);
        if requested_gbr_kbps > available_kbps {
            return Err(Telco5gSaSliceError::SliceGbrBandwidthExceeded {
                slice_urn: urn,
                requested_kbps: requested_gbr_kbps,
                available_kbps,
            });
        }
        state.active_pdu_sessions += 1;
        state.allocated_gbr_kbps += requested_gbr_kbps;
        Ok(state.max_gbr_kbps - state.allocated_gbr_kbps)
    }
}

/// 3GPP TS 24.501 / TS 33.501 `NAS-5GS` Security `COUNT` Anti-Replay & `SUCI` Privacy Verifier.
#[derive(Debug, Clone)]
pub struct Nas5gsCountSecurityEngine {
    k_nas_int: Vec<u8>,
    uplink_watermarks: BTreeMap<String, u32>,
}

impl Nas5gsCountSecurityEngine {
    pub fn new(k_nas_int: &[u8]) -> Result<Self, Telco5gSaSliceError> {
        if k_nas_int.len() < 16 {
            return Err(Telco5gSaSliceError::InvalidMasterIntegrityKeyLength(
                k_nas_int.len(),
            ));
        }
        Ok(Self {
            k_nas_int: k_nas_int.to_vec(),
            uplink_watermarks: BTreeMap::new(),
        })
    }

    /// Computes deterministic 32-bit `NAS-MAC` (`5G-IA2` equivalent over `COUNT || BEARER || DIR || MSG`).
    pub fn compute_nas_mac32(
        &self,
        nas_count_24bit: u32,
        bearer_id_5bit: u8,
        uplink_direction: bool,
        nas_pdu: &[u8],
    ) -> Result<[u8; 4], Telco5gSaSliceError> {
        if nas_count_24bit > MAX_NAS_5GS_COUNT_24BIT {
            return Err(Telco5gSaSliceError::NasCountOutOfRange(nas_count_24bit));
        }
        let mut msg = Vec::with_capacity(6 + nas_pdu.len());
        msg.extend_from_slice(&nas_count_24bit.to_be_bytes());
        msg.push(bearer_id_5bit & 0x1F);
        msg.push(u8::from(uplink_direction));
        msg.extend_from_slice(nas_pdu);
        let full = hmac_sha256_local(&self.k_nas_int, &msg);
        Ok([full[0], full[1], full[2], full[3]])
    }

    /// Verifies `SUCI` (`suci-0-...`) privacy concealment, `NAS-MAC`, and strictly monotonic `COUNT`.
    pub fn verify_uplink_nas_pdu(
        &mut self,
        ue_identifier: &str,
        nas_count_24bit: u32,
        bearer_id_5bit: u8,
        nas_pdu: &[u8],
        received_mac32: [u8; 4],
    ) -> Result<u32, Telco5gSaSliceError> {
        let trimmed = ue_identifier.trim();
        if !trimmed.starts_with("suci-0-") || trimmed.len() < 16 {
            return Err(Telco5gSaSliceError::CleartextSupiImsiForbidden {
                raw_identifier: trimmed.to_owned(),
            });
        }
        let expected_mac =
            self.compute_nas_mac32(nas_count_24bit, bearer_id_5bit, true, nas_pdu)?;
        let diff = (expected_mac[0] ^ received_mac32[0])
            | (expected_mac[1] ^ received_mac32[1])
            | (expected_mac[2] ^ received_mac32[2])
            | (expected_mac[3] ^ received_mac32[3]);
        if diff != 0 {
            return Err(Telco5gSaSliceError::NasMacIntegrityMismatch);
        }

        if let Some(&last_count) = self.uplink_watermarks.get(trimmed) {
            if nas_count_24bit <= last_count {
                return Err(Telco5gSaSliceError::NasCountReplayDetected {
                    ue_suci: trimmed.to_owned(),
                    received_count: nas_count_24bit,
                    last_accepted_count: last_count,
                });
            }
        }
        self.uplink_watermarks
            .insert(trimmed.to_owned(), nas_count_24bit);
        Ok(nas_count_24bit)
    }
}

/// GSMA Open Gateway `CAMARA QoD` QoS Profile tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CamaraQosProfile {
    /// Ultra-low latency interactive (`<= 10 ms` PDB, e.g., cloud XR / tele-surgery).
    QosE,
    /// Low latency real-time (`<= 30 ms` PDB).
    QosS,
    /// Medium throughput streaming (`<= 50 ms` PDB).
    QosM,
    /// Large bandwidth uplink broadcast (`<= 100 ms` PDB).
    QosL,
}

/// Lifecycle state of a CAMARA Quality-on-Demand session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CamaraQodStatus {
    Requested,
    Available,
    Terminated,
}

/// GSMA Open Gateway `CAMARA Quality-on-Demand v1.0` Session State Machine.
#[derive(Debug, Clone, Default)]
pub struct CamaraQodSessionManager {
    sessions: BTreeMap<String, (CamaraQosProfile, u32, CamaraQodStatus)>,
}

impl CamaraQodSessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_session(
        &mut self,
        session_id: &str,
        profile: CamaraQosProfile,
        duration_seconds: u32,
    ) -> Result<CamaraQodStatus, Telco5gSaSliceError> {
        if !(60..=86_400).contains(&duration_seconds) {
            return Err(Telco5gSaSliceError::InvalidCamaraDurationSeconds(
                duration_seconds,
            ));
        }
        self.sessions.insert(
            session_id.trim().to_owned(),
            (profile, duration_seconds, CamaraQodStatus::Requested),
        );
        Ok(CamaraQodStatus::Requested)
    }

    pub fn transition_session(
        &mut self,
        session_id: &str,
        next: CamaraQodStatus,
    ) -> Result<CamaraQodStatus, Telco5gSaSliceError> {
        let entry = self
            .sessions
            .get_mut(session_id.trim())
            .ok_or_else(|| Telco5gSaSliceError::UnknownCamaraSession(session_id.to_owned()))?;
        let current = entry.2;
        let legal = matches!(
            (current, next),
            (CamaraQodStatus::Requested, CamaraQodStatus::Available)
                | (CamaraQodStatus::Requested, CamaraQodStatus::Terminated)
                | (CamaraQodStatus::Available, CamaraQodStatus::Terminated)
        );
        if !legal {
            return Err(Telco5gSaSliceError::IllegalCamaraStateTransition {
                from: current,
                to: next,
            });
        }
        entry.2 = next;
        Ok(next)
    }
}

fn sha256_local(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256_local(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block_key = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256_local(key);
        block_key[..32].copy_from_slice(&hashed);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= block_key[i];
        opad[i] ^= block_key[i];
    }
    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(message);
    let inner_hash = sha256_local(&inner);
    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256_local(&outer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_3gpp_snssai_slice_gbr_quotas_and_nf_oauth2_scopes() {
        let urllc = SnssaiSliceId::new(2, Some(0x010203)).expect("valid URLLC S-NSSAI");
        assert_eq!(urllc.render_3gpp_urn(), "2-010203");
        assert!(SnssaiSliceId::new(2, Some(0x01FF_FFFF)).is_err());

        let mut nrf = SbaNrfSliceAdmissionEngine::new();
        nrf.register_slice(urllc, 2, 100_000)
            .expect("register URLLC");

        let empty_scopes = BTreeSet::new();
        assert!(matches!(
            nrf.admit_pdu_session(urllc, &empty_scopes, 82, 20_000),
            Err(Telco5gSaSliceError::MissingNfOauthScope { .. })
        ));

        let mut scopes = BTreeSet::new();
        scopes.insert("nsmf-pdusession".to_owned());
        let rem = nrf
            .admit_pdu_session(urllc, &scopes, 82, 60_000)
            .expect("first URLLC PDU session");
        assert_eq!(rem, 40_000);

        // Requesting 50 Mbps when only 40 Mbps remains must be rejected!
        assert!(matches!(
            nrf.admit_pdu_session(urllc, &scopes, 82, 50_000),
            Err(Telco5gSaSliceError::SliceGbrBandwidthExceeded { .. })
        ));
    }

    #[test]
    fn blocks_cleartext_imsi_and_nas_5gs_count_replay_attacks() {
        let mut nas =
            Nas5gsCountSecurityEngine::new(b"0123456789abcdef_5g_ia2_key!").expect("valid key");
        let pdu = b"\x7E\x00\x41\x79\x00\x0D";
        let mac1 = nas
            .compute_nas_mac32(100, 1, true, pdu)
            .expect("MAC for COUNT=100");

        // Cleartext IMSI must be blocked (TS 33.501 SUPI concealment requirement)!
        assert!(matches!(
            nas.verify_uplink_nas_pdu("imsi-214070123456789", 100, 1, pdu, mac1),
            Err(Telco5gSaSliceError::CleartextSupiImsiForbidden { .. })
        ));

        let suci = "suci-0-214-07-0001-1-0-8899aabbccdd";
        assert_eq!(
            nas.verify_uplink_nas_pdu(suci, 100, 1, pdu, mac1)
                .expect("valid SUCI + NAS COUNT=100"),
            100
        );
        // Replaying COUNT=100 must fail!
        assert!(matches!(
            nas.verify_uplink_nas_pdu(suci, 100, 1, pdu, mac1),
            Err(Telco5gSaSliceError::NasCountReplayDetected { .. })
        ));
    }

    #[test]
    fn transitions_camara_qod_session_deterministically_and_blocks_reopen() {
        let mut qod = CamaraQodSessionManager::new();
        assert!(qod
            .create_session("qod-short", CamaraQosProfile::QosE, 10)
            .is_err());

        assert_eq!(
            qod.create_session("qod-xr-01", CamaraQosProfile::QosE, 1_800)
                .expect("create QoD"),
            CamaraQodStatus::Requested
        );
        assert_eq!(
            qod.transition_session("qod-xr-01", CamaraQodStatus::Available)
                .expect("activate QoD"),
            CamaraQodStatus::Available
        );
        assert_eq!(
            qod.transition_session("qod-xr-01", CamaraQodStatus::Terminated)
                .expect("terminate QoD"),
            CamaraQodStatus::Terminated
        );
        assert!(matches!(
            qod.transition_session("qod-xr-01", CamaraQodStatus::Available),
            Err(Telco5gSaSliceError::IllegalCamaraStateTransition { .. })
        ));
    }
}
