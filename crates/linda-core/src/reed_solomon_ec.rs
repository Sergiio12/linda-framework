//! Systematic Galois Field $\text{GF}(2^8)$ Reed-Solomon Erasure Coding (`k + m`)
//! (`reed_solomon_ec`).
//!
//! Uses primitive polynomial $x^8 + x^4 + x^3 + x^2 + 1$ (`0x11D`), systematic Cauchy parity
//! rows, and Gauss-Jordan $\text{GF}(2^8)$ matrix inversion so any `k` out of `k + m` shards
//! reconstruct the exact payload with zero external crates.

use crate::architecture::DomainError;

const GF256_POLY: u16 = 0x11D;

#[inline]
const fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0_u8;
    let mut i = 0;
    while i < 8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= (GF256_POLY & 0xFF) as u8;
        }
        b >>= 1;
        i += 1;
    }
    p
}

#[inline]
const fn gf_inv(a: u8) -> u8 {
    // By Fermat's Little Theorem in GF(2^8)*, a^254 = a^-1 for a != 0.
    if a == 0 {
        return 0;
    }
    let mut res = 1_u8;
    let mut base = a;
    let mut exp = 254_u8;
    while exp > 0 {
        if (exp & 1) != 0 {
            res = gf_mul(res, base);
        }
        base = gf_mul(base, base);
        exp >>= 1;
    }
    res
}

/// Systematic $\text{GF}(2^8)$ Reed-Solomon `(data_shards + parity_shards)` codec.
#[derive(Clone, Debug)]
pub struct ReedSolomonCodec {
    data_shards: usize,
    parity_shards: usize,
    generator: Vec<Vec<u8>>, // (k + m) x k systematic Cauchy matrix
}

impl ReedSolomonCodec {
    /// Creates a systematic Reed-Solomon `(k, m)` codec (`k` in `2..=64`, `m` in `1..=32`, `k + m <= 96`).
    pub fn new(data_shards: usize, parity_shards: usize) -> Result<Self, DomainError> {
        if !(2..=64).contains(&data_shards)
            || !(1..=32).contains(&parity_shards)
            || data_shards + parity_shards > 96
        {
            return Err(DomainError::validation(
                "invalid_reed_solomon_dimensions",
                "data_shards must be in 2..=64, parity_shards in 1..=32, and k + m <= 96",
            ));
        }
        let total = data_shards + parity_shards;
        let mut generator = vec![vec![0_u8; data_shards]; total];
        for (r, row) in generator.iter_mut().enumerate().take(data_shards) {
            row[r] = 1;
        }
        // Cauchy parity rows: C[i, j] = 1 / ((k + i) ^ j) in GF(2^8), disjoint x_i in [k..k+m) and y_j in [0..k)
        for i in 0..parity_shards {
            let x_i = (data_shards + i) as u8;
            for j in 0..data_shards {
                let y_j = j as u8;
                generator[data_shards + i][j] = gf_inv(x_i ^ y_j);
            }
        }
        Ok(Self {
            data_shards,
            parity_shards,
            generator,
        })
    }

    #[must_use]
    pub const fn data_shards(&self) -> usize {
        self.data_shards
    }

    #[must_use]
    pub const fn parity_shards(&self) -> usize {
        self.parity_shards
    }

    #[must_use]
    pub const fn total_shards(&self) -> usize {
        self.data_shards + self.parity_shards
    }

    /// Splits `payload` into `k` equal-length data shards + `m` Cauchy $\text{GF}(2^8)$ parity shards.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<Vec<u8>>, DomainError> {
        if payload.is_empty() {
            return Err(DomainError::validation(
                "empty_erasure_payload",
                "payload must contain at least 1 byte",
            ));
        }
        let shard_len = payload.len().div_ceil(self.data_shards);
        let total = self.total_shards();
        let mut shards = vec![vec![0_u8; shard_len]; total];

        for (idx, &byte) in payload.iter().enumerate() {
            let d_idx = idx / shard_len;
            let offset = idx % shard_len;
            shards[d_idx][offset] = byte;
        }

        for p in 0..self.parity_shards {
            let row = &self.generator[self.data_shards + p];
            let mut parity_buf = vec![0_u8; shard_len];
            for (d, &coeff) in row.iter().enumerate() {
                let data_slice = &shards[d];
                for (dst, &src) in parity_buf.iter_mut().zip(data_slice.iter()) {
                    *dst ^= gf_mul(coeff, src);
                }
            }
            shards[self.data_shards + p] = parity_buf;
        }
        Ok(shards)
    }

    /// Reconstructs the exact `original_len`-byte payload from `shards` (`None` = lost shard/AZ)
    /// provided at least `k` shards remain intact.
    pub fn reconstruct(
        &self,
        shards: &[Option<Vec<u8>>],
        original_len: usize,
    ) -> Result<Vec<u8>, DomainError> {
        if shards.len() != self.total_shards() || original_len == 0 {
            return Err(DomainError::validation(
                "invalid_erasure_stripe",
                "shards slice length must equal k + m and original_len >= 1",
            ));
        }
        let mut surviving_indices = Vec::with_capacity(self.data_shards);
        let mut shard_len_opt: Option<usize> = None;

        for (idx, slot) in shards.iter().enumerate() {
            if let Some(bytes) = slot {
                match shard_len_opt {
                    None => shard_len_opt = Some(bytes.len()),
                    Some(expected) if expected != bytes.len() => {
                        return Err(DomainError::validation(
                            "mismatched_shard_length",
                            "all surviving shards must share equal byte length",
                        ));
                    }
                    Some(_) => {}
                }
                if surviving_indices.len() < self.data_shards {
                    surviving_indices.push(idx);
                }
            }
        }

        if surviving_indices.len() < self.data_shards {
            return Err(DomainError::conflict(
                "erasure_insufficient_shards",
                format!(
                    "need at least {} surviving shards to reconstruct, found {}",
                    self.data_shards,
                    surviving_indices.len()
                ),
            ));
        }
        let shard_len = shard_len_opt.unwrap_or(0);
        if shard_len * self.data_shards < original_len {
            return Err(DomainError::validation(
                "invalid_erasure_original_len",
                "original_len exceeds total capacity of k data shards",
            ));
        }

        let sub_matrix: Vec<Vec<u8>> = surviving_indices
            .iter()
            .map(|&r| self.generator[r].clone())
            .collect();
        let inv_matrix = invert_gf256_matrix(&sub_matrix)?;

        let mut out = Vec::with_capacity(self.data_shards * shard_len);
        for inv_row in &inv_matrix {
            let mut recovered_data_shard = vec![0_u8; shard_len];
            for (col, &coeff) in inv_row.iter().enumerate() {
                if coeff == 0 {
                    continue;
                }
                let Some(src_shard) = shards[surviving_indices[col]].as_ref() else {
                    return Err(DomainError::validation(
                        "ec.missing_shard",
                        "surviving shard missing during Reed-Solomon decode",
                    ));
                };
                for (dst, &src) in recovered_data_shard.iter_mut().zip(src_shard.iter()) {
                    *dst ^= gf_mul(coeff, src);
                }
            }
            out.extend_from_slice(&recovered_data_shard);
        }
        out.truncate(original_len);
        Ok(out)
    }
}

fn invert_gf256_matrix(matrix: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, DomainError> {
    let n = matrix.len();
    let mut aug = vec![vec![0_u8; 2 * n]; n];
    for r in 0..n {
        aug[r][..n].copy_from_slice(&matrix[r]);
        aug[r][n + r] = 1;
    }

    for col in 0..n {
        let Some(pivot) = (col..n).find(|&r| aug[r][col] != 0) else {
            return Err(DomainError::conflict(
                "singular_gf256_matrix",
                "Cauchy submatrix unexpectedly singular",
            ));
        };
        aug.swap(col, pivot);

        let inv_diag = gf_inv(aug[col][col]);
        for val in &mut aug[col] {
            *val = gf_mul(*val, inv_diag);
        }

        let pivot_row = aug[col].clone();
        for (r, row) in aug.iter_mut().enumerate() {
            if r == col || row[col] == 0 {
                continue;
            }
            let factor = row[col];
            for (cell, &p_cell) in row.iter_mut().zip(pivot_row.iter()) {
                *cell ^= gf_mul(factor, p_cell);
            }
        }
    }

    Ok(aug.into_iter().map(|row| row[n..].to_vec()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reed_solomon_6_plus_3_recovers_exact_payload_after_simultaneous_three_az_loss() {
        let codec = ReedSolomonCodec::new(6, 3).expect("RS(6,3)");
        let payload =
            b"Linda Enterprise Cold-Tier SSTable Block #4096 with Reed-Solomon GF(2^8) Erasure Coding!";
        let shards = codec.encode(payload).expect("encode RS(6,3)");
        assert_eq!(shards.len(), 9);

        // Simulate catastrophic loss of 2 data shards (0, 4) and 1 parity shard (7) -> 3 erasures!
        let mut degraded: Vec<Option<Vec<u8>>> = shards.into_iter().map(Some).collect();
        degraded[0] = None;
        degraded[4] = None;
        degraded[7] = None;

        let recovered = codec
            .reconstruct(&degraded, payload.len())
            .expect("reconstruct from 6 surviving shards");
        assert_eq!(recovered.as_slice(), payload);
    }

    #[test]
    fn reed_solomon_rejects_excessive_erasures_beyond_parity_budget_and_invalid_dimensions() {
        let codec = ReedSolomonCodec::new(4, 2).expect("RS(4,2)");
        let payload = vec![0xAB_u8; 257];
        let shards = codec.encode(&payload).expect("encode");
        let mut lost_three: Vec<Option<Vec<u8>>> = shards.into_iter().map(Some).collect();
        lost_three[0] = None;
        lost_three[1] = None;
        lost_three[2] = None;

        let err = codec
            .reconstruct(&lost_three, payload.len())
            .expect_err("3 erasures exceed m=2 parity budget");
        assert_eq!(err.code(), "erasure_insufficient_shards");
        assert!(ReedSolomonCodec::new(1, 2).is_err());
        assert!(ReedSolomonCodec::new(4, 0).is_err());
    }
}
