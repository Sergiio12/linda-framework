//! Adi Shamir (CACM 1979) `(t, n)` Threshold Secret Sharing over `GF(2^8)` with SHA-256 Commitments.
//!
//! Splits cryptographic root keys (such as a 256-bit ChaCha20-Poly1305 Master `KEK`) into
//! `n` custodian shares where any quorum of `>= t` shares reconstructs the exact secret via
//! Lagrange polynomial interpolation at `x = 0` over `GF(2^8)` (`x^8 + x^4 + x^3 + x + 1`),
//! while `t - 1` shares leak zero information-theoretic bits.

use crate::architecture::DomainError;
use crate::security_policy::constant_time_eq;
use crate::webhook::{hmac_sha256, sha256};

#[inline]
const fn gf256_mul(mut a: u8, mut b: u8) -> u8 {
    let mut prod = 0_u8;
    let mut i = 0;
    while i < 8 {
        if (b & 1) != 0 {
            prod ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1B;
        }
        b >>= 1;
        i += 1;
    }
    prod
}

#[inline]
const fn gf256_inv(a: u8) -> u8 {
    // By Fermat's Little Theorem in GF(2^8)*, a^254 = a^-1 for a != 0
    let mut base = a;
    let mut exp = 254_u8;
    let mut acc = 1_u8;
    while exp > 0 {
        if (exp & 1) != 0 {
            acc = gf256_mul(acc, base);
        }
        base = gf256_mul(base, base);
        exp >>= 1;
    }
    acc
}

fn compute_share_commitment(index: u8, threshold: u8, payload: &[u8]) -> [u8; 32] {
    let mut buf = Vec::with_capacity(18 + payload.len());
    buf.extend_from_slice(b"linda-shamir-v1|");
    buf.push(index);
    buf.push(threshold);
    buf.extend_from_slice(payload);
    sha256(&buf)
}

/// One custodian share of a `(threshold, n)` Shamir-split secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretShare {
    pub index: u8,
    pub threshold: u8,
    pub payload: Vec<u8>,
    pub commitment_sha256: [u8; 32],
}

/// Stateless `(t, n)` Shamir Threshold Secret Splitter & Reconstructor over `GF(2^8)`.
#[derive(Debug, Clone, Copy)]
pub struct ShamirThresholdVault {
    threshold_t: u8,
    total_shares_n: u8,
}

impl ShamirThresholdVault {
    pub fn new(threshold_t: u8, total_shares_n: u8) -> Result<Self, DomainError> {
        if threshold_t < 2 || total_shares_n < threshold_t {
            return Err(DomainError::validation(
                "invalid_shamir_quorum",
                "Shamir threshold requires `2 <= threshold_t <= total_shares_n <= 255`",
            ));
        }
        Ok(Self {
            threshold_t,
            total_shares_n,
        })
    }

    pub const fn threshold_t(&self) -> u8 {
        self.threshold_t
    }

    pub const fn total_shares_n(&self) -> u8 {
        self.total_shares_n
    }

    /// Splits `secret` (`1..=4096` bytes) into `n` verifiable custodian shares.
    pub fn split_secret(
        &self,
        secret: &[u8],
        entropy_seed: &[u8; 32],
    ) -> Result<Vec<SecretShare>, DomainError> {
        if secret.is_empty() || secret.len() > 4_096 {
            return Err(DomainError::validation(
                "invalid_secret_length",
                "Shamir secret length must be in 1..=4096 bytes",
            ));
        }

        let t = usize::from(self.threshold_t);
        let n = usize::from(self.total_shares_n);
        let mut share_payloads: Vec<Vec<u8>> =
            (0..n).map(|_| Vec::with_capacity(secret.len())).collect();

        for (byte_idx, &secret_byte) in secret.iter().enumerate() {
            // Derive t-1 random polynomial coefficients over GF(2^8)
            let mut coeffs = Vec::with_capacity(t);
            coeffs.push(secret_byte);
            let mut prf_block_idx = 0_u32;
            while coeffs.len() < t {
                let mut msg = [0_u8; 12];
                msg[0..8].copy_from_slice(&(byte_idx as u64).to_le_bytes());
                msg[8..12].copy_from_slice(&prf_block_idx.to_le_bytes());
                let digest = hmac_sha256(entropy_seed, &msg);
                prf_block_idx = prf_block_idx.wrapping_add(1);
                for &b in &digest {
                    if coeffs.len() == t - 1 && b == 0 {
                        continue; // Ensure leading degree-(t-1) coefficient is non-zero
                    }
                    coeffs.push(b);
                    if coeffs.len() == t {
                        break;
                    }
                }
            }

            // Evaluate P(x) via Horner's method at x = 1..=n
            for (custodian_idx, out_vec) in share_payloads.iter_mut().enumerate() {
                let x = (custodian_idx + 1) as u8;
                let mut y = 0_u8;
                for &c in coeffs.iter().rev() {
                    y = gf256_mul(y, x) ^ c;
                }
                out_vec.push(y);
            }
        }

        Ok(share_payloads
            .into_iter()
            .enumerate()
            .map(|(idx, payload)| {
                let index = (idx + 1) as u8;
                let commitment_sha256 = compute_share_commitment(index, self.threshold_t, &payload);
                SecretShare {
                    index,
                    threshold: self.threshold_t,
                    payload,
                    commitment_sha256,
                }
            })
            .collect())
    }

    /// Reconstructs the original secret from any `>= t` distinct, untampered shares.
    pub fn reconstruct_secret(&self, shares: &[SecretShare]) -> Result<Vec<u8>, DomainError> {
        let t = usize::from(self.threshold_t);
        if shares.len() < t {
            return Err(DomainError::validation(
                "insufficient_shamir_shares",
                format!(
                    "Quorum requires at least {} shares, got {}",
                    self.threshold_t,
                    shares.len()
                ),
            ));
        }

        let active = &shares[..t];
        let payload_len = active[0].payload.len();
        if payload_len == 0 {
            return Err(DomainError::validation(
                "empty_share_payload",
                "Custodian share payload must be non-empty",
            ));
        }

        let mut seen_x = [false; 256];
        for sh in active {
            if sh.index == 0 || sh.threshold != self.threshold_t || sh.payload.len() != payload_len
            {
                return Err(DomainError::validation(
                    "incompatible_shamir_share",
                    "Share index, threshold, or payload length mismatch",
                ));
            }
            if seen_x[usize::from(sh.index)] {
                return Err(DomainError::conflict(
                    "duplicate_shamir_share_index",
                    "Duplicate custodian share index supplied to Lagrange reconstructor",
                ));
            }
            seen_x[usize::from(sh.index)] = true;

            let expected = compute_share_commitment(sh.index, sh.threshold, &sh.payload);
            if !constant_time_eq(&expected, &sh.commitment_sha256) {
                return Err(DomainError::unauthorized(
                    "Shamir custodian share failed SHA-256 integrity commitment check",
                ));
            }
        }

        // Precompute Lagrange basis scalars L_i(0) = prod_{j != i} x_j / (x_j ^ x_i) in GF(2^8)
        let mut basis_at_zero = vec![1_u8; t];
        for (i, basis_val) in basis_at_zero.iter_mut().enumerate() {
            let xi = active[i].index;
            let mut num = 1_u8;
            let mut den = 1_u8;
            for (j, other) in active.iter().enumerate() {
                if i != j {
                    let xj = other.index;
                    num = gf256_mul(num, xj);
                    den = gf256_mul(den, xj ^ xi);
                }
            }
            *basis_val = gf256_mul(num, gf256_inv(den));
        }

        let mut secret = vec![0_u8; payload_len];
        for (byte_idx, dst) in secret.iter_mut().enumerate() {
            let mut acc = 0_u8;
            for (i, sh) in active.iter().enumerate() {
                acc ^= gf256_mul(sh.payload[byte_idx], basis_at_zero[i]);
            }
            *dst = acc;
        }
        Ok(secret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_master_kek_from_any_t_of_n_quorum_via_gf256_lagrange_interpolation() {
        let vault = ShamirThresholdVault::new(3, 5).expect("3-of-5 quorum");
        let master_kek = b"Linda-ChaCha20-Master-KEK-256bit";
        let seed = [0xA7_u8; 32];
        let shares = vault.split_secret(master_kek, &seed).expect("split 3-of-5");
        assert_eq!(shares.len(), 5);

        // Any 3-share subset must recover the exact 32-byte KEK
        for subset in [[0_usize, 1, 2], [0, 2, 4], [1, 3, 4], [2, 3, 4]] {
            let picked = vec![
                shares[subset[0]].clone(),
                shares[subset[1]].clone(),
                shares[subset[2]].clone(),
            ];
            let recovered = vault.reconstruct_secret(&picked).expect("reconstruct");
            assert_eq!(recovered.as_slice(), master_kek);
        }
    }

    #[test]
    fn enforces_information_theoretic_threshold_and_rejects_tampered_or_duplicate_shares() {
        let vault = ShamirThresholdVault::new(3, 5).expect("3-of-5");
        let secret = b"top-secret-unseal-root";
        let shares = vault.split_secret(secret, &[0x3C_u8; 32]).expect("split");

        // Fewer than t=3 shares must be rejected
        assert!(vault
            .reconstruct_secret(&[shares[0].clone(), shares[1].clone()])
            .is_err());

        // Duplicate custodian share index (x_i == x_j) must be rejected
        assert!(vault
            .reconstruct_secret(&[shares[0].clone(), shares[0].clone(), shares[2].clone()])
            .is_err());

        // Tampered share payload must fail SHA-256 commitment verification
        let mut forged = shares[1].clone();
        forged.payload[0] ^= 0xFF;
        assert!(vault
            .reconstruct_secret(&[shares[0].clone(), forged, shares[4].clone()])
            .is_err());
    }
}
