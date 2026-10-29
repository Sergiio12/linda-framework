//! RFC 6962 Domain-Separated SHA-256 Merkle Tree Anti-Entropy & Inclusion Proof Engine
//! (`linda_core::merkle_antientropy`).
//!
//! Synchronizes partitioned/replicated state across cluster nodes in $O(k \log N)$ network
//! comparisons: leaves hash `SHA256(0x00 || bucket_digest)` and internal nodes hash
//! `SHA256(0x01 || left || right)`, preventing second-preimage tree-height attacks while
//! pinpointing divergent key-range buckets and generating compact inclusion proofs.

use std::sync::RwLock;

use crate::architecture::DomainError;
use crate::webhook::sha256;

/// One sibling step along a bottom-up [`MerkleInclusionProof`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProofSiblingStep {
    pub sibling_hash: [u8; 32],
    /// `true` if `sibling_hash` sits on the left (`H(0x01 || sibling || current)`).
    pub sibling_is_left: bool,
}

/// Compact $O(\log N)$ cryptographic inclusion proof for a key-range bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleInclusionProof {
    pub bucket_index: usize,
    pub leaf_payload_digest: [u8; 32],
    pub steps: Vec<ProofSiblingStep>,
}

fn leaf_domain_hash(payload_digest: &[u8; 32]) -> [u8; 32] {
    let mut buf = [0u8; 33];
    buf[0] = 0x00;
    buf[1..33].copy_from_slice(payload_digest);
    sha256(&buf)
}

fn internal_domain_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut buf = [0u8; 65];
    buf[0] = 0x01;
    buf[1..33].copy_from_slice(left);
    buf[33..65].copy_from_slice(right);
    sha256(&buf)
}

fn hex_encode_32(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Clean Architecture port for replica anti-entropy comparison and Merkle proof verification.
pub trait AntiEntropyPort: Send + Sync {
    fn update_bucket(
        &self,
        bucket_index: usize,
        state_bytes: &[u8],
    ) -> Result<[u8; 32], DomainError>;
    fn root_hash(&self) -> [u8; 32];
    fn root_hash_hex(&self) -> String;
    fn prove_bucket(&self, bucket_index: usize) -> Result<MerkleInclusionProof, DomainError>;
}

struct MerkleState {
    nodes: Vec<[u8; 32]>,
    leaf_digests: Vec<[u8; 32]>,
}

/// Thread-safe power-of-two SHA-256 Merkle anti-entropy tree.
pub struct MerkleAntiEntropyTree {
    bucket_count: usize,
    state: RwLock<MerkleState>,
}

impl MerkleAntiEntropyTree {
    pub fn new(bucket_count: usize) -> Result<Self, DomainError> {
        if !(2..=65_536).contains(&bucket_count) || !bucket_count.is_power_of_two() {
            return Err(DomainError::validation(
                "merkle.invalid_bucket_count",
                "Merkle bucket_count must be a power of two in 2..=65536",
            ));
        }
        let empty_digest = sha256(b"");
        let empty_leaf = leaf_domain_hash(&empty_digest);
        let mut nodes = vec![[0u8; 32]; bucket_count * 2];
        for slot in &mut nodes[bucket_count..bucket_count * 2] {
            *slot = empty_leaf;
        }
        for idx in (1..bucket_count).rev() {
            nodes[idx] = internal_domain_hash(&nodes[idx * 2], &nodes[idx * 2 + 1]);
        }
        Ok(Self {
            bucket_count,
            state: RwLock::new(MerkleState {
                nodes,
                leaf_digests: vec![empty_digest; bucket_count],
            }),
        })
    }

    #[must_use]
    pub const fn bucket_count(&self) -> usize {
        self.bucket_count
    }

    /// Pinpoints every divergent leaf bucket between `self` and `peer` by pruning matching subtrees.
    #[must_use]
    pub fn diff_divergent_buckets(&self, peer: &Self) -> Vec<usize> {
        if self.bucket_count != peer.bucket_count {
            return (0..self.bucket_count.max(peer.bucket_count)).collect();
        }
        let local = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let remote = peer
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let mut divergent = Vec::new();
        let mut stack = vec![1usize];
        while let Some(idx) = stack.pop() {
            if local.nodes[idx] == remote.nodes[idx] {
                continue;
            }
            if idx >= self.bucket_count {
                divergent.push(idx - self.bucket_count);
            } else {
                // Push right first so left is popped first (ascending order!).
                stack.push(idx * 2 + 1);
                stack.push(idx * 2);
            }
        }
        divergent
    }

    /// Verifies an RFC 6962 domain-separated [`MerkleInclusionProof`] against `expected_root`.
    #[must_use]
    pub fn verify_proof(proof: &MerkleInclusionProof, expected_root: &[u8; 32]) -> bool {
        let mut current = leaf_domain_hash(&proof.leaf_payload_digest);
        for step in &proof.steps {
            current = if step.sibling_is_left {
                internal_domain_hash(&step.sibling_hash, &current)
            } else {
                internal_domain_hash(&current, &step.sibling_hash)
            };
        }
        &current == expected_root
    }
}

impl AntiEntropyPort for MerkleAntiEntropyTree {
    fn update_bucket(
        &self,
        bucket_index: usize,
        state_bytes: &[u8],
    ) -> Result<[u8; 32], DomainError> {
        if bucket_index >= self.bucket_count {
            return Err(DomainError::validation(
                "merkle.bucket_out_of_range",
                format!(
                    "bucket_index {bucket_index} exceeds bucket_count {}",
                    self.bucket_count
                ),
            ));
        }
        let digest = sha256(state_bytes);
        let leaf = leaf_domain_hash(&digest);
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.leaf_digests[bucket_index] = digest;
        let mut idx = self.bucket_count + bucket_index;
        guard.nodes[idx] = leaf;
        while idx > 1 {
            idx /= 2;
            guard.nodes[idx] =
                internal_domain_hash(&guard.nodes[idx * 2], &guard.nodes[idx * 2 + 1]);
        }
        Ok(guard.nodes[1])
    }

    fn root_hash(&self) -> [u8; 32] {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nodes[1]
    }

    fn root_hash_hex(&self) -> String {
        hex_encode_32(&self.root_hash())
    }

    fn prove_bucket(&self, bucket_index: usize) -> Result<MerkleInclusionProof, DomainError> {
        if bucket_index >= self.bucket_count {
            return Err(DomainError::validation(
                "merkle.bucket_out_of_range",
                "bucket_index out of range for Merkle inclusion proof",
            ));
        }
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut steps = Vec::new();
        let mut idx = self.bucket_count + bucket_index;
        while idx > 1 {
            let sibling_is_left = idx % 2 == 1;
            let sibling_idx = if sibling_is_left { idx - 1 } else { idx + 1 };
            steps.push(ProofSiblingStep {
                sibling_hash: guard.nodes[sibling_idx],
                sibling_is_left,
            });
            idx /= 2;
        }
        Ok(MerkleInclusionProof {
            bucket_index,
            leaf_payload_digest: guard.leaf_digests[bucket_index],
            steps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merkle_tree_pinpoints_divergent_replica_buckets_in_logarithmic_comparisons() {
        assert!(MerkleAntiEntropyTree::new(6).is_err());
        let node_a = MerkleAntiEntropyTree::new(8).expect("8-bucket tree");
        let node_b = MerkleAntiEntropyTree::new(8).expect("8-bucket tree");

        for b in 0..8 {
            let v = format!("bucket-{b}-v1");
            node_a.update_bucket(b, v.as_bytes()).unwrap();
            node_b.update_bucket(b, v.as_bytes()).unwrap();
        }
        assert_eq!(node_a.root_hash(), node_b.root_hash());
        assert_eq!(node_a.root_hash_hex().len(), 64);
        assert!(node_a.diff_divergent_buckets(&node_b).is_empty());

        node_b.update_bucket(2, b"bucket-2-mutated").unwrap();
        node_b.update_bucket(7, b"bucket-7-mutated").unwrap();
        assert_eq!(node_a.diff_divergent_buckets(&node_b), vec![2, 7]);
    }

    #[test]
    fn generates_and_verifies_rfc6962_domain_separated_inclusion_proofs() {
        let tree = MerkleAntiEntropyTree::new(4).unwrap();
        tree.update_bucket(0, b"shard-0").unwrap();
        tree.update_bucket(1, b"shard-1").unwrap();
        tree.update_bucket(2, b"shard-2").unwrap();
        let root = tree.update_bucket(3, b"shard-3").unwrap();

        let mut proof = tree.prove_bucket(2).unwrap();
        assert_eq!(proof.steps.len(), 2);
        assert!(MerkleAntiEntropyTree::verify_proof(&proof, &root));

        proof.leaf_payload_digest[0] ^= 0xFF;
        assert!(!MerkleAntiEntropyTree::verify_proof(&proof, &root));
    }
}
