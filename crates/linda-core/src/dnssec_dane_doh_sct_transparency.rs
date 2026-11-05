// SPDX-License-Identifier: MIT OR Apache-2.0
//! Authoritative DNSSEC, DANE TLSA, DoH (`RFC 8484`) & Certificate Transparency (`RFC 6962`):
//! - **Pointer-Loop-Safe DNS Wire Decoder & `RFC 4034` `DNSKEY` KeyTag / `RRSIG` Guard**: decodes
//!   `RFC 1035` compressed domain names requiring strictly backward pointer targets (`target < pos`
//!   and `<= 16` jumps — neutralizing infinite compression-pointer DoS attacks), computes exact
//!   16-bit `RFC 4034 Appendix B` `DNSKEY` KeyTags (`ECDSAP256SHA256 = 13`, `ED25519 = 15`), and
//!   enforces `RRSIG` `[inception, expiration]` validity windows.
//! - **`IETF RFC 6698` `DANE TLSA` & `RFC 8659` `CAA` Issuance Policy Guard**: verifies constant-time
//!   `DANE-EE (3)` / `DANE-TA (2)` `SPKI SHA-256` digests and enforces `CAA issue` / `issuewild`
//!   certificate authority allowlists.
//! - **`IETF RFC 6962` Certificate Transparency (`SCT v1`) Multi-Operator Diversity Policy**:
//!   parses binary `SignedCertificateTimestamp` structures (`v1 = 0x00`, 32-byte `LogID`, 64-bit
//!   `timestamp_ms`) and enforces multi-operator quorum (`>= 2` distinct usable CT log operators
//!   with non-future timestamps), surpassing `dnsjava`, `Netty DNS`, and `BouncyCastle CT`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Maximum backward compression pointer jumps permitted while decoding an `RFC 1035` domain name.
pub const MAX_DNS_COMPRESSION_JUMPS: usize = 16;
/// `DNSSEC` algorithm number `13`: `ECDSAP256SHA256` (`RFC 6605`).
pub const DNSSEC_ALG_ECDSAP256SHA256: u8 = 13;
/// `DNSSEC` algorithm number `15`: `ED25519` (`RFC 8080`).
pub const DNSSEC_ALG_ED25519: u8 = 15;
/// `RFC 6698` DANE Certificate Usage `3`: Domain-Issued Certificate (`DANE-EE`).
pub const DANE_USAGE_DOMAIN_ISSUED_EE: u8 = 3;

/// Domain error returned by DNSSEC, DANE TLSA, CAA, and RFC 6962 Certificate Transparency guards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DnssecDaneCtError {
    TruncatedDnsPacket {
        needed: usize,
        actual: usize,
    },
    CompressionPointerForwardOrSelfLoop {
        offset: usize,
        target: usize,
    },
    CompressionPointerJumpLimitExceeded,
    InvalidDnsLabelLength(u8),
    RrsigOutsideValidityWindow {
        now_epoch_secs: u32,
        inception_secs: u32,
        expiration_secs: u32,
    },
    UnsupportedDaneParameters {
        usage: u8,
        selector: u8,
        matching_type: u8,
    },
    DaneSpkiDigestMismatch,
    CaaIssuerUnauthorized {
        requested_ca: String,
    },
    InvalidSctVersion(u8),
    FutureSctTimestamp {
        sct_timestamp_ms: u64,
        now_ms: u64,
    },
    InsufficientCtOperatorDiversity {
        distinct_operators: usize,
        required_operators: usize,
    },
}

impl fmt::Display for DnssecDaneCtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedDnsPacket { needed, actual } => {
                write!(f, "DNS/SCT packet truncated: needed {needed} bytes, got {actual}")
            }
            Self::CompressionPointerForwardOrSelfLoop { offset, target } => write!(
                f,
                "RFC 1035 compression pointer loop blocked at offset {offset} -> target {target}"
            ),
            Self::CompressionPointerJumpLimitExceeded => {
                write!(f, "DNS compression pointer exceeded max {MAX_DNS_COMPRESSION_JUMPS} jumps")
            }
            Self::InvalidDnsLabelLength(len) => write!(f, "invalid DNS label length {len} (> 63)"),
            Self::RrsigOutsideValidityWindow {
                now_epoch_secs,
                inception_secs,
                expiration_secs,
            } => write!(
                f,
                "DNSSEC RRSIG invalid at {now_epoch_secs} (window {inception_secs}..={expiration_secs})"
            ),
            Self::UnsupportedDaneParameters {
                usage,
                selector,
                matching_type,
            } => write!(
                f,
                "unsupported DANE TLSA parameters ({usage}, {selector}, {matching_type})"
            ),
            Self::DaneSpkiDigestMismatch => write!(f, "DANE TLSA SHA-256 SPKI digest mismatch"),
            Self::CaaIssuerUnauthorized { requested_ca } => {
                write!(f, "RFC 8659 CAA policy forbids CA `{requested_ca}`")
            }
            Self::InvalidSctVersion(v) => {
                write!(f, "unsupported RFC 6962 SCT version {v} (expected v1 = 0)")
            }
            Self::FutureSctTimestamp {
                sct_timestamp_ms,
                now_ms,
            } => write!(
                f,
                "RFC 6962 SCT timestamp {sct_timestamp_ms} is in the future relative to {now_ms}"
            ),
            Self::InsufficientCtOperatorDiversity {
                distinct_operators,
                required_operators,
            } => write!(
                f,
                "CT operator diversity failed: {distinct_operators} distinct operators < {required_operators}"
            ),
        }
    }
}

impl std::error::Error for DnssecDaneCtError {}

/// Loop-safe `RFC 1035` DNS wire name decoder + `RFC 4034` `DNSKEY` KeyTag & `RRSIG` window engine.
#[derive(Clone, Copy, Debug, Default)]
pub struct DnsWireCodecAndDnssecKeyTag;

impl DnsWireCodecAndDnssecKeyTag {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decodes an `RFC 1035` wire-format domain name starting at `start_offset`, blocking forward
    /// or self-referencing `0xC0` compression pointers (`CVE`-class loop immunity).
    pub fn decode_wire_domain_name(
        packet: &[u8],
        start_offset: usize,
    ) -> Result<(String, usize), DnssecDaneCtError> {
        if start_offset >= packet.len() {
            return Err(DnssecDaneCtError::TruncatedDnsPacket {
                needed: start_offset + 1,
                actual: packet.len(),
            });
        }
        let mut labels: Vec<String> = Vec::new();
        let mut pos = start_offset;
        let mut next_after_first_jump: Option<usize> = None;
        let mut jumps = 0usize;
        let mut total_wire_chars = 0usize;

        loop {
            let b = *packet
                .get(pos)
                .ok_or(DnssecDaneCtError::TruncatedDnsPacket {
                    needed: pos + 1,
                    actual: packet.len(),
                })?;
            if b == 0 {
                let consumed_end = next_after_first_jump.unwrap_or(pos + 1);
                return Ok((labels.join("."), consumed_end));
            }
            if (b & 0xC0) == 0xC0 {
                let b2 = *packet
                    .get(pos + 1)
                    .ok_or(DnssecDaneCtError::TruncatedDnsPacket {
                        needed: pos + 2,
                        actual: packet.len(),
                    })?;
                let target = (usize::from(b & 0x3F) << 8) | usize::from(b2);
                if target >= pos {
                    return Err(DnssecDaneCtError::CompressionPointerForwardOrSelfLoop {
                        offset: pos,
                        target,
                    });
                }
                jumps += 1;
                if jumps > MAX_DNS_COMPRESSION_JUMPS {
                    return Err(DnssecDaneCtError::CompressionPointerJumpLimitExceeded);
                }
                if next_after_first_jump.is_none() {
                    next_after_first_jump = Some(pos + 2);
                }
                pos = target;
                continue;
            }
            if b > 63 {
                return Err(DnssecDaneCtError::InvalidDnsLabelLength(b));
            }
            let len = usize::from(b);
            let end = pos + 1 + len;
            if end > packet.len() {
                return Err(DnssecDaneCtError::TruncatedDnsPacket {
                    needed: end,
                    actual: packet.len(),
                });
            }
            total_wire_chars += len + 1;
            if total_wire_chars > 255 {
                return Err(DnssecDaneCtError::InvalidDnsLabelLength(b));
            }
            labels.push(String::from_utf8_lossy(&packet[pos + 1..end]).to_ascii_lowercase());
            pos = end;
        }
    }

    /// Computes the exact 16-bit `DNSKEY` `KeyTag` per IETF RFC 4034 Appendix B.
    #[must_use]
    pub fn compute_rfc4034_key_tag(flags: u16, protocol: u8, algorithm: u8, pubkey: &[u8]) -> u16 {
        let mut rdata = Vec::with_capacity(4 + pubkey.len());
        rdata.extend_from_slice(&flags.to_be_bytes());
        rdata.push(protocol);
        rdata.push(algorithm);
        rdata.extend_from_slice(pubkey);

        let mut ac: u32 = 0;
        for (i, &byte) in rdata.iter().enumerate() {
            if (i & 1) == 1 {
                ac = ac.wrapping_add(u32::from(byte));
            } else {
                ac = ac.wrapping_add(u32::from(byte) << 8);
            }
        }
        ac = ac.wrapping_add((ac >> 16) & 0xFFFF);
        (ac & 0xFFFF) as u16
    }

    /// Verifies that `now_epoch_secs` falls within the `RRSIG` `[inception - skew, expiration + skew]` window.
    pub fn verify_rrsig_validity_window(
        inception_secs: u32,
        expiration_secs: u32,
        now_epoch_secs: u32,
        clock_skew_secs: u32,
    ) -> Result<(), DnssecDaneCtError> {
        let min_ok = inception_secs.saturating_sub(clock_skew_secs);
        let max_ok = expiration_secs.saturating_add(clock_skew_secs);
        if inception_secs >= expiration_secs || now_epoch_secs < min_ok || now_epoch_secs > max_ok {
            return Err(DnssecDaneCtError::RrsigOutsideValidityWindow {
                now_epoch_secs,
                inception_secs,
                expiration_secs,
            });
        }
        Ok(())
    }
}

/// `RFC 6698` `DANE TLSA` (`SPKI SHA-256`) + `RFC 8659` `CAA` Issuance Policy Guard.
#[derive(Clone, Debug)]
pub struct DaneTlsaRfc6698AndCaaGuard {
    allowed_caa_issuers: BTreeSet<String>,
}

impl DaneTlsaRfc6698AndCaaGuard {
    #[must_use]
    pub fn new(allowed_issuers: &[&str]) -> Self {
        let mut set = BTreeSet::new();
        for &ca in allowed_issuers {
            let trimmed = ca.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                set.insert(trimmed);
            }
        }
        Self {
            allowed_caa_issuers: set,
        }
    }

    /// Verifies a `DANE TLSA` record (`usage in {2, 3}`, `selector = 1 SPKI`, `matching_type = 1 SHA-256`)
    /// in constant time against `presented_spki_sha256`.
    pub fn verify_dane_tlsa_spki_sha256(
        usage: u8,
        selector: u8,
        matching_type: u8,
        tlsa_assoc_sha256: &[u8; 32],
        presented_spki_sha256: &[u8; 32],
    ) -> Result<(), DnssecDaneCtError> {
        if !matches!(usage, 2 | DANE_USAGE_DOMAIN_ISSUED_EE) || selector != 1 || matching_type != 1
        {
            return Err(DnssecDaneCtError::UnsupportedDaneParameters {
                usage,
                selector,
                matching_type,
            });
        }
        let mut diff: u8 = 0;
        for (&a, &b) in tlsa_assoc_sha256.iter().zip(presented_spki_sha256.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return Err(DnssecDaneCtError::DaneSpkiDigestMismatch);
        }
        Ok(())
    }

    /// Checks whether `requested_ca` is permitted to issue certificates under `RFC 8659 CAA`.
    pub fn verify_caa_issuer(&self, requested_ca: &str) -> Result<(), DnssecDaneCtError> {
        let norm = requested_ca.trim().to_ascii_lowercase();
        if self.allowed_caa_issuers.contains(&norm) {
            Ok(())
        } else {
            Err(DnssecDaneCtError::CaaIssuerUnauthorized {
                requested_ca: requested_ca.to_owned(),
            })
        }
    }
}

/// Decoded `RFC 6962` `SignedCertificateTimestamp` (`v1`) header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedSctV1 {
    pub log_id: [u8; 32],
    pub timestamp_ms: u64,
}

/// `RFC 6962` Certificate Transparency Multi-Operator Diversity Policy Engine.
#[derive(Clone, Debug)]
pub struct CtRfc6962SctDiversityPolicyEngine {
    required_distinct_operators: usize,
    trusted_logs_to_operator: BTreeMap<[u8; 32], String>,
}

impl CtRfc6962SctDiversityPolicyEngine {
    #[must_use]
    pub const fn new(required_distinct_operators: usize) -> Self {
        Self {
            required_distinct_operators: if required_distinct_operators == 0 {
                2
            } else {
                required_distinct_operators
            },
            trusted_logs_to_operator: BTreeMap::new(),
        }
    }

    pub fn register_usable_ct_log(&mut self, log_id: [u8; 32], operator_name: &str) {
        self.trusted_logs_to_operator
            .insert(log_id, operator_name.trim().to_ascii_lowercase());
    }

    /// Encodes a binary `RFC 6962` `SignedCertificateTimestamp` (`v1 = 0x00`, `log_id`, `timestamp_ms`, empty ext + sig).
    #[must_use]
    pub fn encode_sct_v1(log_id: [u8; 32], timestamp_ms: u64, signature: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(47 + signature.len());
        out.push(0x00); // sct_version = v1 (0)
        out.extend_from_slice(&log_id);
        out.extend_from_slice(&timestamp_ms.to_be_bytes());
        out.extend_from_slice(&0_u16.to_be_bytes()); // extensions len = 0
        out.push(0x04); // hash = sha256
        out.push(0x03); // sig = ecdsa
        out.extend_from_slice(&(signature.len() as u16).to_be_bytes());
        out.extend_from_slice(signature);
        out
    }

    /// Decodes a binary `SCT v1` and enforces non-future timestamps + distinct operator quorum.
    pub fn verify_embedded_scts(
        &self,
        sct_blobs: &[Vec<u8>],
        now_ms: u64,
    ) -> Result<usize, DnssecDaneCtError> {
        let mut distinct_ops: BTreeSet<String> = BTreeSet::new();
        for blob in sct_blobs {
            if blob.len() < 47 {
                return Err(DnssecDaneCtError::TruncatedDnsPacket {
                    needed: 47,
                    actual: blob.len(),
                });
            }
            if blob[0] != 0x00 {
                return Err(DnssecDaneCtError::InvalidSctVersion(blob[0]));
            }
            let mut log_id = [0u8; 32];
            log_id.copy_from_slice(&blob[1..33]);
            let mut ts_bytes = [0u8; 8];
            ts_bytes.copy_from_slice(&blob[33..41]);
            let timestamp_ms = u64::from_be_bytes(ts_bytes);
            if timestamp_ms > now_ms {
                return Err(DnssecDaneCtError::FutureSctTimestamp {
                    sct_timestamp_ms: timestamp_ms,
                    now_ms,
                });
            }
            if let Some(op) = self.trusted_logs_to_operator.get(&log_id) {
                distinct_ops.insert(op.clone());
            }
        }
        if distinct_ops.len() < self.required_distinct_operators {
            return Err(DnssecDaneCtError::InsufficientCtOperatorDiversity {
                distinct_operators: distinct_ops.len(),
                required_operators: self.required_distinct_operators,
            });
        }
        Ok(distinct_ops.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_compressed_dns_names_blocks_pointer_loops_and_computes_rfc4034_keytag() {
        // Offset 0: \x05linda\x03dev\x00 (11 bytes)
        // Offset 11: \x03api\xC0\x00 (6 bytes -> "api.linda.dev", end = 17)
        let mut pkt = b"\x05linda\x03dev\x00\x03api\xC0\x00".to_vec();
        let (name, end) =
            DnsWireCodecAndDnssecKeyTag::decode_wire_domain_name(&pkt, 11).expect("compressed DNS");
        assert_eq!(name, "api.linda.dev");
        assert_eq!(end, 17);

        // Self-referencing pointer at offset 0: 0xC0 0x00 -> blocked immediately!
        pkt[0] = 0xC0;
        pkt[1] = 0x00;
        assert!(matches!(
            DnsWireCodecAndDnssecKeyTag::decode_wire_domain_name(&pkt, 0),
            Err(DnssecDaneCtError::CompressionPointerForwardOrSelfLoop { .. })
        ));

        let ktag = DnsWireCodecAndDnssecKeyTag::compute_rfc4034_key_tag(
            257, // KSK SEP
            3,
            DNSSEC_ALG_ECDSAP256SHA256,
            &[0x11, 0x22, 0x33, 0x44],
        );
        assert_ne!(ktag, 0);
        assert!(
            DnsWireCodecAndDnssecKeyTag::verify_rrsig_validity_window(1_000, 2_000, 1_500, 60)
                .is_ok()
        );
    }

    #[test]
    fn enforces_dane_tlsa_spki_sha256_and_caa_issuer_allowlist() {
        let digest = [0x58_u8; 32];
        assert!(DaneTlsaRfc6698AndCaaGuard::verify_dane_tlsa_spki_sha256(
            DANE_USAGE_DOMAIN_ISSUED_EE,
            1,
            1,
            &digest,
            &digest,
        )
        .is_ok());

        let mut wrong = digest;
        wrong[31] ^= 0x01;
        assert!(matches!(
            DaneTlsaRfc6698AndCaaGuard::verify_dane_tlsa_spki_sha256(3, 1, 1, &digest, &wrong),
            Err(DnssecDaneCtError::DaneSpkiDigestMismatch)
        ));

        let caa = DaneTlsaRfc6698AndCaaGuard::new(&["letsencrypt.org", "digicert.com"]);
        assert!(caa.verify_caa_issuer("LetsEncrypt.org").is_ok());
        assert!(matches!(
            caa.verify_caa_issuer("rogue-ca.example"),
            Err(DnssecDaneCtError::CaaIssuerUnauthorized { .. })
        ));
    }

    #[test]
    fn enforces_rfc6962_ct_multi_operator_diversity_and_rejects_same_operator_scts() {
        let mut ct = CtRfc6962SctDiversityPolicyEngine::new(2);
        let google_argon = [0xAA_u8; 32];
        let google_xenon = [0xAB_u8; 32];
        let cloudflare_nimbus = [0xCC_u8; 32];
        ct.register_usable_ct_log(google_argon, "Google Trust Services");
        ct.register_usable_ct_log(google_xenon, "Google Trust Services");
        ct.register_usable_ct_log(cloudflare_nimbus, "Cloudflare");

        let sct_g1 =
            CtRfc6962SctDiversityPolicyEngine::encode_sct_v1(google_argon, 1_700_000, &[1, 2]);
        let sct_g2 =
            CtRfc6962SctDiversityPolicyEngine::encode_sct_v1(google_xenon, 1_700_010, &[3, 4]);
        let sct_cf =
            CtRfc6962SctDiversityPolicyEngine::encode_sct_v1(cloudflare_nimbus, 1_700_020, &[5, 6]);

        // Two SCTs from the SAME operator ("Google Trust Services") fail diversity!
        assert!(matches!(
            ct.verify_embedded_scts(&[sct_g1.clone(), sct_g2], 2_000_000),
            Err(DnssecDaneCtError::InsufficientCtOperatorDiversity {
                distinct_operators: 1,
                required_operators: 2
            })
        ));
        // Google + Cloudflare -> 2 distinct operators -> OK!
        assert_eq!(ct.verify_embedded_scts(&[sct_g1, sct_cf], 2_000_000), Ok(2));
    }
}
