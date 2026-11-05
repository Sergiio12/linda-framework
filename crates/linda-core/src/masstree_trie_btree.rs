//! Mao, Kohler & Morris (EuroSys 2012) `Masstree`
//! — Cache-Crafted Trie of $B^+$-Trees for Variable-Length Byte Keys via 8-Byte `u64` Word Slices.
//!
//! Compresses shared variable-length key prefixes (multi-tenant namespaces, URL routes,
//! composite SQL keys) into 8-byte big-endian `u64` integer layers while preserving
//! exact byte-lexicographic ordering across arbitrary binary keys.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

const MAX_MASSTREE_KEY_BYTES: usize = 4_096;

#[derive(Clone)]
struct LayerSlot<V> {
    terminals: [Option<V>; 8],
    next_layer: Option<Box<MasstreeLayer<V>>>,
}

impl<V> Default for LayerSlot<V> {
    fn default() -> Self {
        Self {
            terminals: [None, None, None, None, None, None, None, None],
            next_layer: None,
        }
    }
}

impl<V> LayerSlot<V> {
    fn is_empty(&self) -> bool {
        self.terminals.iter().all(Option::is_none) && self.next_layer.is_none()
    }
}

#[derive(Clone)]
struct MasstreeLayer<V> {
    entries: BTreeMap<u64, LayerSlot<V>>,
}

impl<V> Default for MasstreeLayer<V> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }
}

fn slice_u64_be(bytes: &[u8]) -> (u64, usize) {
    let take = bytes.len().min(8);
    let mut buf = [0_u8; 8];
    buf[..take].copy_from_slice(&bytes[..take]);
    (u64::from_be_bytes(buf), take)
}

impl<V: Clone> MasstreeLayer<V> {
    fn layer_count(&self) -> usize {
        1 + self
            .entries
            .values()
            .filter_map(|slot| slot.next_layer.as_deref())
            .map(Self::layer_count)
            .sum::<usize>()
    }

    fn put(&mut self, tail: &[u8], value: V) -> Option<V> {
        let (word, consumed) = slice_u64_be(tail);
        let slot = self.entries.entry(word).or_default();
        if tail.len() <= 8 {
            slot.terminals[consumed - 1].replace(value)
        } else {
            let next = slot
                .next_layer
                .get_or_insert_with(|| Box::new(MasstreeLayer::default()));
            next.put(&tail[8..], value)
        }
    }

    fn get(&self, tail: &[u8]) -> Option<V> {
        let (word, consumed) = slice_u64_be(tail);
        let slot = self.entries.get(&word)?;
        if tail.len() <= 8 {
            slot.terminals[consumed - 1].clone()
        } else {
            slot.next_layer.as_deref()?.get(&tail[8..])
        }
    }

    fn remove(&mut self, tail: &[u8]) -> Option<V> {
        let (word, consumed) = slice_u64_be(tail);
        let slot = self.entries.get_mut(&word)?;
        let removed = if tail.len() <= 8 {
            slot.terminals[consumed - 1].take()
        } else if let Some(next) = slot.next_layer.as_mut() {
            let out = next.remove(&tail[8..]);
            if next.entries.is_empty() {
                slot.next_layer = None;
            }
            out
        } else {
            None
        };
        if slot.is_empty() {
            self.entries.remove(&word);
        }
        removed
    }

    fn collect_range(
        &self,
        prefix: &mut Vec<u8>,
        lower: &[u8],
        upper: &[u8],
        limit: usize,
        out: &mut Vec<(Vec<u8>, V)>,
    ) {
        if out.len() >= limit {
            return;
        }
        let depth_bytes = prefix.len();
        let lower_word = if lower.len() > depth_bytes {
            slice_u64_be(&lower[depth_bytes..]).0
        } else {
            0
        };
        let upper_word = if upper.len() > depth_bytes {
            let rem = &upper[depth_bytes..];
            if rem.len() >= 8 {
                slice_u64_be(rem).0
            } else {
                let mut buf = [0xFF_u8; 8];
                buf[..rem.len()].copy_from_slice(rem);
                u64::from_be_bytes(buf)
            }
        } else {
            u64::MAX
        };

        for (&word, slot) in self.entries.range(lower_word..=upper_word) {
            if out.len() >= limit {
                return;
            }
            let word_bytes = word.to_be_bytes();
            for (idx, maybe_val) in slot.terminals.iter().enumerate() {
                if let Some(val) = maybe_val {
                    let len = idx + 1;
                    prefix.extend_from_slice(&word_bytes[..len]);
                    if prefix.as_slice() >= lower && prefix.as_slice() <= upper {
                        out.push((prefix.clone(), val.clone()));
                    }
                    prefix.truncate(depth_bytes);
                    if out.len() >= limit {
                        return;
                    }
                }
            }
            if let Some(next) = slot.next_layer.as_deref() {
                prefix.extend_from_slice(&word_bytes);
                next.collect_range(prefix, lower, upper, limit, out);
                prefix.truncate(depth_bytes);
            }
        }
    }
}

/// Single-threaded EuroSys 2012 `Masstree` trie-of-$B^+$-trees ordered index.
#[derive(Clone)]
pub struct MasstreeIndex<V> {
    root: MasstreeLayer<V>,
    len: usize,
}

impl<V> Default for MasstreeIndex<V> {
    fn default() -> Self {
        Self {
            root: MasstreeLayer::default(),
            len: 0,
        }
    }
}

impl<V: Clone> MasstreeIndex<V> {
    pub fn new() -> Self {
        Self {
            root: MasstreeLayer::default(),
            len: 0,
        }
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn trie_layer_count(&self) -> usize {
        if self.root.entries.is_empty() {
            0
        } else {
            self.root.layer_count()
        }
    }

    pub fn put(&mut self, key: &[u8], value: V) -> Result<Option<V>, DomainError> {
        if key.is_empty() || key.len() > MAX_MASSTREE_KEY_BYTES {
            return Err(DomainError::validation(
                "masstree_key",
                "Masstree key length must be in 1..=4096 bytes",
            ));
        }
        let prev = self.root.put(key, value);
        if prev.is_none() {
            self.len += 1;
        }
        Ok(prev)
    }

    pub fn get(&self, key: &[u8]) -> Option<V> {
        if key.is_empty() || key.len() > MAX_MASSTREE_KEY_BYTES {
            return None;
        }
        self.root.get(key)
    }

    pub fn remove(&mut self, key: &[u8]) -> Option<V> {
        if key.is_empty() || key.len() > MAX_MASSTREE_KEY_BYTES {
            return None;
        }
        let removed = self.root.remove(key);
        if removed.is_some() {
            self.len -= 1;
        }
        removed
    }

    pub fn scan_range(
        &self,
        lower_inclusive: &[u8],
        upper_inclusive: &[u8],
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, V)>, DomainError> {
        if lower_inclusive.is_empty() || upper_inclusive.is_empty() {
            return Err(DomainError::validation(
                "masstree_range",
                "Masstree range bounds must not be empty",
            ));
        }
        if lower_inclusive > upper_inclusive {
            return Err(DomainError::validation(
                "masstree_range",
                "Masstree lower_inclusive bound must be <= upper_inclusive",
            ));
        }
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        let mut prefix = Vec::with_capacity(64);
        self.root.collect_range(
            &mut prefix,
            lower_inclusive,
            upper_inclusive,
            limit,
            &mut out,
        );
        Ok(out)
    }
}

/// Key-value byte pair returned by `ConcurrentMasstreeIndex::scan_range`.
pub type MasstreeKeyValue = (Vec<u8>, Vec<u8>);

/// Thread-safe `RwLock`-backed `Masstree` index storing `Vec<u8>` payloads.
#[derive(Default)]
pub struct ConcurrentMasstreeIndex {
    inner: RwLock<MasstreeIndex<Vec<u8>>>,
}

impl ConcurrentMasstreeIndex {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(MasstreeIndex::new()),
        }
    }

    pub fn len(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn trie_layer_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .trie_layer_count()
    }

    pub fn put(&self, key: &[u8], value: Vec<u8>) -> Result<Option<Vec<u8>>, DomainError> {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .put(key, value)
    }

    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
    }

    pub fn scan_range(
        &self,
        lower_inclusive: &[u8],
        upper_inclusive: &[u8],
        limit: usize,
    ) -> Result<Vec<MasstreeKeyValue>, DomainError> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .scan_range(lower_inclusive, upper_inclusive, limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masstree_slices_long_shared_prefixes_into_u64_layers_and_preserves_lexicographic_order() {
        let mut tree = MasstreeIndex::new();
        let keys = [
            "tenant:enterprise-eu-west-1:acct:0003",
            "tenant:enterprise-eu-west-1:acct:0001",
            "tenant:enterprise-eu-west-1:acct:0002",
            "tenant:enterprise-eu-west-1:acct",
            "short",
        ];
        for (idx, k) in keys.iter().enumerate() {
            assert_eq!(tree.put(k.as_bytes(), idx as u64).expect("put"), None);
        }
        assert_eq!(tree.len(), 5);
        assert!(tree.trie_layer_count() >= 4);
        assert_eq!(tree.get(b"tenant:enterprise-eu-west-1:acct"), Some(3));
        assert_eq!(tree.get(b"tenant:enterprise-eu-west-1:acct:0002"), Some(2));

        let hits = tree
            .scan_range(
                b"tenant:enterprise-eu-west-1:acct:0001",
                b"tenant:enterprise-eu-west-1:acct:0003",
                10,
            )
            .expect("lexicographic range scan");
        let hit_keys: Vec<String> = hits
            .into_iter()
            .map(|(k, _)| String::from_utf8(k).unwrap())
            .collect();
        assert_eq!(
            hit_keys,
            vec![
                "tenant:enterprise-eu-west-1:acct:0001",
                "tenant:enterprise-eu-west-1:acct:0002",
                "tenant:enterprise-eu-west-1:acct:0003",
            ]
        );
    }

    #[test]
    fn concurrent_masstree_supports_remove_updates_and_rejects_inverted_bounds() {
        let mut tree = MasstreeIndex::new();
        tree.put(b"alpha:0123456789", 10_u32).unwrap();
        assert_eq!(tree.put(b"alpha:0123456789", 20_u32).unwrap(), Some(10));
        assert_eq!(tree.remove(b"alpha:0123456789"), Some(20));
        assert_eq!(tree.get(b"alpha:0123456789"), None);
        assert!(tree.put(b"", 1).is_err());

        let conc = ConcurrentMasstreeIndex::new();
        conc.put(b"route:/api/v1/orders", b"svc-orders".to_vec())
            .unwrap();
        assert_eq!(
            conc.get(b"route:/api/v1/orders"),
            Some(b"svc-orders".to_vec())
        );
        assert!(conc.scan_range(b"z", b"a", 5).is_err());
    }
}
