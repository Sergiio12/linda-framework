//! Goodrich & Mitzenmacher (Allerton 2011) Invertible Bloom Lookup Table (`IbltSketch`).
//!
//! Enables bandwidth-minimal `O(d)` symmetric-difference set reconciliation between
//! geo-distributed replicas holding millions of SHA-256 digests that differ by only `d`
//! keys (`A \ B` and `B \ A`), without full state transfer or multi-RTT tree walks.

use crate::architecture::DomainError;

/// Number of partitioned SplitMix64 hash functions used by [`IbltSketch`].
pub const IBLT_HASH_COUNT: usize = 3;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn digest_hash_check(digest: &[u8; 32]) -> u64 {
    let mut acc = 0xD6E8_FEB8_6659_FD93_u64;
    for chunk in digest.as_chunks::<8>().0 {
        let mut word = [0_u8; 8];
        word.copy_from_slice(chunk);
        acc = splitmix64(acc ^ u64::from_le_bytes(word));
    }
    acc
}

#[inline]
fn partitioned_slots(digest: &[u8; 32], partition_len: usize) -> [usize; IBLT_HASH_COUNT] {
    let mut w0 = [0_u8; 8];
    let mut w1 = [0_u8; 8];
    let mut w2 = [0_u8; 8];
    w0.copy_from_slice(&digest[0..8]);
    w1.copy_from_slice(&digest[8..16]);
    w2.copy_from_slice(&digest[16..24]);

    let h0 = splitmix64(u64::from_le_bytes(w0) ^ 0x1111_2222_3333_4444);
    let h1 = splitmix64(u64::from_le_bytes(w1) ^ 0x5555_6666_7777_8888);
    let h2 = splitmix64(u64::from_le_bytes(w2) ^ 0x9999_AAAA_BBBB_CCCC);
    let p = partition_len as u64;
    [
        (h0 % p) as usize,
        partition_len + (h1 % p) as usize,
        (2 * partition_len) + (h2 % p) as usize,
    ]
}

/// Single signed XOR-accumulator cell inside an [`IbltSketch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IbltCell {
    pub count: i64,
    pub key_xor: [u8; 32],
    pub hash_check_xor: u64,
}

impl IbltCell {
    #[inline]
    fn apply(&mut self, sign: i64, digest: &[u8; 32], check: u64) {
        self.count = self.count.saturating_add(sign);
        for (dst, &src) in self.key_xor.iter_mut().zip(digest.iter()) {
            *dst ^= src;
        }
        self.hash_check_xor ^= check;
    }

    #[inline]
    fn subtract(&self, other: &Self) -> Self {
        let key_xor = std::array::from_fn(|i| self.key_xor[i] ^ other.key_xor[i]);
        Self {
            count: self.count - other.count,
            key_xor,
            hash_check_xor: self.hash_check_xor ^ other.hash_check_xor,
        }
    }

    #[inline]
    fn is_zero(&self) -> bool {
        self.count == 0 && self.hash_check_xor == 0 && self.key_xor == [0_u8; 32]
    }

    #[inline]
    fn is_pure(&self) -> bool {
        (self.count == 1 || self.count == -1)
            && digest_hash_check(&self.key_xor) == self.hash_check_xor
    }
}

/// Exact symmetric difference recovered by peeling `local.subtract(&remote)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetReconciliationDiff {
    /// Keys present in `local` (`A`) and absent in `remote` (`B`).
    pub local_only: Vec<[u8; 32]>,
    /// Keys present in `remote` (`B`) and absent in `local` (`A`).
    pub remote_only: Vec<[u8; 32]>,
}

/// Fixed-size Invertible Bloom Lookup Table over 32-byte (`SHA-256`) object/event digests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IbltSketch {
    cells: Vec<IbltCell>,
    partition_len: usize,
}

impl IbltSketch {
    /// Creates an empty `IbltSketch` whose total cell count is rounded up to a multiple of `3`.
    pub fn new(min_cells: usize) -> Result<Self, DomainError> {
        if !(3..=1_048_576).contains(&min_cells) {
            return Err(DomainError::validation(
                "invalid_iblt_cells",
                "IBLT `min_cells` must be within `3..=1048576`",
            ));
        }
        let partition_len = min_cells.div_ceil(IBLT_HASH_COUNT);
        let total = partition_len * IBLT_HASH_COUNT;
        Ok(Self {
            cells: vec![IbltCell::default(); total],
            partition_len,
        })
    }

    /// Total number of cells (`3 * partition_len`).
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Inserts a 32-byte digest (`+1`) into its `3` partitioned cells.
    pub fn insert(&mut self, digest: &[u8; 32]) {
        let check = digest_hash_check(digest);
        for slot in partitioned_slots(digest, self.partition_len) {
            self.cells[slot].apply(1, digest, check);
        }
    }

    /// Removes a 32-byte digest (`-1`) from its `3` partitioned cells.
    pub fn remove(&mut self, digest: &[u8; 32]) {
        let check = digest_hash_check(digest);
        for slot in partitioned_slots(digest, self.partition_len) {
            self.cells[slot].apply(-1, digest, check);
        }
    }

    /// Subtracts `remote` from `self` and peels all pure (`|count| == 1`) cells to recover `A \ B` & `B \ A`.
    pub fn reconcile_with(&self, remote: &Self) -> Result<SetReconciliationDiff, DomainError> {
        if self.partition_len != remote.partition_len {
            return Err(DomainError::validation(
                "iblt_dimension_mismatch",
                "Local and remote IBLT sketches must share identical cell dimensions",
            ));
        }
        let mut residual: Vec<IbltCell> = self
            .cells
            .iter()
            .zip(remote.cells.iter())
            .map(|(a, b)| a.subtract(b))
            .collect();

        let mut queue: Vec<usize> = residual
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.is_pure().then_some(i))
            .collect();

        let mut local_only = Vec::new();
        let mut remote_only = Vec::new();

        while let Some(idx) = queue.pop() {
            if !residual[idx].is_pure() {
                continue;
            }
            let sign = residual[idx].count;
            let key = residual[idx].key_xor;
            let check = residual[idx].hash_check_xor;
            if sign == 1 {
                local_only.push(key);
            } else {
                remote_only.push(key);
            }
            for slot in partitioned_slots(&key, self.partition_len) {
                residual[slot].apply(-sign, &key, check);
                if residual[slot].is_pure() {
                    queue.push(slot);
                }
            }
        }

        if residual.iter().any(|c| !c.is_zero()) {
            return Err(DomainError::conflict(
                "iblt_unpeelable_overflow",
                "Symmetric set difference exceeded IBLT peeling capacity; retry with larger sketch",
            ));
        }

        Ok(SetReconciliationDiff {
            local_only,
            remote_only,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest_for(id: u64) -> [u8; 32] {
        let mut out = [0_u8; 32];
        let mut s = id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for chunk in out.as_chunks_mut::<8>().0 {
            s = s.wrapping_add(0xBF58_476D_1CE4_E5B9);
            let z = (s ^ (s >> 29)).wrapping_mul(0x94D0_49BB_1331_11EB);
            chunk.copy_from_slice(&(z ^ (z >> 31)).to_le_bytes());
        }
        out
    }

    #[test]
    fn iblt_reconciles_large_replica_sets_transmitting_only_small_sketch() {
        let mut replica_a = IbltSketch::new(96).expect("valid 96-cell IBLT");
        let mut replica_b = IbltSketch::new(96).expect("valid 96-cell IBLT");
        assert_eq!(replica_a.cell_count(), 96);

        // Both replicas share 5,000 identical keys (`0..5000`)!
        for k in 0..5_000 {
            let d = digest_for(k);
            replica_a.insert(&d);
            replica_b.insert(&d);
        }
        // Replica A has 12 exclusive keys (`10_000..10_012`)
        let expected_a_only: Vec<[u8; 32]> = (10_000..10_012).map(digest_for).collect();
        for d in &expected_a_only {
            replica_a.insert(d);
        }
        // Replica B has 9 exclusive keys (`20_000..20_009`)
        let expected_b_only: Vec<[u8; 32]> = (20_000..20_009).map(digest_for).collect();
        for d in &expected_b_only {
            replica_b.insert(d);
        }

        let mut diff = replica_a
            .reconcile_with(&replica_b)
            .expect("96 cells easily peel d=21 symmetric difference");
        diff.local_only.sort_unstable();
        diff.remote_only.sort_unstable();

        let mut exp_a = expected_a_only;
        let mut exp_b = expected_b_only;
        exp_a.sort_unstable();
        exp_b.sort_unstable();
        assert_eq!(diff.local_only, exp_a);
        assert_eq!(diff.remote_only, exp_b);
    }

    #[test]
    fn iblt_detects_unpeelable_overflow_and_supports_key_removal() {
        let mut small_a = IbltSketch::new(9).expect("9-cell IBLT");
        let small_b = IbltSketch::new(9).expect("9-cell IBLT");
        let transient = digest_for(999);
        small_a.insert(&transient);
        small_a.remove(&transient);
        let empty_diff = small_a.reconcile_with(&small_b).expect("cancelled key");
        assert!(empty_diff.local_only.is_empty() && empty_diff.remote_only.is_empty());

        // Overload 9-cell IBLT with 50 distinct keys -> must report Conflict rather than silent loss
        for i in 1..=50 {
            small_a.insert(&digest_for(i));
        }
        assert!(small_a.reconcile_with(&small_b).is_err());
        assert!(IbltSketch::new(0).is_err());
    }
}
