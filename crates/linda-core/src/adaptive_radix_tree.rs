//! Leis, Kemper & Neumann (ICDE 2013) Adaptive Radix Tree (`ART`) with Path Compression.
//!
//! Scales internal node fanout bi-directionally across four cache-conscious classes
//! (`Node4` <-> `Node16` <-> `Node48` <-> `Node256`) with optimistic path compression,
//! delivering `O(k)` point lookups, lexicographical prefix scans, and longest-prefix matching.

use crate::architecture::DomainError;
use std::sync::RwLock;

/// Node-class fanout histogram of an [`AdaptiveRadixTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArtNodeStats {
    pub node4_count: usize,
    pub node16_count: usize,
    pub node48_count: usize,
    pub node256_count: usize,
    pub leaf_count: usize,
}

#[derive(Debug, Clone)]
enum ArtChildren<V> {
    Node4 {
        keys: [u8; 4],
        children: [Option<Box<ArtNode<V>>>; 4],
        count: u8,
    },
    Node16 {
        keys: [u8; 16],
        children: [Option<Box<ArtNode<V>>>; 16],
        count: u8,
    },
    Node48 {
        index: Box<[u8; 256]>,
        children: Box<[Option<Box<ArtNode<V>>>; 48]>,
        count: u8,
    },
    Node256 {
        children: Box<[Option<Box<ArtNode<V>>>; 256]>,
        count: u16,
    },
}

impl<V> Default for ArtChildren<V> {
    fn default() -> Self {
        Self::new_node4()
    }
}

impl<V> ArtChildren<V> {
    fn new_node4() -> Self {
        Self::Node4 {
            keys: [0; 4],
            children: std::array::from_fn(|_| None),
            count: 0,
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Node4 { count, .. } | Self::Node16 { count, .. } | Self::Node48 { count, .. } => {
                usize::from(*count)
            }
            Self::Node256 { count, .. } => usize::from(*count),
        }
    }

    fn get(&self, byte: u8) -> Option<&ArtNode<V>> {
        match self {
            Self::Node4 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                keys[..n]
                    .iter()
                    .position(|&k| k == byte)
                    .and_then(|idx| children[idx].as_deref())
            }
            Self::Node16 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                keys[..n]
                    .binary_search(&byte)
                    .ok()
                    .and_then(|idx| children[idx].as_deref())
            }
            Self::Node48 {
                index, children, ..
            } => {
                let slot = index[usize::from(byte)];
                if slot == 0 {
                    None
                } else {
                    children[usize::from(slot - 1)].as_deref()
                }
            }
            Self::Node256 { children, .. } => children[usize::from(byte)].as_deref(),
        }
    }

    fn get_mut(&mut self, byte: u8) -> Option<&mut ArtNode<V>> {
        match self {
            Self::Node4 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                let idx = keys[..n].iter().position(|&k| k == byte)?;
                children[idx].as_deref_mut()
            }
            Self::Node16 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                let idx = keys[..n].binary_search(&byte).ok()?;
                children[idx].as_deref_mut()
            }
            Self::Node48 {
                index, children, ..
            } => {
                let slot = index[usize::from(byte)];
                if slot == 0 {
                    None
                } else {
                    children[usize::from(slot - 1)].as_deref_mut()
                }
            }
            Self::Node256 { children, .. } => children[usize::from(byte)].as_deref_mut(),
        }
    }

    fn insert_child(&mut self, byte: u8, child: Box<ArtNode<V>>) {
        match self {
            Self::Node4 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                if n < 4 {
                    let pos = keys[..n].partition_point(|&k| k < byte);
                    for i in (pos..n).rev() {
                        keys[i + 1] = keys[i];
                        children[i + 1] = children[i].take();
                    }
                    keys[pos] = byte;
                    children[pos] = Some(child);
                    *count += 1;
                } else {
                    let mut next_keys = [0_u8; 16];
                    let mut next_children: [Option<Box<ArtNode<V>>>; 16] =
                        std::array::from_fn(|_| None);
                    for i in 0..4 {
                        next_keys[i] = keys[i];
                        next_children[i] = children[i].take();
                    }
                    *self = Self::Node16 {
                        keys: next_keys,
                        children: next_children,
                        count: 4,
                    };
                    self.insert_child(byte, child);
                }
            }
            Self::Node16 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                if n < 16 {
                    let pos = keys[..n].partition_point(|&k| k < byte);
                    for i in (pos..n).rev() {
                        keys[i + 1] = keys[i];
                        children[i + 1] = children[i].take();
                    }
                    keys[pos] = byte;
                    children[pos] = Some(child);
                    *count += 1;
                } else {
                    let mut index = Box::new([0_u8; 256]);
                    let mut next_children: Box<[Option<Box<ArtNode<V>>>; 48]> =
                        Box::new(std::array::from_fn(|_| None));
                    for i in 0..16 {
                        index[usize::from(keys[i])] = (i as u8) + 1;
                        next_children[i] = children[i].take();
                    }
                    *self = Self::Node48 {
                        index,
                        children: next_children,
                        count: 16,
                    };
                    self.insert_child(byte, child);
                }
            }
            Self::Node48 {
                index,
                children,
                count,
            } => {
                let n = usize::from(*count);
                if n < 48 {
                    let free_slot = children
                        .iter()
                        .position(Option::is_none)
                        .expect("Node48 has free slot when count < 48");
                    children[free_slot] = Some(child);
                    index[usize::from(byte)] = (free_slot as u8) + 1;
                    *count += 1;
                } else {
                    let mut next_children: Box<[Option<Box<ArtNode<V>>>; 256]> =
                        Box::new(std::array::from_fn(|_| None));
                    for (b, &slot) in index.iter().enumerate() {
                        if slot != 0 {
                            next_children[b] = children[usize::from(slot - 1)].take();
                        }
                    }
                    *self = Self::Node256 {
                        children: next_children,
                        count: 48,
                    };
                    self.insert_child(byte, child);
                }
            }
            Self::Node256 { children, count } => {
                if children[usize::from(byte)].is_none() {
                    *count += 1;
                }
                children[usize::from(byte)] = Some(child);
            }
        }
    }

    fn remove_child(&mut self, byte: u8) -> Option<Box<ArtNode<V>>> {
        let removed = match self {
            Self::Node4 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                let pos = keys[..n].iter().position(|&k| k == byte)?;
                let out = children[pos].take();
                for i in pos..(n - 1) {
                    keys[i] = keys[i + 1];
                    children[i] = children[i + 1].take();
                }
                keys[n - 1] = 0;
                *count -= 1;
                out
            }
            Self::Node16 {
                keys,
                children,
                count,
            } => {
                let n = usize::from(*count);
                let pos = keys[..n].binary_search(&byte).ok()?;
                let out = children[pos].take();
                for i in pos..(n - 1) {
                    keys[i] = keys[i + 1];
                    children[i] = children[i + 1].take();
                }
                keys[n - 1] = 0;
                *count -= 1;
                out
            }
            Self::Node48 {
                index,
                children,
                count,
            } => {
                let slot = index[usize::from(byte)];
                if slot == 0 {
                    return None;
                }
                index[usize::from(byte)] = 0;
                *count -= 1;
                children[usize::from(slot - 1)].take()
            }
            Self::Node256 { children, count } => {
                let out = children[usize::from(byte)].take()?;
                *count -= 1;
                Some(out)
            }
        };

        self.maybe_shrink();
        removed
    }

    fn maybe_shrink(&mut self) {
        match self {
            Self::Node256 { children, count } if *count == 48 => {
                let mut index = Box::new([0_u8; 256]);
                let mut next_children: Box<[Option<Box<ArtNode<V>>>; 48]> =
                    Box::new(std::array::from_fn(|_| None));
                let mut slot = 0_usize;
                for (b, entry) in children.iter_mut().enumerate() {
                    if let Some(ch) = entry.take() {
                        next_children[slot] = Some(ch);
                        index[b] = (slot as u8) + 1;
                        slot += 1;
                    }
                }
                *self = Self::Node48 {
                    index,
                    children: next_children,
                    count: 48,
                };
            }
            Self::Node48 {
                index,
                children,
                count,
            } if *count == 16 => {
                let mut next_keys = [0_u8; 16];
                let mut next_children: [Option<Box<ArtNode<V>>>; 16] =
                    std::array::from_fn(|_| None);
                let mut pos = 0_usize;
                for (b, &slot) in index.iter().enumerate() {
                    if slot != 0 {
                        next_keys[pos] = b as u8;
                        next_children[pos] = children[usize::from(slot - 1)].take();
                        pos += 1;
                    }
                }
                *self = Self::Node16 {
                    keys: next_keys,
                    children: next_children,
                    count: 16,
                };
            }
            Self::Node16 {
                keys,
                children,
                count,
            } if *count == 4 => {
                let mut next_keys = [0_u8; 4];
                let mut next_children: [Option<Box<ArtNode<V>>>; 4] = std::array::from_fn(|_| None);
                for i in 0..4 {
                    next_keys[i] = keys[i];
                    next_children[i] = children[i].take();
                }
                *self = Self::Node4 {
                    keys: next_keys,
                    children: next_children,
                    count: 4,
                };
            }
            _ => {}
        }
    }

    fn take_sole_child(&mut self) -> Option<(u8, Box<ArtNode<V>>)> {
        if self.count() != 1 {
            return None;
        }
        if let Self::Node4 {
            keys,
            children,
            count,
        } = self
        {
            let b = keys[0];
            let ch = children[0].take()?;
            keys[0] = 0;
            *count = 0;
            return Some((b, ch));
        }
        None
    }

    fn iter_ordered(&self) -> Vec<(u8, &ArtNode<V>)> {
        let mut out = Vec::with_capacity(self.count());
        match self {
            Self::Node4 {
                keys,
                children,
                count,
            } => {
                for i in 0..usize::from(*count) {
                    if let Some(ch) = children[i].as_deref() {
                        out.push((keys[i], ch));
                    }
                }
            }
            Self::Node16 {
                keys,
                children,
                count,
            } => {
                for i in 0..usize::from(*count) {
                    if let Some(ch) = children[i].as_deref() {
                        out.push((keys[i], ch));
                    }
                }
            }
            Self::Node48 {
                index, children, ..
            } => {
                for (b, &slot) in index.iter().enumerate() {
                    if slot != 0 {
                        if let Some(ch) = children[usize::from(slot - 1)].as_deref() {
                            out.push((b as u8, ch));
                        }
                    }
                }
            }
            Self::Node256 { children, .. } => {
                for (b, entry) in children.iter().enumerate() {
                    if let Some(ch) = entry.as_deref() {
                        out.push((b as u8, ch));
                    }
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
struct ArtNode<V> {
    prefix: Vec<u8>,
    terminal: Option<V>,
    children: ArtChildren<V>,
}

impl<V> ArtNode<V> {
    fn new_leaf(prefix: Vec<u8>, value: V) -> Self {
        Self {
            prefix,
            terminal: Some(value),
            children: ArtChildren::new_node4(),
        }
    }

    fn insert_at(&mut self, rem_key: &[u8], value: V) -> (Option<V>, bool) {
        let common = self
            .prefix
            .iter()
            .zip(rem_key.iter())
            .take_while(|(a, b)| a == b)
            .count();

        if common < self.prefix.len() {
            // Split compressed path at `common`
            let existing_edge = self.prefix[common];
            let child_suffix = self.prefix[common + 1..].to_vec();
            self.prefix.truncate(common);

            let old_children = std::mem::take(&mut self.children);
            let old_terminal = self.terminal.take();
            let moved_child = Box::new(Self {
                prefix: child_suffix,
                terminal: old_terminal,
                children: old_children,
            });
            self.children.insert_child(existing_edge, moved_child);

            if common == rem_key.len() {
                self.terminal = Some(value);
                return (None, true);
            }
            let new_edge = rem_key[common];
            let new_leaf = Box::new(Self::new_leaf(rem_key[common + 1..].to_vec(), value));
            self.children.insert_child(new_edge, new_leaf);
            return (None, true);
        }

        if common == rem_key.len() {
            let prev = self.terminal.replace(value);
            let added = prev.is_none();
            return (prev, added);
        }

        let next_byte = rem_key[common];
        let rest = &rem_key[common + 1..];
        if let Some(child) = self.children.get_mut(next_byte) {
            child.insert_at(rest, value)
        } else {
            let leaf = Box::new(Self::new_leaf(rest.to_vec(), value));
            self.children.insert_child(next_byte, leaf);
            (None, true)
        }
    }

    fn get_at(&self, rem_key: &[u8]) -> Option<&V> {
        if !rem_key.starts_with(&self.prefix) {
            return None;
        }
        let after = &rem_key[self.prefix.len()..];
        if after.is_empty() {
            return self.terminal.as_ref();
        }
        let child = self.children.get(after[0])?;
        child.get_at(&after[1..])
    }

    fn remove_at(&mut self, rem_key: &[u8]) -> (Option<V>, bool) {
        if !rem_key.starts_with(&self.prefix) {
            return (None, false);
        }
        let after = &rem_key[self.prefix.len()..];
        if after.is_empty() {
            let removed = self.terminal.take();
            self.try_collapse_single_child();
            let empty_now = self.terminal.is_none() && self.children.count() == 0;
            return (removed, empty_now);
        }

        let edge = after[0];
        let rest = &after[1..];
        let (removed, delete_child) = match self.children.get_mut(edge) {
            Some(ch) => ch.remove_at(rest),
            None => return (None, false),
        };
        if delete_child {
            self.children.remove_child(edge);
        }
        if removed.is_some() {
            self.try_collapse_single_child();
        }
        let empty_now = self.terminal.is_none() && self.children.count() == 0;
        (removed, empty_now)
    }

    fn try_collapse_single_child(&mut self) {
        if self.terminal.is_none() && self.children.count() == 1 {
            if let Some((edge, sole)) = self.children.take_sole_child() {
                let SoleUnpacked {
                    prefix,
                    terminal,
                    children,
                } = sole.unpack();
                self.prefix.push(edge);
                self.prefix.extend_from_slice(&prefix);
                self.terminal = terminal;
                self.children = children;
            }
        }
    }

    fn unpack(self) -> SoleUnpacked<V> {
        SoleUnpacked {
            prefix: self.prefix,
            terminal: self.terminal,
            children: self.children,
        }
    }

    fn collect_all<'a>(&'a self, mut path: Vec<u8>, out: &mut Vec<(Vec<u8>, &'a V)>) {
        path.extend_from_slice(&self.prefix);
        if let Some(ref val) = self.terminal {
            out.push((path.clone(), val));
        }
        for (edge, child) in self.children.iter_ordered() {
            let mut next_path = path.clone();
            next_path.push(edge);
            child.collect_all(next_path, out);
        }
    }

    fn accumulate_stats(&self, stats: &mut ArtNodeStats) {
        match &self.children {
            ArtChildren::Node4 { count: 0, .. } => {
                if self.terminal.is_some() {
                    stats.leaf_count += 1;
                }
            }
            ArtChildren::Node4 { .. } => stats.node4_count += 1,
            ArtChildren::Node16 { .. } => stats.node16_count += 1,
            ArtChildren::Node48 { .. } => stats.node48_count += 1,
            ArtChildren::Node256 { .. } => stats.node256_count += 1,
        }
        for (_, ch) in self.children.iter_ordered() {
            ch.accumulate_stats(stats);
        }
    }
}

struct SoleUnpacked<V> {
    prefix: Vec<u8>,
    terminal: Option<V>,
    children: ArtChildren<V>,
}

/// Adaptive Radix Tree (`ART`) scaling dynamically across `Node4`, `Node16`, `Node48`, and `Node256`.
#[derive(Debug, Clone)]
pub struct AdaptiveRadixTree<V> {
    root: Option<Box<ArtNode<V>>>,
    len: usize,
}

impl<V> Default for AdaptiveRadixTree<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> AdaptiveRadixTree<V> {
    pub const fn new() -> Self {
        Self { root: None, len: 0 }
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn insert(&mut self, key: &[u8], value: V) -> Option<V> {
        match self.root.as_deref_mut() {
            None => {
                self.root = Some(Box::new(ArtNode::new_leaf(key.to_vec(), value)));
                self.len = 1;
                None
            }
            Some(root) => {
                let (prev, added) = root.insert_at(key, value);
                if added {
                    self.len += 1;
                }
                prev
            }
        }
    }

    pub fn get(&self, key: &[u8]) -> Option<&V> {
        self.root.as_deref()?.get_at(key)
    }

    pub fn remove(&mut self, key: &[u8]) -> Option<V> {
        let root = self.root.as_deref_mut()?;
        let (removed, empty_root) = root.remove_at(key);
        if removed.is_some() {
            self.len -= 1;
        }
        if empty_root {
            self.root = None;
        }
        removed
    }

    /// Returns all `(key, &value)` entries sharing `prefix` in lexicographical byte order.
    pub fn scan_prefix(&self, prefix: &[u8]) -> Vec<(Vec<u8>, &V)> {
        let Some(mut cur) = self.root.as_deref() else {
            return Vec::new();
        };
        let mut rem = prefix;
        let mut accumulated = Vec::new();

        loop {
            let common = cur
                .prefix
                .iter()
                .zip(rem.iter())
                .take_while(|(a, b)| a == b)
                .count();
            if common == rem.len() {
                // `prefix` was exhausted inside or at the end of `cur.prefix`
                let mut out = Vec::new();
                cur.collect_all(accumulated, &mut out);
                return out;
            }
            if common < cur.prefix.len() {
                return Vec::new();
            }
            accumulated.extend_from_slice(&cur.prefix);
            let edge = rem[common];
            let Some(next) = cur.children.get(edge) else {
                return Vec::new();
            };
            accumulated.push(edge);
            rem = &rem[common + 1..];
            cur = next;
        }
    }

    /// Finds the longest stored key that is a byte prefix of `query` (`O(|query|)`).
    pub fn longest_prefix_match(&self, query: &[u8]) -> Option<(Vec<u8>, &V)> {
        let mut cur = self.root.as_deref()?;
        let mut rem = query;
        let mut matched_path = Vec::new();
        let mut best: Option<(Vec<u8>, &V)> = None;

        loop {
            if !rem.starts_with(&cur.prefix) {
                return best;
            }
            matched_path.extend_from_slice(&cur.prefix);
            rem = &rem[cur.prefix.len()..];
            if let Some(ref val) = cur.terminal {
                best = Some((matched_path.clone(), val));
            }
            if rem.is_empty() {
                return best;
            }
            let edge = rem[0];
            let Some(next) = cur.children.get(edge) else {
                return best;
            };
            matched_path.push(edge);
            rem = &rem[1..];
            cur = next;
        }
    }

    pub fn node_stats(&self) -> ArtNodeStats {
        let mut stats = ArtNodeStats::default();
        if let Some(root) = self.root.as_deref() {
            root.accumulate_stats(&mut stats);
        }
        stats
    }
}

/// Thread-safe DI-injectable `AdaptiveRadixTree<Vec<u8>>` for routing and secondary indexing.
#[derive(Debug, Default)]
pub struct ConcurrentArtIndex {
    inner: RwLock<AdaptiveRadixTree<Vec<u8>>>,
}

impl ConcurrentArtIndex {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(AdaptiveRadixTree::new()),
        }
    }

    pub fn put(&self, key: &[u8], value: Vec<u8>) -> Result<Option<Vec<u8>>, DomainError> {
        if key.is_empty() || key.len() > 2_048 {
            return Err(DomainError::validation(
                "invalid_art_key",
                "ART key length must be in 1..=2048 bytes",
            ));
        }
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.insert(key, value))
    }

    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.get(key).cloned()
    }

    pub fn longest_prefix_match(&self, query: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .longest_prefix_match(query)
            .map(|(k, v)| (k, v.clone()))
    }

    pub fn len(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_grows_and_shrinks_across_node4_node16_node48_and_node256_preserving_exact_lookups() {
        let mut art = AdaptiveRadixTree::new();
        for b in 0_u8..=200 {
            let key = [b'r', b'o', b'u', b't', b'e', b':', b];
            assert_eq!(art.insert(&key, u32::from(b) * 10), None);
        }
        assert_eq!(art.len(), 201);
        let stats_peak = art.node_stats();
        assert!(stats_peak.node256_count >= 1, "{stats_peak:?}");

        for b in 0_u8..=200 {
            let key = [b'r', b'o', b'u', b't', b'e', b':', b];
            assert_eq!(art.get(&key), Some(&(u32::from(b) * 10)));
        }

        // Shrink back down: 201 -> 30 (Node48) -> 10 (Node16) -> 3 (Node4)
        for b in 30_u8..=200 {
            let key = [b'r', b'o', b'u', b't', b'e', b':', b];
            assert_eq!(art.remove(&key), Some(u32::from(b) * 10));
        }
        assert_eq!(art.node_stats().node48_count, 1);

        for b in 10_u8..30 {
            let key = [b'r', b'o', b'u', b't', b'e', b':', b];
            assert!(art.remove(&key).is_some());
        }
        assert_eq!(art.node_stats().node16_count, 1);

        for b in 3_u8..10 {
            let key = [b'r', b'o', b'u', b't', b'e', b':', b];
            assert!(art.remove(&key).is_some());
        }
        assert_eq!(art.node_stats().node4_count, 1);
        assert_eq!(art.len(), 3);
        assert_eq!(art.get(b"route:\x02"), Some(&20));
    }

    #[test]
    fn art_path_compression_accelerates_shared_prefixes_and_longest_prefix_match() {
        let mut art = AdaptiveRadixTree::new();
        art.insert(b"/api", "root-api");
        art.insert(b"/api/v1/orders", "orders-v1");
        art.insert(b"/api/v1/orders/priority", "orders-priority");
        art.insert(b"/api/v1/oath", "oath-service");
        art.insert(b"/actuator/health", "actuator");

        let (matched_prefix, target) = art
            .longest_prefix_match(b"/api/v1/orders/priority/9981/items")
            .expect("longest prefix match");
        assert_eq!(matched_prefix, b"/api/v1/orders/priority");
        assert_eq!(*target, "orders-priority");

        let (fallback_prefix, fallback_target) = art
            .longest_prefix_match(b"/api/v2/unknown")
            .expect("fallback /api");
        assert_eq!(fallback_prefix, b"/api");
        assert_eq!(*fallback_target, "root-api");
        assert!(art.longest_prefix_match(b"/metrics").is_none());

        let v1_hits = art.scan_prefix(b"/api/v1/");
        let keys: Vec<Vec<u8>> = v1_hits.into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            vec![
                b"/api/v1/oath".to_vec(),
                b"/api/v1/orders".to_vec(),
                b"/api/v1/orders/priority".to_vec(),
            ]
        );
    }
}
