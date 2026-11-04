// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-Knowledge Multiplicative Pedersen Commitments, 16-Bit Fiat-Shamir `OR`-Sigma
//! Range Proofs, and Nullifier-Protected Confidential Ledger (`FATF IVMS101` Selective Audit).
//!
//! Pure-Rust cryptographic accounting over the Mersenne prime field `P = 2^61 - 1` (`AUD-07`):
//! - [`PedersenConfidentialBalanceEngine`]: Overflow-free `u128` modular arithmetic computing
//!   `C(v, r) = G^v * H^r mod P` with nothing-up-my-sleeve generator `H`, homomorphic
//!   `sum(inputs) == sum(outputs) + fee` balance verification, and 16-bit Fiat-Shamir
//!   Chaum-Pedersen Disjunctive (`b_i in {0, 1}`) Zero-Knowledge Range Proofs.
//! - [`ConfidentialNullifierRegistry`]: Unlinkable SHA-256 note nullifier set blocking
//!   double-spends and verifying selective `FATF Travel Rule IVMS101` viewing-key disclosures.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

/// Mersenne prime `M_61 = 2^61 - 1` (`(a * b) % P` fits losslessly inside `u128`).
pub const PEDERSEN_PRIME_M61: u64 = (1u64 << 61) - 1;
/// Group exponent modulus `P - 1` (`Fermat's Little Theorem`: `a^(P-1) == 1 mod P`).
pub const PEDERSEN_EXPONENT_ORDER: u64 = PEDERSEN_PRIME_M61 - 1;
/// Canonical base generator `G` in `F_P^*`.
pub const PEDERSEN_GEN_G: u64 = 37;

/// Domain errors emitted by the Zero-Knowledge Pedersen & Confidential Nullifier engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZkConfidentialError {
    EmptyCommitmentList,
    InvalidGroupElement(u64),
    HomomorphicBalanceMismatch { lhs_product: u64, rhs_product: u64 },
    ValueOutOf16BitRange(u64),
    RangeProofBitCountInvalid(usize),
    RangeProofDecompositionMismatch,
    RangeProofBitSigmaVerificationFailed { bit_index: usize },
    DuplicateNullifierDoubleSpend { nullifier_hex: String },
    InvalidViewingKeyLength(usize),
    SelectiveDisclosureTagMismatch,
}

impl fmt::Display for ZkConfidentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCommitmentList => {
                write!(f, "confidential transaction must include >= 1 input and >= 1 output commitment")
            }
            Self::InvalidGroupElement(c) => {
                write!(f, "Pedersen commitment `{c}` is outside multiplicative subgroup 1..P-1")
            }
            Self::HomomorphicBalanceMismatch {
                lhs_product,
                rhs_product,
            } => write!(
                f,
                "confidential homomorphic balance check failed: inputs={lhs_product} != outputs*fee={rhs_product}"
            ),
            Self::ValueOutOf16BitRange(v) => {
                write!(f, "value `{v}` exceeds 16-bit non-negative range [0, 65535]")
            }
            Self::RangeProofBitCountInvalid(n) => {
                write!(f, "bit-decomposition range proof must contain 16 bit proofs (got {n})")
            }
            Self::RangeProofDecompositionMismatch => {
                write!(f, "product of weighted bit commitments `prod(C_i^(2^i))` does not equal `C`")
            }
            Self::RangeProofBitSigmaVerificationFailed { bit_index } => {
                write!(f, "Fiat-Shamir OR-Sigma proof failed at bit index {bit_index}")
            }
            Self::DuplicateNullifierDoubleSpend { nullifier_hex } => {
                write!(f, "confidential double-spend blocked: nullifier `{nullifier_hex}` already spent")
            }
            Self::InvalidViewingKeyLength(len) => {
                write!(f, "IVMS101 selective viewing key must be >= 16 bytes (got {len})")
            }
            Self::SelectiveDisclosureTagMismatch => {
                write!(f, "FATF IVMS101 viewing-key selective disclosure tag mismatch")
            }
        }
    }
}

impl Error for ZkConfidentialError {}

/// Single-bit Disjunctive Schnorr (`OR`-Sigma) proof that `C_i = G^0 * H^r_i` OR `G^1 * H^r_i`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BitOrSigmaProof {
    pub bit_commitment: u64,
    pub a0: u64,
    pub a1: u64,
    pub e0: u64,
    pub e1: u64,
    pub z0: u64,
    pub z1: u64,
}

/// 16-Bit Zero-Knowledge Range Proof (`v in [0, 65535]`) over a Pedersen commitment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitDecompositionRangeProof {
    pub bits: Vec<BitOrSigmaProof>,
}

/// Zero-Knowledge Pedersen Commitment & 16-Bit Range Proof Verifier.
#[derive(Debug, Clone, Copy)]
pub struct PedersenConfidentialBalanceEngine {
    gen_h: u64,
}

impl Default for PedersenConfidentialBalanceEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PedersenConfidentialBalanceEngine {
    /// Derives nothing-up-my-sleeve generator `H` from `SHA-256("Linda_Pedersen_H_Generator_v1")`
    /// so `log_G(H)` is computationally unknown.
    pub fn new() -> Self {
        let digest = sha256_zk(b"Linda_Pedersen_H_Generator_v1");
        let mut raw = [0u8; 8];
        raw.copy_from_slice(&digest[0..8]);
        let h = (u64::from_be_bytes(raw) % (PEDERSEN_PRIME_M61 - 3)) + 2;
        Self { gen_h: h }
    }

    pub fn generator_h(&self) -> u64 {
        self.gen_h
    }

    /// Computes `C(value, blinding) = G^value * H^blinding mod P`.
    pub fn commit(&self, value: u64, blinding: u64) -> u64 {
        let gv = pow_mod_m61(PEDERSEN_GEN_G, value % PEDERSEN_EXPONENT_ORDER);
        let hr = pow_mod_m61(self.gen_h, blinding % PEDERSEN_EXPONENT_ORDER);
        mul_mod_m61(gv, hr)
    }

    /// Verifies homomorphic conservation `prod(inputs) == prod(outputs) * fee_commitment mod P`
    /// when `sum(r_in) == sum(r_out) + r_fee mod (P - 1)`.
    pub fn verify_homomorphic_balance(
        &self,
        input_commitments: &[u64],
        output_commitments: &[u64],
        fee_commitment: u64,
    ) -> Result<(), ZkConfidentialError> {
        if input_commitments.is_empty() || output_commitments.is_empty() {
            return Err(ZkConfidentialError::EmptyCommitmentList);
        }
        validate_element(fee_commitment)?;
        let mut lhs = 1u64;
        for &c in input_commitments {
            validate_element(c)?;
            lhs = mul_mod_m61(lhs, c);
        }
        let mut rhs = fee_commitment;
        for &c in output_commitments {
            validate_element(c)?;
            rhs = mul_mod_m61(rhs, c);
        }
        if lhs != rhs {
            return Err(ZkConfidentialError::HomomorphicBalanceMismatch {
                lhs_product: lhs,
                rhs_product: rhs,
            });
        }
        Ok(())
    }

    /// Constructs a 16-bit Zero-Knowledge Range Proof (`value in 0..=65535`) using deterministic
    /// Fiat-Shamir `OR`-Sigma bit proofs whose weighted blindings sum to `blinding mod (P - 1)`.
    pub fn prove_range_u16(
        &self,
        value: u64,
        blinding: u64,
        context_label: &str,
    ) -> Result<BitDecompositionRangeProof, ZkConfidentialError> {
        if value > u64::from(u16::MAX) {
            return Err(ZkConfidentialError::ValueOutOf16BitRange(value));
        }
        let target_r = blinding % PEDERSEN_EXPONENT_ORDER;
        let mut bit_blindings = [0u64; 16];
        let mut weighted_r_sum = 0u64;

        for (i, slot) in bit_blindings.iter_mut().enumerate().take(15) {
            let ri = prf_scalar_mod_order(b"bit_r", value, blinding, i, context_label);
            *slot = ri;
            let weight = 1u64 << i;
            let term = ((u128::from(ri) * u128::from(weight)) % u128::from(PEDERSEN_EXPONENT_ORDER))
                as u64;
            weighted_r_sum = add_mod_order(weighted_r_sum, term);
        }
        // Solve r_15 * 2^15 + weighted_r_sum == target_r (mod P - 1)?
        // Note gcd(2^15, P - 1) > 1 because P - 1 is even! Instead, adjust r_0 (weight = 1!!):
        // With r_1..r_15 chosen freely, r_0 = (target_r - sum_{i=1..15} r_i * 2^i) mod (P - 1) ALWAYS has exact weight 1!
        let r15 = prf_scalar_mod_order(b"bit_r", value, blinding, 15, context_label);
        bit_blindings[15] = r15;
        let mut sum_1_to_15 = 0u64;
        for (i, &ri) in bit_blindings.iter().enumerate().skip(1) {
            let weight = 1u64 << i;
            let term = ((u128::from(ri) * u128::from(weight)) % u128::from(PEDERSEN_EXPONENT_ORDER))
                as u64;
            sum_1_to_15 = add_mod_order(sum_1_to_15, term);
        }
        bit_blindings[0] = sub_mod_order(target_r, sum_1_to_15);

        let inv_g = pow_mod_m61(PEDERSEN_GEN_G, PEDERSEN_PRIME_M61 - 2);
        let mut bits = Vec::with_capacity(16);

        for (i, &ri) in bit_blindings.iter().enumerate() {
            let bi = (value >> i) & 1;
            let ci = self.commit(bi, ri);
            let k = prf_scalar_mod_order(b"sigma_k", value, ri, i, context_label);
            let sim_e = prf_scalar_mod_order(b"sigma_e", value, ri, i, context_label);
            let sim_z = prf_scalar_mod_order(b"sigma_z", value, ri, i, context_label);

            let (a0, a1, e0, e1, z0, z1) = if bi == 0 {
                // Real branch 0 (ci = H^ri), simulated branch 1 (ci * G^-1 = H^?):
                let a0_val = pow_mod_m61(self.gen_h, k);
                let ci_div_g = mul_mod_m61(ci, inv_g);
                let inv_ci_div_g_e1 =
                    pow_mod_m61(pow_mod_m61(ci_div_g, PEDERSEN_PRIME_M61 - 2), sim_e);
                let a1_val = mul_mod_m61(pow_mod_m61(self.gen_h, sim_z), inv_ci_div_g_e1);
                let e_total = fiat_shamir_challenge(ci, a0_val, a1_val, i, context_label);
                let e0_val = sub_mod_order(e_total, sim_e);
                let e0_ri = ((u128::from(e0_val) * u128::from(ri))
                    % u128::from(PEDERSEN_EXPONENT_ORDER)) as u64;
                let z0_val = add_mod_order(k, e0_ri);
                (a0_val, a1_val, e0_val, sim_e, z0_val, sim_z)
            } else {
                // Simulated branch 0 (ci = H^?), real branch 1 (ci * G^-1 = H^ri):
                let inv_ci_e0 = pow_mod_m61(pow_mod_m61(ci, PEDERSEN_PRIME_M61 - 2), sim_e);
                let a0_val = mul_mod_m61(pow_mod_m61(self.gen_h, sim_z), inv_ci_e0);
                let a1_val = pow_mod_m61(self.gen_h, k);
                let e_total = fiat_shamir_challenge(ci, a0_val, a1_val, i, context_label);
                let e1_val = sub_mod_order(e_total, sim_e);
                let e1_ri = ((u128::from(e1_val) * u128::from(ri))
                    % u128::from(PEDERSEN_EXPONENT_ORDER)) as u64;
                let z1_val = add_mod_order(k, e1_ri);
                (a0_val, a1_val, sim_e, e1_val, sim_z, z1_val)
            };

            bits.push(BitOrSigmaProof {
                bit_commitment: ci,
                a0,
                a1,
                e0,
                e1,
                z0,
                z1,
            });
        }

        Ok(BitDecompositionRangeProof { bits })
    }

    /// Verifies in Zero Knowledge that `commitment` hides a non-negative 16-bit integer `v in [0, 65535]`.
    pub fn verify_range_u16(
        &self,
        commitment: u64,
        proof: &BitDecompositionRangeProof,
        context_label: &str,
    ) -> Result<(), ZkConfidentialError> {
        validate_element(commitment)?;
        if proof.bits.len() != 16 {
            return Err(ZkConfidentialError::RangeProofBitCountInvalid(
                proof.bits.len(),
            ));
        }

        let inv_g = pow_mod_m61(PEDERSEN_GEN_G, PEDERSEN_PRIME_M61 - 2);
        let mut reconstructed = 1u64;

        for (i, bp) in proof.bits.iter().enumerate() {
            validate_element(bp.bit_commitment)?;
            validate_element(bp.a0)?;
            validate_element(bp.a1)?;

            let e_expected =
                fiat_shamir_challenge(bp.bit_commitment, bp.a0, bp.a1, i, context_label);
            if add_mod_order(bp.e0, bp.e1) != e_expected {
                return Err(ZkConfidentialError::RangeProofBitSigmaVerificationFailed {
                    bit_index: i,
                });
            }

            // Branch 0 check: H^z0 == a0 * C_i^e0 (mod P)
            let lhs0 = pow_mod_m61(self.gen_h, bp.z0);
            let rhs0 = mul_mod_m61(bp.a0, pow_mod_m61(bp.bit_commitment, bp.e0));
            // Branch 1 check: H^z1 == a1 * (C_i * G^-1)^e1 (mod P)
            let ci_div_g = mul_mod_m61(bp.bit_commitment, inv_g);
            let lhs1 = pow_mod_m61(self.gen_h, bp.z1);
            let rhs1 = mul_mod_m61(bp.a1, pow_mod_m61(ci_div_g, bp.e1));

            if lhs0 != rhs0 || lhs1 != rhs1 {
                return Err(ZkConfidentialError::RangeProofBitSigmaVerificationFailed {
                    bit_index: i,
                });
            }

            let weighted = pow_mod_m61(bp.bit_commitment, 1u64 << i);
            reconstructed = mul_mod_m61(reconstructed, weighted);
        }

        if reconstructed != commitment {
            return Err(ZkConfidentialError::RangeProofDecompositionMismatch);
        }
        Ok(())
    }
}

/// Nullifier-Protected Confidential Note Spend Registry & `FATF IVMS101` Viewing-Key Verifier.
#[derive(Debug, Clone, Default)]
pub struct ConfidentialNullifierRegistry {
    spent_nullifiers: BTreeSet<[u8; 32]>,
}

impl ConfidentialNullifierRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Derives domain-separated note nullifier `SHA-256("LINDA_NULLIFIER_V1" || secret || commitment)`
    /// and atomically marks it spent, blocking double-spends.
    pub fn spend_note_nullifier(
        &mut self,
        spending_secret: &[u8],
        note_commitment: u64,
    ) -> Result<String, ZkConfidentialError> {
        let mut preimage = Vec::with_capacity(26 + spending_secret.len());
        preimage.extend_from_slice(b"LINDA_NULLIFIER_V1");
        preimage.extend_from_slice(spending_secret);
        preimage.extend_from_slice(&note_commitment.to_be_bytes());
        let nf = sha256_zk(&preimage);
        let hex = hex_lower(&nf[..16]);
        if !self.spent_nullifiers.insert(nf) {
            return Err(ZkConfidentialError::DuplicateNullifierDoubleSpend { nullifier_hex: hex });
        }
        Ok(hex)
    }

    /// Computes selective `FATF Travel Rule IVMS101` compliance audit tag using an auditor viewing key.
    pub fn compute_ivms101_disclosure_tag(
        viewing_key: &[u8],
        originator_vasp_lei: &str,
        beneficiary_vasp_lei: &str,
        note_commitment: u64,
    ) -> Result<[u8; 32], ZkConfidentialError> {
        if viewing_key.len() < 16 {
            return Err(ZkConfidentialError::InvalidViewingKeyLength(
                viewing_key.len(),
            ));
        }
        let mut buf = Vec::with_capacity(64 + viewing_key.len());
        buf.extend_from_slice(b"IVMS101_AUDIT_V1|");
        buf.extend_from_slice(viewing_key);
        buf.extend_from_slice(b"|");
        buf.extend_from_slice(originator_vasp_lei.as_bytes());
        buf.extend_from_slice(b"|");
        buf.extend_from_slice(beneficiary_vasp_lei.as_bytes());
        buf.extend_from_slice(&note_commitment.to_be_bytes());
        Ok(sha256_zk(&buf))
    }

    pub fn verify_ivms101_disclosure_tag(
        viewing_key: &[u8],
        originator_vasp_lei: &str,
        beneficiary_vasp_lei: &str,
        note_commitment: u64,
        expected_tag: &[u8; 32],
    ) -> Result<(), ZkConfidentialError> {
        let computed = Self::compute_ivms101_disclosure_tag(
            viewing_key,
            originator_vasp_lei,
            beneficiary_vasp_lei,
            note_commitment,
        )?;
        let mut diff = 0u8;
        for (a, b) in computed.iter().zip(expected_tag.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return Err(ZkConfidentialError::SelectiveDisclosureTagMismatch);
        }
        Ok(())
    }
}

fn validate_element(c: u64) -> Result<(), ZkConfidentialError> {
    if c == 0 || c >= PEDERSEN_PRIME_M61 {
        return Err(ZkConfidentialError::InvalidGroupElement(c));
    }
    Ok(())
}

fn mul_mod_m61(a: u64, b: u64) -> u64 {
    ((u128::from(a) * u128::from(b)) % u128::from(PEDERSEN_PRIME_M61)) as u64
}

fn pow_mod_m61(mut base: u64, mut exp: u64) -> u64 {
    let mut result = 1u64;
    base %= PEDERSEN_PRIME_M61;
    while exp > 0 {
        if (exp & 1) == 1 {
            result = mul_mod_m61(result, base);
        }
        base = mul_mod_m61(base, base);
        exp >>= 1;
    }
    result
}

fn add_mod_order(a: u64, b: u64) -> u64 {
    ((u128::from(a) + u128::from(b)) % u128::from(PEDERSEN_EXPONENT_ORDER)) as u64
}

fn sub_mod_order(a: u64, b: u64) -> u64 {
    let a128 = u128::from(a % PEDERSEN_EXPONENT_ORDER);
    let b128 = u128::from(b % PEDERSEN_EXPONENT_ORDER);
    let ord = u128::from(PEDERSEN_EXPONENT_ORDER);
    ((a128 + ord - b128) % ord) as u64
}

fn prf_scalar_mod_order(domain: &[u8], v: u64, r: u64, idx: usize, label: &str) -> u64 {
    let mut buf = Vec::with_capacity(48 + domain.len() + label.len());
    buf.extend_from_slice(domain);
    buf.extend_from_slice(&v.to_be_bytes());
    buf.extend_from_slice(&r.to_be_bytes());
    buf.extend_from_slice(&(idx as u64).to_be_bytes());
    buf.extend_from_slice(label.as_bytes());
    let h = sha256_zk(&buf);
    let mut b = [0u8; 8];
    b.copy_from_slice(&h[0..8]);
    (u64::from_be_bytes(b) % (PEDERSEN_EXPONENT_ORDER - 1)) + 1
}

fn fiat_shamir_challenge(ci: u64, a0: u64, a1: u64, bit_idx: usize, label: &str) -> u64 {
    let mut buf = Vec::with_capacity(48 + label.len());
    buf.extend_from_slice(b"LINDA_ZK_RANGE16_FS|");
    buf.extend_from_slice(&ci.to_be_bytes());
    buf.extend_from_slice(&a0.to_be_bytes());
    buf.extend_from_slice(&a1.to_be_bytes());
    buf.extend_from_slice(&(bit_idx as u64).to_be_bytes());
    buf.extend_from_slice(label.as_bytes());
    let h = sha256_zk(&buf);
    let mut b = [0u8; 8];
    b.copy_from_slice(&h[0..8]);
    u64::from_be_bytes(b) % PEDERSEN_EXPONENT_ORDER
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn sha256_zk(data: &[u8]) -> [u8; 32] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_homomorphic_pedersen_balance_and_rejects_inflation_attempt() {
        let eng = PedersenConfidentialBalanceEngine::new();
        // Inputs: 1_500 + 2_500 = 4_000; Outputs: 3_750 + 240 + fee 10 = 4_000
        let r_in1 = 111_222_333;
        let r_in2 = 444_555_666;
        let r_out1 = 200_300_400;
        let r_out2 = 300_400_500;
        let r_fee = (r_in1 + r_in2) - (r_out1 + r_out2);

        let c_in1 = eng.commit(1_500, r_in1);
        let c_in2 = eng.commit(2_500, r_in2);
        let c_out1 = eng.commit(3_750, r_out1);
        let c_out2 = eng.commit(240, r_out2);
        let c_fee = eng.commit(10, r_fee);

        eng.verify_homomorphic_balance(&[c_in1, c_in2], &[c_out1, c_out2], c_fee)
            .expect("balanced confidential transfer");

        // Attempt hidden inflation (+1 unit in c_out2):
        let inflated = eng.commit(241, r_out2);
        assert!(matches!(
            eng.verify_homomorphic_balance(&[c_in1, c_in2], &[c_out1, inflated], c_fee),
            Err(ZkConfidentialError::HomomorphicBalanceMismatch { .. })
        ));
    }

    #[test]
    fn proves_and_verifies_16bit_fiat_shamir_or_sigma_range_proof_and_rejects_forgery() {
        let eng = PedersenConfidentialBalanceEngine::new();
        let amount = 42_750u64;
        let blinding = 987_654_321_123u64;
        let commitment = eng.commit(amount, blinding);

        let proof = eng
            .prove_range_u16(amount, blinding, "tx:sepa-zk-53")
            .expect("prove 16-bit range");
        eng.verify_range_u16(commitment, &proof, "tx:sepa-zk-53")
            .expect("verify 16-bit ZK range proof");

        // Out-of-range amount (> 65535) rejected at proving boundary:
        assert!(matches!(
            eng.prove_range_u16(70_000, blinding, "tx:sepa-zk-53"),
            Err(ZkConfidentialError::ValueOutOf16BitRange(70_000))
        ));

        // Context replay ("tx:other") must fail Fiat-Shamir verification!
        assert!(matches!(
            eng.verify_range_u16(commitment, &proof, "tx:other"),
            Err(ZkConfidentialError::RangeProofBitSigmaVerificationFailed { .. })
        ));
    }

    #[test]
    fn blocks_confidential_nullifier_double_spends_and_verifies_ivms101_viewing_key() {
        let mut reg = ConfidentialNullifierRegistry::new();
        let nf1 = reg
            .spend_note_nullifier(b"spend-secret-note-53", 123_456_789)
            .expect("first spend");
        assert_eq!(nf1.len(), 32);
        assert!(matches!(
            reg.spend_note_nullifier(b"spend-secret-note-53", 123_456_789),
            Err(ZkConfidentialError::DuplicateNullifierDoubleSpend { .. })
        ));

        let vk = b"auditor-ivms101-viewing-key-2026";
        let tag = ConfidentialNullifierRegistry::compute_ivms101_disclosure_tag(
            vk,
            "959800MADRIDVASPLEI1",
            "529900FRANKFURTLEI02",
            123_456_789,
        )
        .expect("compute IVMS101 tag");
        ConfidentialNullifierRegistry::verify_ivms101_disclosure_tag(
            vk,
            "959800MADRIDVASPLEI1",
            "529900FRANKFURTLEI02",
            123_456_789,
            &tag,
        )
        .expect("verify IVMS101 tag");
    }
}
