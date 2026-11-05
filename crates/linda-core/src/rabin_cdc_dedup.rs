//! FastCDC Gear-Hash Content-Defined Chunking & Content-Addressed Deduplication Engine
//! (Xia et al., *USENIX ATC 2016* — `rabin_cdc_dedup`).
//!
//! Uses a deterministic 256-entry 64-bit SplitMix64 Gear rolling hash table with two-level
//! normalized masks (`mask_short` before `avg_chunk_bytes`, `mask_long` after `avg_chunk_bytes`)
//! so byte insertions or deletions resynchronize chunk boundaries without shifting downstream
//! data, paired with a FIPS 180-4 SHA-256 content-addressed deduplication store.

use std::collections::BTreeMap;
use std::sync::RwLock;

use crate::architecture::DomainError;

const fn build_gear_table() -> [u64; 256] {
    let mut table = [0_u64; 256];
    let mut state: u64 = 0x243F_6A88_85A3_08D3;
    let mut i = 0;
    while i < 256 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        table[i] = z ^ (z >> 31);
        i += 1;
    }
    table
}

const GEAR_TABLE: [u64; 256] = build_gear_table();

/// Descriptor of one variable-size Content-Defined Chunk (`FastCDC`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkDescriptor {
    pub offset: usize,
    pub length: usize,
    pub sha256_hex: String,
}

/// Content-addressed deduplication manifest reconstructing an arbitrary byte stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeduplicationRecipe {
    pub object_key: String,
    pub logical_bytes: usize,
    pub chunk_hashes: Vec<String>,
}

/// Gear-hash two-level normalized Content-Defined Chunker (`FastCDC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FastCdcChunker {
    min_chunk_bytes: usize,
    avg_chunk_bytes: usize,
    max_chunk_bytes: usize,
    mask_short: u64,
    mask_long: u64,
}

impl FastCdcChunker {
    /// Creates a validated [`FastCdcChunker`] (`min >= 64`, `avg` power-of-two in `128..=1_048_576`,
    /// `min < avg < max <= 16_777_216`).
    pub fn new(
        min_chunk_bytes: usize,
        avg_chunk_bytes: usize,
        max_chunk_bytes: usize,
    ) -> Result<Self, DomainError> {
        if min_chunk_bytes < 64
            || !(128..=1_048_576).contains(&avg_chunk_bytes)
            || !avg_chunk_bytes.is_power_of_two()
            || min_chunk_bytes >= avg_chunk_bytes
            || avg_chunk_bytes >= max_chunk_bytes
            || max_chunk_bytes > 16_777_216
        {
            return Err(DomainError::validation(
                "fastcdc.invalid_bounds",
                "Expected 64 <= min < avg (power-of-two in 128..=1048576) < max <= 16777216",
            ));
        }
        let bits = avg_chunk_bytes.trailing_zeros();
        let bits_short = (bits + 1).min(30);
        let bits_long = bits.saturating_sub(1).max(4);
        // Spread effective mask bits across high Gear bits for uniform avalanche.
        let mask_short = (!0_u64) << (64 - bits_short);
        let mask_long = (!0_u64) << (64 - bits_long);
        Ok(Self {
            min_chunk_bytes,
            avg_chunk_bytes,
            max_chunk_bytes,
            mask_short,
            mask_long,
        })
    }

    pub const fn avg_chunk_bytes(&self) -> usize {
        self.avg_chunk_bytes
    }

    /// Splits `payload` into variable-size content-defined chunks whose cut points resynchronize
    /// automatically after prefix/middle byte insertions.
    pub fn chunk_slice(&self, payload: &[u8]) -> Vec<ChunkDescriptor> {
        if payload.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut offset = 0;
        let total = payload.len();

        while offset < total {
            let remaining = total - offset;
            let cut =
                self.next_cut_point(&payload[offset..offset + remaining.min(self.max_chunk_bytes)]);
            let slice = &payload[offset..offset + cut];
            out.push(ChunkDescriptor {
                offset,
                length: cut,
                sha256_hex: sha256_hex_digest(slice),
            });
            offset += cut;
        }
        out
    }

    fn next_cut_point(&self, window: &[u8]) -> usize {
        let n = window.len();
        if n <= self.min_chunk_bytes {
            return n;
        }
        let mut fp: u64 = 0;
        let center = self.avg_chunk_bytes.min(n);

        for (idx, &b) in window[self.min_chunk_bytes..center].iter().enumerate() {
            fp = (fp << 1).wrapping_add(GEAR_TABLE[usize::from(b)]);
            if (fp & self.mask_short) == 0 {
                return self.min_chunk_bytes + idx + 1;
            }
        }
        for (idx, &b) in window[center..n].iter().enumerate() {
            fp = (fp << 1).wrapping_add(GEAR_TABLE[usize::from(b)]);
            if (fp & self.mask_long) == 0 {
                return center + idx + 1;
            }
        }
        n
    }
}

#[derive(Debug, Default)]
struct StoreInner {
    chunks: BTreeMap<String, Vec<u8>>,
    logical_ingested_bytes: usize,
}

/// Thread-safe content-addressed chunk store tracking physical vs logical deduplication savings.
#[derive(Debug, Default)]
pub struct ContentAddressedChunkStore {
    inner: RwLock<StoreInner>,
}

impl ContentAddressedChunkStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ingest_object(
        &self,
        chunker: &FastCdcChunker,
        object_key: &str,
        payload: &[u8],
    ) -> Result<DeduplicationRecipe, DomainError> {
        let key = object_key.trim();
        if key.is_empty() || key.len() > 256 {
            return Err(DomainError::validation(
                "fastcdc.invalid_object_key",
                "Object key must be 1..=256 non-blank characters",
            ));
        }
        let descriptors = chunker.chunk_slice(payload);
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut hashes = Vec::with_capacity(descriptors.len());
        for desc in descriptors {
            let chunk_bytes = &payload[desc.offset..desc.offset + desc.length];
            guard
                .chunks
                .entry(desc.sha256_hex.clone())
                .or_insert_with(|| chunk_bytes.to_vec());
            hashes.push(desc.sha256_hex);
        }
        guard.logical_ingested_bytes = guard.logical_ingested_bytes.saturating_add(payload.len());
        Ok(DeduplicationRecipe {
            object_key: key.to_owned(),
            logical_bytes: payload.len(),
            chunk_hashes: hashes,
        })
    }

    pub fn reconstruct_object(&self, recipe: &DeduplicationRecipe) -> Result<Vec<u8>, DomainError> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut out = Vec::with_capacity(recipe.logical_bytes);
        for hash in &recipe.chunk_hashes {
            let bytes = guard.chunks.get(hash).ok_or_else(|| {
                DomainError::not_found(
                    "dedup_chunk",
                    format!("Missing content-addressed chunk `{hash}`"),
                )
            })?;
            out.extend_from_slice(bytes);
        }
        Ok(out)
    }

    pub fn deduplication_ratio(&self) -> f64 {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let physical: usize = guard.chunks.values().map(Vec::len).sum();
        if physical == 0 {
            1.0
        } else {
            guard.logical_ingested_bytes as f64 / physical as f64
        }
    }
}

fn sha256_hex_digest(data: &[u8]) -> String {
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
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0_u32; 64];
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
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (dst, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *dst = dst.wrapping_add(add);
        }
    }
    let mut hex = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for word in h {
        for byte in word.to_be_bytes() {
            hex.push(char::from(HEX[usize::from(byte >> 4)]));
            hex.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fastcdc_absorbs_prefix_insertion_and_reconstructs_bytes_bit_for_bit() {
        let chunker = FastCdcChunker::new(128, 512, 2048).expect("valid FastCDC chunker");
        let mut base = Vec::with_capacity(32_768);
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..4096 {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            base.extend_from_slice(&s.to_le_bytes());
        }

        // Prepend 73 bytes at the very front — fixed-size chunking would lose 100% of chunks,
        // whereas FastCDC resynchronizes after the first boundary!
        let mut shifted =
            b"HEADER_INSERTION_73_BYTES_WITHOUT_SHIFTING_ALL_DOWNSTREAM_CHUNKS_FASTCDC!".to_vec();
        shifted.extend_from_slice(&base);

        let store = ContentAddressedChunkStore::new();
        let r1 = store
            .ingest_object(&chunker, "backup-v1.bin", &base)
            .expect("ingest v1");
        let r2 = store
            .ingest_object(&chunker, "backup-v2.bin", &shifted)
            .expect("ingest v2");

        assert!(r1.chunk_hashes.len() >= 16);
        assert!(store.deduplication_ratio() > 1.75);
        assert_eq!(store.reconstruct_object(&r1).unwrap(), base);
        assert_eq!(store.reconstruct_object(&r2).unwrap(), shifted);
    }

    #[test]
    fn rejects_invalid_chunk_bounds_and_empty_object_keys() {
        assert!(FastCdcChunker::new(32, 512, 2048).is_err());
        assert!(FastCdcChunker::new(128, 500, 2048).is_err()); // avg not power-of-two
        assert!(FastCdcChunker::new(512, 512, 2048).is_err());
        let chunker = FastCdcChunker::new(128, 512, 2048).unwrap();
        let store = ContentAddressedChunkStore::new();
        assert!(store.ingest_object(&chunker, "   ", b"abc").is_err());
    }
}
