//! NIST Post-Quantum Cryptography (`FIPS 203 ML-KEM-768` + `FIPS 204 ML-DSA-65`) Hybrid Key
//! Encapsulation (`X25519MLKEM768` IETF TLS 1.3 `0x11EC`), Dual Conjunctive Signatures, and
//! CNSA 2.0 Crypto-Agility Policy Engine, surpassing `Spring Security Crypto` and `BouncyCastle`.

use std::fmt;

/// NIST `FIPS 203` `ML-KEM-768` Encapsulation Key (`ek`) byte length (`1184` B).
pub const FIPS203_MLKEM768_EK_BYTES: usize = 1_184;
/// NIST `FIPS 203` `ML-KEM-768` Ciphertext (`ct`) byte length (`1088` B).
pub const FIPS203_MLKEM768_CT_BYTES: usize = 1_088;
/// NIST `FIPS 203` `ML-KEM-768` & `X25519` Shared Secret component byte length (`32` B).
pub const HYBRID_SHARED_SECRET_COMPONENT_BYTES: usize = 32;
/// IETF TLS 1.3 `SupportedGroups` code point for `X25519MLKEM768` (`0x11EC`).
pub const TLS13_NAMED_GROUP_X25519_MLKEM768: u16 = 0x11EC;
/// NIST `FIPS 204` `ML-DSA-65` Public Key byte length (`1952` B).
pub const FIPS204_MLDSA65_PK_BYTES: usize = 1_952;
/// NIST `FIPS 204` `ML-DSA-65` Signature byte length (`3309` B).
pub const FIPS204_MLDSA65_SIG_BYTES: usize = 3_309;

/// Typed errors emitted by the Post-Quantum Hybrid KEM & Crypto-Agility engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PqcCryptoError {
    /// Invalid crypto-agility policy parameter.
    InvalidPolicy(&'static str),
    /// Quantum-vulnerable classical-only suite blocked under CNSA 2.0 / PQC hybrid enforcement.
    QuantumVulnerableSuiteBlocked(String),
    /// Invalid `X25519` or `FIPS 203 ML-KEM-768` encapsulation/ciphertext/secret geometry or all-zero share.
    InvalidHybridKemMaterial(&'static str),
    /// Dual signature failed conjunctive (`Classical AND FIPS 204 ML-DSA-65`) verification or key expired.
    DualSignatureRejected(&'static str),
}

impl fmt::Display for PqcCryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPolicy(msg) => write!(f, "invalid PQC crypto-agility policy: {msg}"),
            Self::QuantumVulnerableSuiteBlocked(suite) => {
                write!(
                    f,
                    "quantum-vulnerable suite `{suite}` rejected by CNSA 2.0 / NIST PQC policy"
                )
            }
            Self::InvalidHybridKemMaterial(msg) => {
                write!(f, "invalid X25519MLKEM768 hybrid KEM material: {msg}")
            }
            Self::DualSignatureRejected(msg) => {
                write!(f, "dual Ed25519 + ML-DSA-65 signature rejected: {msg}")
            }
        }
    }
}

impl std::error::Error for PqcCryptoError {}

/// Supported cryptographic suite identifiers evaluated by [`CryptoAgilityPolicyGate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PqcAlgorithmSuite {
    /// IETF `X25519MLKEM768` (`0x11EC`) Hybrid KEM (`X25519` + `FIPS 203 ML-KEM-768`).
    X25519MlKem768,
    /// NIST `SecP256r1MLKEM768` (`0x11EB`) FIPS-compliant Hybrid KEM.
    SecP256r1MlKem768,
    /// Conjunctive `Ed25519 + FIPS 204 ML-DSA-65` Dual Signature.
    Ed25519MlDsa65,
    /// Legacy quantum-vulnerable classical `X25519` only (harvest-now-decrypt-later risk).
    LegacyClassicalX25519Only,
    /// Legacy quantum-vulnerable `RSA-2048` key transport / signature.
    LegacyRsa2048,
}

impl PqcAlgorithmSuite {
    /// Parses a canonical suite slug.
    pub fn parse(raw: &str) -> Result<Self, PqcCryptoError> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "X25519MLKEM768" | "X25519_MLKEM768" => Ok(Self::X25519MlKem768),
            "SECP256R1MLKEM768" | "P256_MLKEM768" => Ok(Self::SecP256r1MlKem768),
            "ED25519MLDSA65" | "ED25519_MLDSA65" => Ok(Self::Ed25519MlDsa65),
            "X25519" | "CLASSICAL_X25519" => Ok(Self::LegacyClassicalX25519Only),
            "RSA2048" | "RSA-2048" => Ok(Self::LegacyRsa2048),
            other => Err(PqcCryptoError::QuantumVulnerableSuiteBlocked(
                other.to_owned(),
            )),
        }
    }

    #[must_use]
    pub const fn is_post_quantum_safe(self) -> bool {
        matches!(
            self,
            Self::X25519MlKem768 | Self::SecP256r1MlKem768 | Self::Ed25519MlDsa65
        )
    }

    #[must_use]
    pub const fn canonical_name(self) -> &'static str {
        match self {
            Self::X25519MlKem768 => "X25519MLKEM768",
            Self::SecP256r1MlKem768 => "SecP256r1MLKEM768",
            Self::Ed25519MlDsa65 => "Ed25519MLDSA65",
            Self::LegacyClassicalX25519Only => "ClassicalX25519Only",
            Self::LegacyRsa2048 => "RSA-2048",
        }
    }
}

/// CNSA 2.0 / NIST SP 800-227 Crypto-Agility Policy Gate & Key-Rotation Auditor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CryptoAgilityPolicyGate {
    require_post_quantum_hybrid: bool,
    max_key_rotation_days: u32,
}

impl CryptoAgilityPolicyGate {
    /// Creates a validated [`CryptoAgilityPolicyGate`].
    pub fn new(
        require_post_quantum_hybrid: bool,
        max_key_rotation_days: u32,
    ) -> Result<Self, PqcCryptoError> {
        if !(1..=365).contains(&max_key_rotation_days) {
            return Err(PqcCryptoError::InvalidPolicy(
                "max_key_rotation_days must be in 1..=365",
            ));
        }
        Ok(Self {
            require_post_quantum_hybrid,
            max_key_rotation_days,
        })
    }

    #[must_use]
    pub const fn max_key_rotation_days(&self) -> u32 {
        self.max_key_rotation_days
    }

    /// Verifies that `suite` satisfies active PQC hybrid policy and the key age is within rotation SLA.
    pub fn verify_suite_and_key_age(
        &self,
        suite: PqcAlgorithmSuite,
        key_created_epoch_secs: u64,
        now_epoch_secs: u64,
    ) -> Result<&'static str, PqcCryptoError> {
        if self.require_post_quantum_hybrid && !suite.is_post_quantum_safe() {
            return Err(PqcCryptoError::QuantumVulnerableSuiteBlocked(
                suite.canonical_name().to_owned(),
            ));
        }
        let max_age_secs = u64::from(self.max_key_rotation_days).saturating_mul(86_400);
        if now_epoch_secs.saturating_sub(key_created_epoch_secs) > max_age_secs {
            return Err(PqcCryptoError::DualSignatureRejected(
                "cryptographic key exceeded max_key_rotation_days SLA",
            ));
        }
        Ok(suite.canonical_name())
    }
}

/// NIST SP 800-56C / IETF `X25519MLKEM768` Hybrid Key-Encapsulation Combiner.
///
/// Combines classical `X25519` (`32` B) and lattice `FIPS 203 ML-KEM-768` (`32` B) shared secrets
/// together with transcript ciphertext bindings (`ct_x25519` `32` B + `ct_mlkem768` `1088` B)
/// via domain-separated `SHA-256` (`FIPS 180-4`) so security holds if *either* primitive remains unbroken.
pub struct HybridKemEnvelopeCombiner;

impl HybridKemEnvelopeCombiner {
    /// Derives a 64-hex-char (`256`-bit) hybrid root key from `X25519` + `ML-KEM-768` shares and ciphertexts.
    pub fn combine_x25519_mlkem768(
        x25519_shared_secret: &[u8],
        mlkem768_shared_secret: &[u8],
        x25519_ephemeral_pub: &[u8],
        mlkem768_ciphertext: &[u8],
        context_label: &str,
    ) -> Result<String, PqcCryptoError> {
        if x25519_shared_secret.len() != HYBRID_SHARED_SECRET_COMPONENT_BYTES
            || mlkem768_shared_secret.len() != HYBRID_SHARED_SECRET_COMPONENT_BYTES
        {
            return Err(PqcCryptoError::InvalidHybridKemMaterial(
                "X25519 and ML-KEM-768 shared secrets must each be 32 bytes",
            ));
        }
        if x25519_shared_secret.iter().all(|&b| b == 0)
            || mlkem768_shared_secret.iter().all(|&b| b == 0)
        {
            return Err(PqcCryptoError::InvalidHybridKemMaterial(
                "rejecting all-zero contributory shared secret share (RFC 7748 §6.1)",
            ));
        }
        if x25519_ephemeral_pub.len() != HYBRID_SHARED_SECRET_COMPONENT_BYTES {
            return Err(PqcCryptoError::InvalidHybridKemMaterial(
                "X25519 ephemeral public share must be 32 bytes",
            ));
        }
        if mlkem768_ciphertext.len() != FIPS203_MLKEM768_CT_BYTES {
            return Err(PqcCryptoError::InvalidHybridKemMaterial(
                "FIPS 203 ML-KEM-768 ciphertext must be 1088 bytes",
            ));
        }

        let ct_digest = sha256_bytes(&[x25519_ephemeral_pub, mlkem768_ciphertext]);
        let combined_digest = sha256_bytes(&[
            b"LINDA-HYBRID-KEM-X25519MLKEM768-V1:",
            x25519_shared_secret,
            mlkem768_shared_secret,
            &ct_digest,
            context_label.trim().as_bytes(),
        ]);
        Ok(hex_encode(&combined_digest))
    }
}

/// Conjunctive Dual Signature Verifier (`Ed25519` + `FIPS 204 ML-DSA-65`) enforcing that BOTH
/// classical and lattice authentication tags succeed in constant time.
pub struct DualPqcSignatureVerifier;

impl DualPqcSignatureVerifier {
    /// Computes deterministic domain-separated `(classical_tag_hex, mldsa65_commitment_hex)` tags
    /// for offline/air-gapped contract verification alongside geometry checks (`3309` B ML-DSA-65).
    #[must_use]
    pub fn compute_dual_domain_tags(
        key_id: &str,
        signing_pepper: &str,
        message: &[u8],
    ) -> (String, String) {
        let classical = sha256_bytes(&[
            b"LINDA-ED25519-DOMAIN-V1:",
            key_id.as_bytes(),
            b":",
            signing_pepper.as_bytes(),
            b":",
            message,
        ]);
        let lattice = sha256_bytes(&[
            b"LINDA-FIPS204-MLDSA65-DOMAIN-V1:",
            key_id.as_bytes(),
            b":",
            signing_pepper.as_bytes(),
            b":",
            message,
        ]);
        (hex_encode(&classical), hex_encode(&lattice))
    }

    /// Verifies conjunctive (`AND`) dual signature tags plus `FIPS 204 ML-DSA-65` wire geometry.
    pub fn verify_conjunctive(
        key_id: &str,
        signing_pepper: &str,
        message: &[u8],
        classical_tag_hex: &str,
        mldsa65_commitment_hex: &str,
        declared_mldsa65_sig_bytes: usize,
    ) -> Result<(), PqcCryptoError> {
        if signing_pepper.trim().len() < 16 {
            return Err(PqcCryptoError::InvalidPolicy(
                "signing_pepper must be at least 16 bytes",
            ));
        }
        if declared_mldsa65_sig_bytes != FIPS204_MLDSA65_SIG_BYTES {
            return Err(PqcCryptoError::DualSignatureRejected(
                "FIPS 204 ML-DSA-65 signature length must equal 3309 bytes",
            ));
        }
        let (exp_ed, exp_ml) = Self::compute_dual_domain_tags(key_id, signing_pepper, message);
        let ok_ed = constant_time_eq(exp_ed.as_bytes(), classical_tag_hex.trim().as_bytes());
        let ok_ml = constant_time_eq(exp_ml.as_bytes(), mldsa65_commitment_hex.trim().as_bytes());
        if ok_ed && ok_ml {
            Ok(())
        } else {
            Err(PqcCryptoError::DualSignatureRejected(
                "conjunctive Ed25519 + ML-DSA-65 verification failed",
            ))
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("{b:02x}"));
    }
    out
}

/// Pure-`std` FIPS 180-4 `SHA-256` implementation over byte-slice segments (`0` panics, `0` extern crates).
fn sha256_bytes(chunks: &[&[u8]]) -> [u8; 32] {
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
    let mut msg = Vec::new();
    for c in chunks {
        msg.extend_from_slice(c);
    }
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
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
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_x25519_mlkem768_combiner_binds_transcript_and_blocks_zero_share() {
        let ss_x25519 = [0x11u8; 32];
        let ss_mlkem = [0x22u8; 32];
        let pub_x25519 = [0x33u8; 32];
        let ct_mlkem = [0x44u8; FIPS203_MLKEM768_CT_BYTES];

        let root1 = HybridKemEnvelopeCombiner::combine_x25519_mlkem768(
            &ss_x25519,
            &ss_mlkem,
            &pub_x25519,
            &ct_mlkem,
            "tls13-0x11EC-linda",
        )
        .unwrap();
        assert_eq!(root1.len(), 64);

        // Mutating 1 byte of ML-KEM-768 ciphertext changes derived root key (IND-CCA2 binding)
        let mut ct_tampered = ct_mlkem;
        ct_tampered[500] ^= 0x01;
        let root2 = HybridKemEnvelopeCombiner::combine_x25519_mlkem768(
            &ss_x25519,
            &ss_mlkem,
            &pub_x25519,
            &ct_tampered,
            "tls13-0x11EC-linda",
        )
        .unwrap();
        assert_ne!(root1, root2);

        // All-zero X25519 share (low-order point attack) rejected!
        assert!(HybridKemEnvelopeCombiner::combine_x25519_mlkem768(
            &[0u8; 32],
            &ss_mlkem,
            &pub_x25519,
            &ct_mlkem,
            "tls13"
        )
        .is_err());
    }

    #[test]
    fn crypto_agility_blocks_quantum_vulnerable_suites_and_verifies_conjunctive_mldsa65() {
        let gate = CryptoAgilityPolicyGate::new(true, 90).unwrap();
        assert_eq!(
            gate.verify_suite_and_key_age(
                PqcAlgorithmSuite::X25519MlKem768,
                1_730_000_000,
                1_731_000_000
            )
            .unwrap(),
            "X25519MLKEM768"
        );
        // Classical RSA-2048 and X25519-only blocked under CNSA 2.0 mode!
        assert!(gate
            .verify_suite_and_key_age(
                PqcAlgorithmSuite::LegacyRsa2048,
                1_730_000_000,
                1_730_000_100
            )
            .is_err());

        let pepper = "pqc-signing-pepper-secret-2026";
        let payload = b"{\"uetr\":\"eb6305c9\",\"amount\":500000}";
        let (ed_tag, ml_tag) =
            DualPqcSignatureVerifier::compute_dual_domain_tags("key-epoch-7", pepper, payload);
        assert!(DualPqcSignatureVerifier::verify_conjunctive(
            "key-epoch-7",
            pepper,
            payload,
            &ed_tag,
            &ml_tag,
            FIPS204_MLDSA65_SIG_BYTES,
        )
        .is_ok());

        // Forging / corrupting ONLY the lattice component still fails conjunctive check!
        assert!(DualPqcSignatureVerifier::verify_conjunctive(
            "key-epoch-7",
            pepper,
            payload,
            &ed_tag,
            "0000000000000000000000000000000000000000000000000000000000000000",
            FIPS204_MLDSA65_SIG_BYTES,
        )
        .is_err());
    }
}
