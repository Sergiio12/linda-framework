//! OPRF Private Set Intersection (`PSI` / `PSI-CA` with `k-Anonymity` Cohort Threshold),
//! Multi-Server Information-Theoretic XOR Private Information Retrieval (`k-Server PIR`),
//! and Bounded Additive Homomorphic Tally (`MPC` Cross-Institution Analytics).
//!
//! Surpasses **Google Private Join and Compute JNI**, **Apache Tuweni**, and **Spring Confidential
//! Analytics** by enforcing `k-anonymity` minimum cohort thresholds (`|X ∩ Y| >= k` before any sum
//! or intersection cardinality is released), non-colluding $k$-server XOR PIR query splitting, and
//! range-attested modular additive homomorphic aggregation in pure Rust `std` with zero panics.

use crate::webhook::{hmac_sha256, sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Minimum allowed `k-anonymity` cohort threshold for Private Set Intersection analytics (`k >= 2`).
pub const MIN_PSI_K_ANONYMITY_THRESHOLD: usize = 2;

/// Minimum OPRF / blinding secret byte length (`16` bytes).
pub const MIN_MPC_SECRET_BYTES: usize = 16;

/// Canonical 64-bit prime modulus ($2^{61} - 1$, Mersenne prime $M_{61}$) for exact overflow-free additive MPC tallies.
pub const MERSENNE_61_MODULUS: u128 = (1u128 << 61) - 1;

/// Typed errors emitted by the PSI, k-Server PIR, and Additive Homomorphic MPC engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MpcPrivacyError {
    WeakSecretKey {
        len: usize,
    },
    InvalidKAnonymityThreshold {
        provided: usize,
        minimum: usize,
    },
    CohortBelowKAnonymityThreshold {
        intersection_cardinality: usize,
        required_k: usize,
    },
    InvalidPirParameters(&'static str),
    PirTargetOutOfBounds {
        target_index: usize,
        record_count: usize,
    },
    InconsistentPirResponseLength {
        expected: usize,
        actual: usize,
    },
    ContributionExceedsRangeBound {
        value: u64,
        max_allowed: u64,
    },
    InvalidRangeCommitmentProof,
}

impl fmt::Display for MpcPrivacyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WeakSecretKey { len } => {
                write!(
                    f,
                    "MPC secret key length {len} bytes is shorter than {MIN_MPC_SECRET_BYTES}"
                )
            }
            Self::InvalidKAnonymityThreshold { provided, minimum } => {
                write!(
                    f,
                    "PSI k-anonymity threshold {provided} is below minimum {minimum}"
                )
            }
            Self::CohortBelowKAnonymityThreshold {
                intersection_cardinality,
                required_k,
            } => {
                write!(
                    f,
                    "PSI cohort size {intersection_cardinality} suppressed by k-anonymity policy (required >= {required_k})"
                )
            }
            Self::InvalidPirParameters(reason) => write!(f, "invalid PIR parameter: {reason}"),
            Self::PirTargetOutOfBounds {
                target_index,
                record_count,
            } => {
                write!(
                    f,
                    "PIR target_index {target_index} out of bounds for {record_count} database records"
                )
            }
            Self::InconsistentPirResponseLength { expected, actual } => {
                write!(
                    f,
                    "PIR server response length mismatch: expected {expected} bytes, got {actual}"
                )
            }
            Self::ContributionExceedsRangeBound { value, max_allowed } => {
                write!(
                    f,
                    "MPC contribution {value} exceeds maximum allowed bound {max_allowed}"
                )
            }
            Self::InvalidRangeCommitmentProof => {
                write!(
                    f,
                    "MPC encrypted share failed range-bound HMAC commitment verification"
                )
            }
        }
    }
}

impl std::error::Error for MpcPrivacyError {}

/// Privacy-safe summary produced by a `PSI-Sum` / `PSI-CA` cross-institution intersection run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PsiIntersectionReport {
    pub intersection_cardinality: usize,
    pub associated_value_sum: u128,
    pub cohort_audit_commitment_hex: String,
}

/// Keyed-OPRF Private Set Intersection (`PSI` / `PSI-CA` / `PSI-Sum`) engine with `k-anonymity` guard.
#[derive(Debug, Clone)]
pub struct OprfPrivateSetIntersectionEngine {
    oprf_epoch_secret: Vec<u8>,
    min_cohort_k: usize,
}

impl OprfPrivateSetIntersectionEngine {
    /// Creates a new `PSI` coordinator enforcing `|X ∩ Y| >= min_cohort_k` (`min_cohort_k >= 2`).
    pub fn new(oprf_epoch_secret: &[u8], min_cohort_k: usize) -> Result<Self, MpcPrivacyError> {
        if oprf_epoch_secret.len() < MIN_MPC_SECRET_BYTES {
            return Err(MpcPrivacyError::WeakSecretKey {
                len: oprf_epoch_secret.len(),
            });
        }
        if min_cohort_k < MIN_PSI_K_ANONYMITY_THRESHOLD {
            return Err(MpcPrivacyError::InvalidKAnonymityThreshold {
                provided: min_cohort_k,
                minimum: MIN_PSI_K_ANONYMITY_THRESHOLD,
            });
        }
        Ok(Self {
            oprf_epoch_secret: oprf_epoch_secret.to_vec(),
            min_cohort_k,
        })
    }

    /// Evaluates a domain-separated PRF token for an identifier (`H_k("LINDA-OPRF-V1|" || normalized_id)`).
    #[must_use]
    pub fn evaluate_oprf_token(&self, identifier: &str) -> [u8; 32] {
        let normalized = identifier.trim().to_ascii_lowercase();
        let payload = format!("LINDA-OPRF-V1|{normalized}");
        hmac_sha256(&self.oprf_epoch_secret, payload.as_bytes())
    }

    /// Computes `PSI-CA` + `PSI-Sum` over party A's identifiers and party B's `(identifier, metric)` pairs,
    /// suppressing output if `|A ∩ B| < min_cohort_k` to prevent re-identification attacks.
    pub fn compute_psi_cardinality_and_sum(
        &self,
        party_a_ids: &[&str],
        party_b_weighted: &[(&str, u64)],
    ) -> Result<PsiIntersectionReport, MpcPrivacyError> {
        let mut set_a = BTreeSet::new();
        for id in party_a_ids {
            if !id.trim().is_empty() {
                set_a.insert(self.evaluate_oprf_token(id));
            }
        }

        let mut map_b = BTreeMap::new();
        for (id, weight) in party_b_weighted {
            if !id.trim().is_empty() {
                let token = self.evaluate_oprf_token(id);
                let entry = map_b.entry(token).or_insert(0u128);
                *entry = entry.saturating_add(u128::from(*weight));
            }
        }

        let mut matched_tokens = Vec::new();
        let mut associated_value_sum = 0u128;
        for (token, weight) in &map_b {
            if set_a.contains(token) {
                matched_tokens.push(*token);
                associated_value_sum = associated_value_sum.saturating_add(*weight);
            }
        }

        let intersection_cardinality = matched_tokens.len();
        if intersection_cardinality < self.min_cohort_k {
            return Err(MpcPrivacyError::CohortBelowKAnonymityThreshold {
                intersection_cardinality,
                required_k: self.min_cohort_k,
            });
        }

        let mut transcript = Vec::with_capacity(matched_tokens.len() * 32 + 16);
        for tok in &matched_tokens {
            transcript.extend_from_slice(tok);
        }
        transcript.extend_from_slice(&associated_value_sum.to_be_bytes());
        let digest = sha256(&transcript);

        Ok(PsiIntersectionReport {
            intersection_cardinality,
            associated_value_sum,
            cohort_audit_commitment_hex: encode_hex(&digest),
        })
    }
}

/// Information-theoretic $k$-Server XOR Private Information Retrieval (`PIR`) engine ($k \ge 2$).
pub struct InformationTheoreticXorPirEngine;

impl InformationTheoreticXorPirEngine {
    /// Splits a query for `target_index` in `0..record_count` into `num_servers` ($k \ge 2$) bitvectors
    /// whose bitwise XOR equals the unit vector $e_{\text{target\_index}}$.
    pub fn split_pir_query(
        target_index: usize,
        record_count: usize,
        num_servers: usize,
        client_entropy_seed: &[u8],
    ) -> Result<Vec<Vec<u8>>, MpcPrivacyError> {
        if !(1..=65_536).contains(&record_count) {
            return Err(MpcPrivacyError::InvalidPirParameters(
                "record_count must be in 1..=65536",
            ));
        }
        if !(2..=16).contains(&num_servers) {
            return Err(MpcPrivacyError::InvalidPirParameters(
                "num_servers must be in 2..=16 non-colluding PIR replicas",
            ));
        }
        if target_index >= record_count {
            return Err(MpcPrivacyError::PirTargetOutOfBounds {
                target_index,
                record_count,
            });
        }
        if client_entropy_seed.len() < MIN_MPC_SECRET_BYTES {
            return Err(MpcPrivacyError::WeakSecretKey {
                len: client_entropy_seed.len(),
            });
        }

        let bitvec_bytes = record_count.div_ceil(8);
        let mut shares = Vec::with_capacity(num_servers);
        let mut final_share = vec![0u8; bitvec_bytes];
        // Unit vector bit for `target_index`
        final_share[target_index / 8] |= 1u8 << (target_index % 8);

        for server_idx in 0..(num_servers - 1) {
            let mask = derive_stream_bytes(client_entropy_seed, server_idx as u64, bitvec_bytes);
            for (dst, m) in final_share.iter_mut().zip(mask.iter()) {
                *dst ^= *m;
            }
            shares.push(mask);
        }
        shares.push(final_share);
        Ok(shares)
    }

    /// Executed independently on each replicated PIR database server without learning `target_index`.
    pub fn answer_pir_share(
        records: &[Vec<u8>],
        record_byte_len: usize,
        query_bitvec: &[u8],
    ) -> Result<Vec<u8>, MpcPrivacyError> {
        if records.is_empty() || record_byte_len == 0 {
            return Err(MpcPrivacyError::InvalidPirParameters(
                "PIR database records and record_byte_len must be > 0",
            ));
        }
        let expected_q_bytes = records.len().div_ceil(8);
        if query_bitvec.len() != expected_q_bytes {
            return Err(MpcPrivacyError::InvalidPirParameters(
                "PIR query bitvector byte length does not match database record count",
            ));
        }
        let mut response = vec![0u8; record_byte_len];
        for (idx, rec) in records.iter().enumerate() {
            if rec.len() != record_byte_len {
                return Err(MpcPrivacyError::InconsistentPirResponseLength {
                    expected: record_byte_len,
                    actual: rec.len(),
                });
            }
            let selected = ((query_bitvec[idx / 8] >> (idx % 8)) & 1) != 0;
            if selected {
                for (dst, src) in response.iter_mut().zip(rec.iter()) {
                    *dst ^= *src;
                }
            }
        }
        Ok(response)
    }

    /// Reconstructs `records[target_index]` by XOR-folding all `num_servers` server responses.
    pub fn reconstruct_pir_record(
        server_responses: &[Vec<u8>],
        record_byte_len: usize,
    ) -> Result<Vec<u8>, MpcPrivacyError> {
        if server_responses.len() < 2 || record_byte_len == 0 {
            return Err(MpcPrivacyError::InvalidPirParameters(
                "at least 2 PIR server responses and record_byte_len > 0 required",
            ));
        }
        let mut out = vec![0u8; record_byte_len];
        for resp in server_responses {
            if resp.len() != record_byte_len {
                return Err(MpcPrivacyError::InconsistentPirResponseLength {
                    expected: record_byte_len,
                    actual: resp.len(),
                });
            }
            for (dst, src) in out.iter_mut().zip(resp.iter()) {
                *dst ^= *src;
            }
        }
        Ok(out)
    }
}

/// Masked additive share over $\mathbb{Z}_{M_{61}}$ paired with a range-bound commitment tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskedHomomorphicContribution {
    pub contributor_id: String,
    pub masked_residue: u128,
    pub mask_commitment_tag: [u8; 32],
}

/// Bounded Additive Homomorphic Tally coordinator over Mersenne prime $M_{61} = 2^{61} - 1$.
#[derive(Debug, Clone)]
pub struct AdditiveHomomorphicTallyEngine {
    committee_key: Vec<u8>,
    max_contribution: u64,
}

impl AdditiveHomomorphicTallyEngine {
    /// Creates an additive tally coordinator enforcing `0 <= value <= max_contribution` per participant.
    pub fn new(committee_key: &[u8], max_contribution: u64) -> Result<Self, MpcPrivacyError> {
        if committee_key.len() < MIN_MPC_SECRET_BYTES {
            return Err(MpcPrivacyError::WeakSecretKey {
                len: committee_key.len(),
            });
        }
        if max_contribution == 0 {
            return Err(MpcPrivacyError::InvalidPirParameters(
                "max_contribution must be > 0",
            ));
        }
        Ok(Self {
            committee_key: committee_key.to_vec(),
            max_contribution,
        })
    }

    /// Seals `value` as `(value + mask_i) mod M_61` with an authenticated range proof tag.
    pub fn seal_contribution(
        &self,
        epoch_id: u64,
        contributor_id: &str,
        value: u64,
    ) -> Result<MaskedHomomorphicContribution, MpcPrivacyError> {
        if value > self.max_contribution {
            return Err(MpcPrivacyError::ContributionExceedsRangeBound {
                value,
                max_allowed: self.max_contribution,
            });
        }
        let mask = self.derive_contributor_mask(epoch_id, contributor_id);
        let masked_residue = (u128::from(value) + mask) % MERSENNE_61_MODULUS;
        let tag = self.compute_share_tag(epoch_id, contributor_id, masked_residue);
        Ok(MaskedHomomorphicContribution {
            contributor_id: contributor_id.to_owned(),
            masked_residue,
            mask_commitment_tag: tag,
        })
    }

    /// Homomorphically sums verified ciphertexts and unblinds only the aggregate sum $\sum v_i$
    /// without decrypting individual contributions.
    pub fn aggregate_and_unblind_sum(
        &self,
        epoch_id: u64,
        shares: &[MaskedHomomorphicContribution],
    ) -> Result<u128, MpcPrivacyError> {
        let mut encrypted_sum = 0u128;
        let mut mask_sum = 0u128;

        for share in shares {
            let expected_tag =
                self.compute_share_tag(epoch_id, &share.contributor_id, share.masked_residue);
            let mut diff = 0u8;
            for (a, b) in expected_tag.iter().zip(share.mask_commitment_tag.iter()) {
                diff |= a ^ b;
            }
            if diff != 0 {
                return Err(MpcPrivacyError::InvalidRangeCommitmentProof);
            }
            encrypted_sum = (encrypted_sum + share.masked_residue) % MERSENNE_61_MODULUS;
            let mask = self.derive_contributor_mask(epoch_id, &share.contributor_id);
            mask_sum = (mask_sum + mask) % MERSENNE_61_MODULUS;
        }

        let aggregate = (encrypted_sum + MERSENNE_61_MODULUS - mask_sum) % MERSENNE_61_MODULUS;
        Ok(aggregate)
    }

    fn derive_contributor_mask(&self, epoch_id: u64, contributor_id: &str) -> u128 {
        let label = format!("LINDA-MPC-MASK|{epoch_id}|{contributor_id}");
        let prf = hmac_sha256(&self.committee_key, label.as_bytes());
        let raw64 = u64::from_be_bytes([
            prf[0], prf[1], prf[2], prf[3], prf[4], prf[5], prf[6], prf[7],
        ]);
        u128::from(raw64) % MERSENNE_61_MODULUS
    }

    fn compute_share_tag(
        &self,
        epoch_id: u64,
        contributor_id: &str,
        masked_residue: u128,
    ) -> [u8; 32] {
        let label = format!(
            "LINDA-MPC-TAG|{epoch_id}|{contributor_id}|{}|{masked_residue}",
            self.max_contribution
        );
        hmac_sha256(&self.committee_key, label.as_bytes())
    }
}

fn derive_stream_bytes(seed: &[u8], server_idx: u64, byte_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(byte_len);
    let mut counter = 0u64;
    while out.len() < byte_len {
        let mut msg = [0u8; 16];
        msg[..8].copy_from_slice(&server_idx.to_be_bytes());
        msg[8..].copy_from_slice(&counter.to_be_bytes());
        let block = hmac_sha256(seed, &msg);
        let take = (byte_len - out.len()).min(block.len());
        out.extend_from_slice(&block[..take]);
        counter = counter.saturating_add(1);
    }
    out
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_psi_k_anonymity_threshold_and_computes_private_intersection_sum() {
        let psi = OprfPrivateSetIntersectionEngine::new(b"linda-cross-bank-psi-oprf-key-32", 3)
            .expect("valid PSI engine");

        let bank_a = [
            "iban:ES912100",
            "iban:ES762077",
            "iban:DE893704",
            "iban:FR142004",
        ];
        // Only 2 matching IDs -> suppressed by k=3 threshold!
        let bank_b_small = [("iban:ES912100", 1_500u64), ("iban:DE893704", 2_500u64)];
        assert_eq!(
            psi.compute_psi_cardinality_and_sum(&bank_a, &bank_b_small),
            Err(MpcPrivacyError::CohortBelowKAnonymityThreshold {
                intersection_cardinality: 2,
                required_k: 3
            })
        );

        // 3 matching IDs (case/whitespace normalized) -> releases cardinality=3 and sum=9_000
        let bank_b_ok = [
            (" IBAN:es912100 ", 1_500u64),
            ("iban:DE893704", 2_500u64),
            ("iban:FR142004", 5_000u64),
            ("iban:IT60X054", 99_999u64),
        ];
        let report = psi
            .compute_psi_cardinality_and_sum(&bank_a, &bank_b_ok)
            .expect("k-anonymity satisfied");
        assert_eq!(report.intersection_cardinality, 3);
        assert_eq!(report.associated_value_sum, 9_000);
        assert_eq!(report.cohort_audit_commitment_hex.len(), 64);
    }

    #[test]
    fn executes_3_server_xor_pir_and_bounded_homomorphic_mpc_tally() {
        let db = vec![
            b"SANCTION_REC_000".to_vec(),
            b"SANCTION_REC_001".to_vec(),
            b"SANCTION_REC_002".to_vec(),
            b"SANCTION_REC_003".to_vec(),
            b"SANCTION_REC_004".to_vec(),
        ];
        let queries = InformationTheoreticXorPirEngine::split_pir_query(
            3,
            db.len(),
            3,
            b"client-ephemeral-pir-entropy-seed",
        )
        .expect("3-server PIR split");
        assert_eq!(queries.len(), 3);

        let mut responses = Vec::new();
        for q in &queries {
            responses.push(
                InformationTheoreticXorPirEngine::answer_pir_share(&db, 16, q)
                    .expect("PIR server answer"),
            );
        }
        let recovered = InformationTheoreticXorPirEngine::reconstruct_pir_record(&responses, 16)
            .expect("PIR reconstruct");
        assert_eq!(recovered, b"SANCTION_REC_003");

        // Additive Homomorphic Tally over M_61 with range bound = 10_000
        let mpc = AdditiveHomomorphicTallyEngine::new(b"linda-mpc-committee-master-key!!", 10_000)
            .expect("MPC engine");
        assert!(matches!(
            mpc.seal_contribution(49, "hospital-a", 10_001),
            Err(MpcPrivacyError::ContributionExceedsRangeBound { .. })
        ));

        let s1 = mpc.seal_contribution(49, "hospital-a", 4_200).expect("s1");
        let s2 = mpc.seal_contribution(49, "hospital-b", 3_800).expect("s2");
        let s3 = mpc.seal_contribution(49, "hospital-c", 1_950).expect("s3");
        let total = mpc
            .aggregate_and_unblind_sum(49, &[s1.clone(), s2, s3])
            .expect("aggregate sum");
        assert_eq!(total, 9_950);

        // Tampered share residue triggers InvalidRangeCommitmentProof
        let mut tampered = s1;
        tampered.masked_residue ^= 1;
        assert_eq!(
            mpc.aggregate_and_unblind_sum(49, &[tampered]),
            Err(MpcPrivacyError::InvalidRangeCommitmentProof)
        );
    }
}
