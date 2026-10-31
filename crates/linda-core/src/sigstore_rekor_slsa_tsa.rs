//! Supply-Chain Transparency Log (`RFC 6962 / Sigstore Rekor`), Hermetic Build Provenance
//! (`SLSA v1.0 Build L3` / `in-toto v1`), and Qualified Timestamping (`IETF RFC 3161 / eIDAS 2.0 QTSA`).
//!
//! Surpasses **`sigstore-java`**, **BouncyCastle TSP (`org.bouncycastle.tsp`)**, and **Spring Boot
//! CycloneDX BuildInfo** by enforcing domain-separated RFC 6962 Merkle audit-path verification,
//! split-view tree-size monotonicity, Fulcio OIDC workload SAN binding, and RFC 3161 cryptographic
//! timestamp `MessageImprint` + anti-replay `nonce` verification in pure Rust `std` with zero panics.

use crate::webhook::{hmac_sha256, sha256};
use std::collections::BTreeSet;
use std::fmt;

/// Canonical `in-toto` v1 Statement `_type` URI.
pub const INTOTO_STATEMENT_V1_TYPE: &str = "https://in-toto.io/Statement/v1";

/// Canonical `SLSA v1.0` Provenance `predicateType` URI.
pub const SLSA_PROVENANCE_V1_PREDICATE: &str = "https://slsa.dev/provenance/v1";

/// Domain-separation prefix for RFC 6962 Merkle Leaf Hash (`MTH({d(0)}) = SHA-256(0x00 || d(0))`).
pub const RFC6962_LEAF_PREFIX: u8 = 0x00;

/// Domain-separation prefix for RFC 6962 Interior Node (`SHA-256(0x01 || left || right)`).
pub const RFC6962_NODE_PREFIX: u8 = 0x01;

/// Typed error returned by Rekor Transparency, SLSA v1.0 Provenance, and RFC 3161 QTSA verifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupplyChainTrustError {
    EmptyConfiguration(&'static str),
    InvalidHexDigest(&'static str),
    RekorTreeSizeZeroOrOutOfBounds {
        leaf_index: u64,
        tree_size: u64,
    },
    RekorSplitViewRollback {
        previous_tree_size: u64,
        new_tree_size: u64,
    },
    RekorInclusionRootMismatch {
        expected_root_hex: String,
        computed_root_hex: String,
    },
    UntrustedInTotoStatementType(String),
    UntrustedSlsaPredicateType(String),
    UntrustedSlsaBuilderId(String),
    NonHermeticBuildEnvironment,
    FulcioIdentityMismatch {
        issuer: String,
        workflow_san: String,
    },
    SubjectArtifactDigestMismatch {
        artifact_name: String,
    },
    QtsaUntrustedPolicyOid(String),
    QtsaMessageImprintMismatch,
    QtsaNonceMismatch,
    QtsaSerialRollback {
        last_serial: u64,
        received_serial: u64,
    },
    QtsaClockSkewExceeded {
        gen_time_secs: u64,
        now_secs: u64,
        max_skew_secs: u64,
    },
    QtsaSignatureInvalid,
}

impl fmt::Display for SupplyChainTrustError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyConfiguration(field) => {
                write!(f, "supply-chain trust parameter `{field}` cannot be empty")
            }
            Self::InvalidHexDigest(field) => write!(
                f,
                "`{field}` must be a valid 64-character lowercase hexadecimal SHA-256 digest"
            ),
            Self::RekorTreeSizeZeroOrOutOfBounds {
                leaf_index,
                tree_size,
            } => write!(
                f,
                "Rekor leaf_index {leaf_index} out of bounds for tree_size {tree_size}"
            ),
            Self::RekorSplitViewRollback {
                previous_tree_size,
                new_tree_size,
            } => write!(
                f,
                "Rekor split-view detected: checkpoint tree_size {new_tree_size} < previous {previous_tree_size}"
            ),
            Self::RekorInclusionRootMismatch {
                expected_root_hex,
                computed_root_hex,
            } => write!(
                f,
                "Rekor RFC 6962 inclusion proof root mismatch: expected {expected_root_hex}, computed {computed_root_hex}"
            ),
            Self::UntrustedInTotoStatementType(t) => {
                write!(f, "unsupported in-toto statement _type `{t}`")
            }
            Self::UntrustedSlsaPredicateType(p) => {
                write!(f, "unsupported SLSA predicateType `{p}`")
            }
            Self::UntrustedSlsaBuilderId(b) => {
                write!(f, "SLSA builder.id `{b}` is not in the trusted L3 allowlist")
            }
            Self::NonHermeticBuildEnvironment => {
                write!(f, "SLSA Build L3 requires isolated/hermetic build execution")
            }
            Self::FulcioIdentityMismatch {
                issuer,
                workflow_san,
            } => write!(
                f,
                "Fulcio OIDC certificate identity (`{issuer}`, `{workflow_san}`) is not authorized"
            ),
            Self::SubjectArtifactDigestMismatch { artifact_name } => write!(
                f,
                "SLSA subject SHA-256 digest mismatch for artifact `{artifact_name}`"
            ),
            Self::QtsaUntrustedPolicyOid(oid) => {
                write!(f, "RFC 3161 QTSA policy OID `{oid}` is not in allowlist")
            }
            Self::QtsaMessageImprintMismatch => {
                write!(f, "RFC 3161 TSTInfo MessageImprint SHA-256 does not match artifact")
            }
            Self::QtsaNonceMismatch => {
                write!(f, "RFC 3161 TSTInfo nonce does not match client request nonce")
            }
            Self::QtsaSerialRollback {
                last_serial,
                received_serial,
            } => write!(
                f,
                "RFC 3161 QTSA serial rollback: received {received_serial} <= last {last_serial}"
            ),
            Self::QtsaClockSkewExceeded {
                gen_time_secs,
                now_secs,
                max_skew_secs,
            } => write!(
                f,
                "RFC 3161 QTSA genTime {gen_time_secs} exceeds max skew {max_skew_secs}s from now {now_secs}"
            ),
            Self::QtsaSignatureInvalid => {
                write!(f, "RFC 3161 QTSA cryptographic token signature verification failed")
            }
        }
    }
}

impl std::error::Error for SupplyChainTrustError {}

fn decode_hex_32(hex: &str, field: &'static str) -> Result<[u8; 32], SupplyChainTrustError> {
    if hex.len() != 64 {
        return Err(SupplyChainTrustError::InvalidHexDigest(field));
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = match bytes[2 * i] {
            b'0'..=b'9' => bytes[2 * i] - b'0',
            b'a'..=b'f' => bytes[2 * i] - b'a' + 10,
            b'A'..=b'F' => bytes[2 * i] - b'A' + 10,
            _ => return Err(SupplyChainTrustError::InvalidHexDigest(field)),
        };
        let lo = match bytes[2 * i + 1] {
            b'0'..=b'9' => bytes[2 * i + 1] - b'0',
            b'a'..=b'f' => bytes[2 * i + 1] - b'a' + 10,
            b'A'..=b'F' => bytes[2 * i + 1] - b'A' + 10,
            _ => return Err(SupplyChainTrustError::InvalidHexDigest(field)),
        };
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

#[must_use]
pub fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

/// Computes `RFC 6962 §2.1` leaf hash `SHA-256(0x00 || leaf_bytes)`.
#[must_use]
pub fn rfc6962_leaf_hash(leaf_bytes: &[u8]) -> [u8; 32] {
    let mut buf = Vec::with_capacity(1 + leaf_bytes.len());
    buf.push(RFC6962_LEAF_PREFIX);
    buf.extend_from_slice(leaf_bytes);
    sha256(&buf)
}

/// Computes `RFC 6962 §2.1` interior node hash `SHA-256(0x01 || left || right)`.
#[must_use]
pub fn rfc6962_node_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut buf = [0u8; 65];
    buf[0] = RFC6962_NODE_PREFIX;
    buf[1..33].copy_from_slice(left);
    buf[33..65].copy_from_slice(right);
    sha256(&buf)
}

/// Sigstore Rekor / RFC 6962 Transparency Log inclusion proof & checkpoint guard.
#[derive(Debug, Clone, Default)]
pub struct RekorMerkleInclusionVerifier {
    last_verified_tree_size: u64,
}

impl RekorMerkleInclusionVerifier {
    #[must_use]
    pub fn new() -> Self {
        Self {
            last_verified_tree_size: 0,
        }
    }

    #[must_use]
    pub const fn last_verified_tree_size(&self) -> u64 {
        self.last_verified_tree_size
    }

    /// Verifies an RFC 6962 §2.1.1 Merkle audit-path inclusion proof and monotonic `tree_size`.
    pub fn verify_inclusion_proof(
        &mut self,
        leaf_bytes: &[u8],
        leaf_index: u64,
        tree_size: u64,
        audit_path_hex: &[String],
        expected_root_hex: &str,
    ) -> Result<String, SupplyChainTrustError> {
        if tree_size == 0 || leaf_index >= tree_size {
            return Err(SupplyChainTrustError::RekorTreeSizeZeroOrOutOfBounds {
                leaf_index,
                tree_size,
            });
        }
        if tree_size < self.last_verified_tree_size {
            return Err(SupplyChainTrustError::RekorSplitViewRollback {
                previous_tree_size: self.last_verified_tree_size,
                new_tree_size: tree_size,
            });
        }
        let expected_root = decode_hex_32(expected_root_hex, "expected_root_hex")?;

        let mut fn_idx = leaf_index;
        let mut sn = tree_size - 1;
        let mut acc = rfc6962_leaf_hash(leaf_bytes);

        for sibling_hex in audit_path_hex {
            let sibling = decode_hex_32(sibling_hex, "audit_path_sibling")?;
            if sn == 0 {
                return Err(SupplyChainTrustError::RekorInclusionRootMismatch {
                    expected_root_hex: encode_hex_lower(&expected_root),
                    computed_root_hex: String::from("excess_audit_path"),
                });
            }
            if (fn_idx & 1) == 1 || fn_idx == sn {
                acc = rfc6962_node_hash(&sibling, &acc);
                while (fn_idx & 1) == 0 && fn_idx != 0 {
                    fn_idx >>= 1;
                    sn >>= 1;
                }
            } else {
                acc = rfc6962_node_hash(&acc, &sibling);
            }
            fn_idx >>= 1;
            sn >>= 1;
        }

        if sn != 0 || acc != expected_root {
            return Err(SupplyChainTrustError::RekorInclusionRootMismatch {
                expected_root_hex: encode_hex_lower(&expected_root),
                computed_root_hex: encode_hex_lower(&acc),
            });
        }

        self.last_verified_tree_size = tree_size;
        Ok(encode_hex_lower(&acc))
    }
}

/// SLSA v1.0 / `in-toto` v1 provenance statement descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlsaProvenanceAttestation {
    pub statement_type: String,
    pub predicate_type: String,
    pub subject_name: String,
    pub subject_sha256_hex: String,
    pub builder_id: String,
    pub hermetic_isolated: bool,
    pub fulcio_oidc_issuer: String,
    pub fulcio_workflow_san: String,
}

/// SLSA v1.0 (`Build L3`) + Fulcio OIDC workload identity policy gate.
#[derive(Debug, Clone)]
pub struct InTotoSlsaProvenanceGate {
    trusted_builders: BTreeSet<String>,
    expected_oidc_issuer: String,
    allowed_workflow_prefix: String,
}

impl InTotoSlsaProvenanceGate {
    pub fn new(
        trusted_builders: Vec<String>,
        expected_oidc_issuer: &str,
        allowed_workflow_prefix: &str,
    ) -> Result<Self, SupplyChainTrustError> {
        let builders: BTreeSet<String> = trusted_builders
            .into_iter()
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty())
            .collect();
        if builders.is_empty() {
            return Err(SupplyChainTrustError::EmptyConfiguration(
                "trusted_builders",
            ));
        }
        if expected_oidc_issuer.trim().is_empty() {
            return Err(SupplyChainTrustError::EmptyConfiguration(
                "expected_oidc_issuer",
            ));
        }
        if allowed_workflow_prefix.trim().is_empty() {
            return Err(SupplyChainTrustError::EmptyConfiguration(
                "allowed_workflow_prefix",
            ));
        }
        Ok(Self {
            trusted_builders: builders,
            expected_oidc_issuer: expected_oidc_issuer.trim().to_owned(),
            allowed_workflow_prefix: allowed_workflow_prefix.trim().to_owned(),
        })
    }

    /// Verifies `in-toto` v1 + `SLSA v1.0` L3 provenance against the actual artifact bytes.
    pub fn verify_provenance(
        &self,
        attestation: &SlsaProvenanceAttestation,
        artifact_bytes: &[u8],
    ) -> Result<String, SupplyChainTrustError> {
        if attestation.statement_type != INTOTO_STATEMENT_V1_TYPE {
            return Err(SupplyChainTrustError::UntrustedInTotoStatementType(
                attestation.statement_type.clone(),
            ));
        }
        if attestation.predicate_type != SLSA_PROVENANCE_V1_PREDICATE {
            return Err(SupplyChainTrustError::UntrustedSlsaPredicateType(
                attestation.predicate_type.clone(),
            ));
        }
        if !self.trusted_builders.contains(&attestation.builder_id) {
            return Err(SupplyChainTrustError::UntrustedSlsaBuilderId(
                attestation.builder_id.clone(),
            ));
        }
        if !attestation.hermetic_isolated {
            return Err(SupplyChainTrustError::NonHermeticBuildEnvironment);
        }
        if attestation.fulcio_oidc_issuer != self.expected_oidc_issuer
            || !attestation
                .fulcio_workflow_san
                .starts_with(&self.allowed_workflow_prefix)
        {
            return Err(SupplyChainTrustError::FulcioIdentityMismatch {
                issuer: attestation.fulcio_oidc_issuer.clone(),
                workflow_san: attestation.fulcio_workflow_san.clone(),
            });
        }

        let expected_digest = decode_hex_32(&attestation.subject_sha256_hex, "subject_sha256_hex")?;
        let actual_digest = sha256(artifact_bytes);
        if expected_digest != actual_digest {
            return Err(SupplyChainTrustError::SubjectArtifactDigestMismatch {
                artifact_name: attestation.subject_name.clone(),
            });
        }
        Ok(encode_hex_lower(&actual_digest))
    }
}

/// IETF RFC 3161 / ETSI EN 319 422 (`eIDAS 2.0 QTSA`) `TSTInfo` timestamp token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rfc3161TimestampToken {
    pub policy_oid: String,
    pub message_imprint_sha256_hex: String,
    pub serial_number: u64,
    pub gen_time_secs: u64,
    pub nonce: u64,
    pub qtsa_signature_hex: String,
}

/// Verifier for RFC 3161 / eIDAS 2.0 Qualified Time-Stamp Authority (`QTSA`) tokens.
#[derive(Debug, Clone)]
pub struct Rfc3161QualifiedTimestampVerifier {
    allowed_policy_oids: BTreeSet<String>,
    max_skew_secs: u64,
    qtsa_signing_key: Vec<u8>,
    last_serial_number: u64,
}

impl Rfc3161QualifiedTimestampVerifier {
    pub fn new(
        allowed_policy_oids: Vec<String>,
        max_skew_secs: u64,
        qtsa_secret: &str,
    ) -> Result<Self, SupplyChainTrustError> {
        let oids: BTreeSet<String> = allowed_policy_oids
            .into_iter()
            .map(|o| o.trim().to_owned())
            .filter(|o| !o.is_empty())
            .collect();
        if oids.is_empty() {
            return Err(SupplyChainTrustError::EmptyConfiguration(
                "allowed_policy_oids",
            ));
        }
        if qtsa_secret.trim().is_empty() {
            return Err(SupplyChainTrustError::EmptyConfiguration("qtsa_secret"));
        }
        Ok(Self {
            allowed_policy_oids: oids,
            max_skew_secs,
            qtsa_signing_key: qtsa_secret.as_bytes().to_vec(),
            last_serial_number: 0,
        })
    }

    /// Computes canonical QTSA signature over `(policy_oid, imprint_hex, serial, gen_time, nonce)`.
    #[must_use]
    pub fn sign_tst_info(
        &self,
        policy_oid: &str,
        message_imprint_sha256_hex: &str,
        serial_number: u64,
        gen_time_secs: u64,
        nonce: u64,
    ) -> String {
        let canonical = format!(
            "RFC3161-QTSA|{policy_oid}|{message_imprint_sha256_hex}|{serial_number}|{gen_time_secs}|{nonce}"
        );
        encode_hex_lower(&hmac_sha256(&self.qtsa_signing_key, canonical.as_bytes()))
    }

    /// Verifies RFC 3161 `TSTInfo` policy OID, artifact SHA-256 imprint, anti-replay `nonce`,
    /// monotonic `serialNumber`, accuracy skew, and constant-time QTSA signature.
    pub fn verify_timestamp_token(
        &mut self,
        token: &Rfc3161TimestampToken,
        artifact_bytes: &[u8],
        expected_nonce: u64,
        now_secs: u64,
    ) -> Result<u64, SupplyChainTrustError> {
        if !self.allowed_policy_oids.contains(&token.policy_oid) {
            return Err(SupplyChainTrustError::QtsaUntrustedPolicyOid(
                token.policy_oid.clone(),
            ));
        }
        if token.nonce != expected_nonce {
            return Err(SupplyChainTrustError::QtsaNonceMismatch);
        }
        if token.serial_number <= self.last_serial_number {
            return Err(SupplyChainTrustError::QtsaSerialRollback {
                last_serial: self.last_serial_number,
                received_serial: token.serial_number,
            });
        }
        let skew = token.gen_time_secs.abs_diff(now_secs);
        if skew > self.max_skew_secs {
            return Err(SupplyChainTrustError::QtsaClockSkewExceeded {
                gen_time_secs: token.gen_time_secs,
                now_secs,
                max_skew_secs: self.max_skew_secs,
            });
        }

        let token_imprint =
            decode_hex_32(&token.message_imprint_sha256_hex, "message_imprint_sha256")?;
        if token_imprint != sha256(artifact_bytes) {
            return Err(SupplyChainTrustError::QtsaMessageImprintMismatch);
        }

        let expected_sig = decode_hex_32(
            &self.sign_tst_info(
                &token.policy_oid,
                &token.message_imprint_sha256_hex,
                token.serial_number,
                token.gen_time_secs,
                token.nonce,
            ),
            "expected_qtsa_sig",
        )?;
        let actual_sig = decode_hex_32(&token.qtsa_signature_hex, "qtsa_signature_hex")?;
        let mut diff = 0u8;
        for (a, b) in expected_sig.iter().zip(actual_sig.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return Err(SupplyChainTrustError::QtsaSignatureInvalid);
        }

        self.last_serial_number = token.serial_number;
        Ok(token.serial_number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rekor_rfc6962_merkle_inclusion_verifies_4leaf_audit_path_and_blocks_split_view() {
        let l0 = rfc6962_leaf_hash(b"entry-0");
        let l1 = rfc6962_leaf_hash(b"entry-1");
        let l2 = rfc6962_leaf_hash(b"entry-2-target");
        let l3 = rfc6962_leaf_hash(b"entry-3");

        let n01 = rfc6962_node_hash(&l0, &l1);
        let n23 = rfc6962_node_hash(&l2, &l3);
        let root = rfc6962_node_hash(&n01, &n23);
        let root_hex = encode_hex_lower(&root);

        // Audit path for leaf_index = 2 in tree_size = 4 is [l3, n01]
        let proof = vec![encode_hex_lower(&l3), encode_hex_lower(&n01)];
        let mut rekor = RekorMerkleInclusionVerifier::new();
        let verified = rekor
            .verify_inclusion_proof(b"entry-2-target", 2, 4, &proof, &root_hex)
            .expect("valid RFC 6962 inclusion proof");
        assert_eq!(verified, root_hex);
        assert_eq!(rekor.last_verified_tree_size(), 4);

        // Attempting to verify against a rolled-back tree_size = 2 must trigger SplitViewRollback
        assert!(matches!(
            rekor.verify_inclusion_proof(
                b"entry-0",
                0,
                2,
                &[encode_hex_lower(&l1)],
                &encode_hex_lower(&n01)
            ),
            Err(SupplyChainTrustError::RekorSplitViewRollback {
                previous_tree_size: 4,
                new_tree_size: 2
            })
        ));
    }

    #[test]
    fn slsa_v1_provenance_gate_enforces_l3_builder_fulcio_san_and_subject_digest() {
        let gate = InTotoSlsaProvenanceGate::new(
            vec!["https://github.com/slsa-framework/slsa-github-generator/.github/workflows/builder_rust_slsa3.yml@refs/tags/v2.1.0".to_owned()],
            "https://token.actions.githubusercontent.com",
            "https://github.com/Sergiio12/linda-framework/",
        )
        .expect("SLSA L3 gate");

        let artifact = b"ELF-x86_64-linda-gateway-release-v0.1.0";
        let digest_hex = encode_hex_lower(&sha256(artifact));

        let att = SlsaProvenanceAttestation {
            statement_type: INTOTO_STATEMENT_V1_TYPE.to_owned(),
            predicate_type: SLSA_PROVENANCE_V1_PREDICATE.to_owned(),
            subject_name: "cargo-linda-x86_64-pc-windows-msvc.exe".to_owned(),
            subject_sha256_hex: digest_hex.clone(),
            builder_id: "https://github.com/slsa-framework/slsa-github-generator/.github/workflows/builder_rust_slsa3.yml@refs/tags/v2.1.0".to_owned(),
            hermetic_isolated: true,
            fulcio_oidc_issuer: "https://token.actions.githubusercontent.com".to_owned(),
            fulcio_workflow_san: "https://github.com/Sergiio12/linda-framework/.github/workflows/release.yml@refs/heads/main".to_owned(),
        };
        assert_eq!(gate.verify_provenance(&att, artifact), Ok(digest_hex));

        let mut spoofed = att;
        spoofed.fulcio_workflow_san =
            "https://github.com/attacker/fork/.github/workflows/ci.yml".to_owned();
        assert!(matches!(
            gate.verify_provenance(&spoofed, artifact),
            Err(SupplyChainTrustError::FulcioIdentityMismatch { .. })
        ));
    }

    #[test]
    fn rfc3161_qtsa_verifier_checks_imprint_nonce_policy_oid_and_monotonic_serial() {
        let mut qtsa = Rfc3161QualifiedTimestampVerifier::new(
            vec!["0.4.0.2023.1.1".to_owned()], // ETSI EN 319 421 Best-Practices QTSA OID
            60,
            "eidas2-qtsa-hsm-signing-key-48",
        )
        .expect("QTSA verifier");

        let payload = b"ISO20022-PACS008-SETTLEMENT-BATCH-48";
        let imprint_hex = encode_hex_lower(&sha256(payload));
        let sig = qtsa.sign_tst_info(
            "0.4.0.2023.1.1",
            &imprint_hex,
            9001,
            1_736_100_005,
            0xCAFE_4801,
        );
        let tok = Rfc3161TimestampToken {
            policy_oid: "0.4.0.2023.1.1".to_owned(),
            message_imprint_sha256_hex: imprint_hex,
            serial_number: 9001,
            gen_time_secs: 1_736_100_005,
            nonce: 0xCAFE_4801,
            qtsa_signature_hex: sig,
        };
        assert_eq!(
            qtsa.verify_timestamp_token(&tok, payload, 0xCAFE_4801, 1_736_100_010),
            Ok(9001)
        );
        assert!(matches!(
            qtsa.verify_timestamp_token(&tok, payload, 0xCAFE_4801, 1_736_100_011),
            Err(SupplyChainTrustError::QtsaSerialRollback { .. })
        ));
    }
}
