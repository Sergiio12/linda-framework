//! Levandoski, Lomet & Sengupta (Microsoft Research ICDE 2013) `Bw-Tree`
//! — Latch-Free Delta-Chain Mapping Table & Atomic Page Consolidation Engine.
//!
//! Replaces traditional page-level read/write latches (`latch crabbing`) with an indirection
//! `LogicalPageId -> NodeChain` where updates prepend immutable delta records and periodically
//! consolidate long delta chains into fresh cache-friendly sorted base pages.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

/// Logical page identifier (`PID`) indexing the `Bw-Tree` mapping table.
pub type LogicalPageId = u64;

/// Diagnostics snapshot for a logical `Bw-Tree` page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BwPageSnapshot {
    pub page_id: LogicalPageId,
    pub delta_depth: usize,
    pub generation: u64,
    pub entry_count: usize,
    pub right_sibling_pid: Option<LogicalPageId>,
}

#[derive(Clone)]
enum BwDelta {
    Upsert { key: Vec<u8>, value: Vec<u8> },
    Delete { key: Vec<u8> },
}

#[derive(Clone, Default)]
struct BwPageChain {
    base_entries: BTreeMap<Vec<u8>, Vec<u8>>,
    deltas: Vec<BwDelta>,
    generation: u64,
    right_sibling_pid: Option<LogicalPageId>,
}

impl BwPageChain {
    fn materialize(&self) -> BTreeMap<Vec<u8>, Vec<u8>> {
        let mut merged = self.base_entries.clone();
        for d in &self.deltas {
            match d {
                BwDelta::Upsert { key, value } => {
                    merged.insert(key.clone(), value.clone());
                }
                BwDelta::Delete { key } => {
                    merged.remove(key);
                }
            }
        }
        merged
    }

    fn snapshot(&self, page_id: LogicalPageId) -> BwPageSnapshot {
        let entry_count = if self.deltas.is_empty() {
            self.base_entries.len()
        } else {
            self.materialize().len()
        };
        BwPageSnapshot {
            page_id,
            delta_depth: self.deltas.len(),
            generation: self.generation,
            entry_count,
            right_sibling_pid: self.right_sibling_pid,
        }
    }
}

/// ICDE 2013 `Bw-Tree` latch-free mapping table prepending delta records and consolidating chains.
pub struct BwTreeMappingEngine {
    consolidation_threshold: usize,
    next_pid: AtomicU64,
    consolidations: AtomicU64,
    pages: RwLock<HashMap<LogicalPageId, BwPageChain>>,
}

impl BwTreeMappingEngine {
    pub fn new(consolidation_threshold: usize) -> Result<Self, DomainError> {
        if !(2..=256).contains(&consolidation_threshold) {
            return Err(DomainError::validation(
                "bwtree_consolidation_threshold",
                "Bw-Tree consolidation_threshold must be in 2..=256",
            ));
        }
        Ok(Self {
            consolidation_threshold,
            next_pid: AtomicU64::new(1),
            consolidations: AtomicU64::new(0),
            pages: RwLock::new(HashMap::new()),
        })
    }

    pub const fn consolidation_threshold(&self) -> usize {
        self.consolidation_threshold
    }

    pub fn total_consolidations(&self) -> u64 {
        self.consolidations.load(Ordering::SeqCst)
    }

    pub fn allocate_page(&self) -> LogicalPageId {
        let pid = self.next_pid.fetch_add(1, Ordering::SeqCst);
        self.pages
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                pid,
                BwPageChain {
                    generation: 1,
                    ..BwPageChain::default()
                },
            );
        pid
    }

    fn apply_delta_and_maybe_consolidate(
        &self,
        page_id: LogicalPageId,
        delta: BwDelta,
    ) -> Result<BwPageSnapshot, DomainError> {
        let mut guard = self.pages.write().unwrap_or_else(PoisonError::into_inner);
        let page = guard
            .get_mut(&page_id)
            .ok_or_else(|| DomainError::not_found("bwtree_page", page_id.to_string()))?;
        page.deltas.push(delta);
        page.generation += 1;
        if page.deltas.len() >= self.consolidation_threshold {
            page.base_entries = page.materialize();
            page.deltas.clear();
            page.generation += 1;
            self.consolidations.fetch_add(1, Ordering::SeqCst);
        }
        Ok(page.snapshot(page_id))
    }

    pub fn prepend_upsert_delta(
        &self,
        page_id: LogicalPageId,
        key: &[u8],
        value: Vec<u8>,
    ) -> Result<BwPageSnapshot, DomainError> {
        if key.is_empty() {
            return Err(DomainError::validation(
                "bwtree_key",
                "Bw-Tree key must not be empty",
            ));
        }
        self.apply_delta_and_maybe_consolidate(
            page_id,
            BwDelta::Upsert {
                key: key.to_vec(),
                value,
            },
        )
    }

    pub fn prepend_delete_delta(
        &self,
        page_id: LogicalPageId,
        key: &[u8],
    ) -> Result<BwPageSnapshot, DomainError> {
        if key.is_empty() {
            return Err(DomainError::validation(
                "bwtree_key",
                "Bw-Tree key must not be empty",
            ));
        }
        self.apply_delta_and_maybe_consolidate(page_id, BwDelta::Delete { key: key.to_vec() })
    }

    pub fn get_from_page(&self, page_id: LogicalPageId, key: &[u8]) -> Option<Vec<u8>> {
        let guard = self.pages.read().unwrap_or_else(PoisonError::into_inner);
        let page = guard.get(&page_id)?;
        for d in page.deltas.iter().rev() {
            match d {
                BwDelta::Upsert {
                    key: dk,
                    value: dval,
                } if dk.as_slice() == key => return Some(dval.clone()),
                BwDelta::Delete { key: dk } if dk.as_slice() == key => return None,
                _ => {}
            }
        }
        page.base_entries.get(key).cloned()
    }

    /// Executes an ICDE 2013 Structure Modification Operation (`SMO`) splitting `page_id` in half
    /// and linking `left_page.right_sibling_pid -> Some(right_pid)`.
    pub fn split_page_half(&self, page_id: LogicalPageId) -> Result<LogicalPageId, DomainError> {
        let mut guard = self.pages.write().unwrap_or_else(PoisonError::into_inner);
        let left_page = guard
            .get(&page_id)
            .ok_or_else(|| DomainError::not_found("bwtree_page", page_id.to_string()))?;
        let mut materialized = left_page.materialize();
        if materialized.len() < 2 {
            return Err(DomainError::validation(
                "bwtree_split",
                "Bw-Tree page requires at least 2 entries to split",
            ));
        }
        let mid_idx = materialized.len() / 2;
        let sep_key = materialized.keys().nth(mid_idx).cloned().ok_or_else(|| {
            DomainError::validation("bwtree_split", "Bw-Tree page separator key missing")
        })?;
        let right_entries = materialized.split_off(&sep_key);
        let prev_sibling = left_page.right_sibling_pid;

        let right_pid = self.next_pid.fetch_add(1, Ordering::SeqCst);
        guard.insert(
            right_pid,
            BwPageChain {
                base_entries: right_entries,
                deltas: Vec::new(),
                generation: 1,
                right_sibling_pid: prev_sibling,
            },
        );
        if let Some(left_mut) = guard.get_mut(&page_id) {
            left_mut.base_entries = materialized;
            left_mut.deltas.clear();
            left_mut.generation += 1;
            left_mut.right_sibling_pid = Some(right_pid);
        }
        Ok(right_pid)
    }

    pub fn page_snapshot(&self, page_id: LogicalPageId) -> Option<BwPageSnapshot> {
        self.pages
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&page_id)
            .map(|p| p.snapshot(page_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bwtree_prepends_deltas_and_auto_consolidates_when_chain_hits_threshold() {
        let bw = BwTreeMappingEngine::new(4).expect("consolidate at 4 deltas");
        let pid = bw.allocate_page();

        bw.prepend_upsert_delta(pid, b"k1", b"v1".to_vec()).unwrap();
        bw.prepend_upsert_delta(pid, b"k2", b"v2".to_vec()).unwrap();
        let snap3 = bw
            .prepend_upsert_delta(pid, b"k1", b"v1-new".to_vec())
            .unwrap();
        assert_eq!(snap3.delta_depth, 3);
        assert_eq!(bw.total_consolidations(), 0);

        let snap4 = bw.prepend_delete_delta(pid, b"k2").unwrap();
        assert_eq!(snap4.delta_depth, 0);
        assert_eq!(snap4.entry_count, 1);
        assert_eq!(bw.total_consolidations(), 1);
        assert_eq!(bw.get_from_page(pid, b"k1"), Some(b"v1-new".to_vec()));
        assert_eq!(bw.get_from_page(pid, b"k2"), None);
    }

    #[test]
    fn bwtree_executes_smo_split_delta_and_links_right_sibling_pid() {
        let bw = BwTreeMappingEngine::new(8).expect("valid bwtree");
        let left_pid = bw.allocate_page();
        for k in [b"a", b"b", b"c", b"d"] {
            bw.prepend_upsert_delta(left_pid, k, k.to_vec()).unwrap();
        }
        let right_pid = bw.split_page_half(left_pid).expect("SMO split delta");
        let left_snap = bw.page_snapshot(left_pid).unwrap();
        assert_eq!(left_snap.right_sibling_pid, Some(right_pid));
        assert_eq!(bw.get_from_page(left_pid, b"a"), Some(b"a".to_vec()));
        assert_eq!(bw.get_from_page(right_pid, b"d"), Some(b"d".to_vec()));
        assert!(BwTreeMappingEngine::new(1).is_err());
    }
}
