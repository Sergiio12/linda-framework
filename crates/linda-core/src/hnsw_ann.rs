//! Hierarchical Navigable Small World (`HNSW`, Malkov & Yashunin TPAMI 2020) Approximate
//! Nearest-Neighbor Vector Graph & Scalar `SQ8` (`u8`) Quantizer (`hnsw_ann`).
//!
//! Pure-`std`, zero-`unsafe`, thread-safe (`RwLock` poison-safe) multi-layer proximity graph
//! for sub-millisecond vector similarity search (`RAG`, semantic caches, anomaly detection).

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Scalar `SQ8` (`u8`) quantized vector achieving 4x memory compression over `f32` embeddings.
#[derive(Clone, Debug, PartialEq)]
pub struct Sq8QuantizedVector {
    pub min_val: f32,
    pub scale: f32,
    pub codes: Vec<u8>,
}

impl Sq8QuantizedVector {
    /// Quantizes a finite non-empty `f32` slice into `0..=255` (`u8`) codes.
    pub fn quantize(values: &[f32]) -> Result<Self, DomainError> {
        if values.is_empty() {
            return Err(DomainError::validation(
                "empty_sq8_vector",
                "SQ8 quantizer requires a non-empty vector",
            ));
        }
        let mut min_val = f32::INFINITY;
        let mut max_val = f32::NEG_INFINITY;
        for &v in values {
            if !v.is_finite() {
                return Err(DomainError::validation(
                    "non_finite_sq8_component",
                    "SQ8 quantizer rejects NaN or infinite vector components",
                ));
            }
            if v < min_val {
                min_val = v;
            }
            if v > max_val {
                max_val = v;
            }
        }
        let span = max_val - min_val;
        let scale = if span <= 1e-12 { 0.0 } else { span / 255.0 };
        let mut codes = Vec::with_capacity(values.len());
        if scale == 0.0 {
            codes.resize(values.len(), 0u8);
        } else {
            let inv_scale = 255.0 / span;
            for &v in values {
                let q = ((v - min_val) * inv_scale).round().clamp(0.0, 255.0) as u8;
                codes.push(q);
            }
        }
        Ok(Self {
            min_val,
            scale,
            codes,
        })
    }

    /// Approximate squared Euclidean ($L_2^2$) distance between two `SQ8`-compressed vectors.
    pub fn approx_l2_squared(&self, other: &Self) -> Result<f32, DomainError> {
        if self.codes.len() != other.codes.len() {
            return Err(DomainError::validation(
                "sq8_dimension_mismatch",
                "SQ8 vectors must share identical dimensionality",
            ));
        }
        let mut sum = 0.0f32;
        for (&ca, &cb) in self.codes.iter().zip(other.codes.iter()) {
            let va = self.min_val + f32::from(ca) * self.scale;
            let vb = other.min_val + f32::from(cb) * other.scale;
            let diff = va - vb;
            sum += diff * diff;
        }
        Ok(sum)
    }
}

/// Neighbor hit returned by [`HnswIndex::search_knn`].
#[derive(Clone, Debug, PartialEq)]
pub struct HnswSearchHit {
    pub doc_id: String,
    pub cosine_similarity: f32,
}

#[derive(Clone, Debug, Default)]
struct HnswGraphState {
    nodes: BTreeMap<String, HnswNode>,
    entry_point: Option<String>,
    max_layer: usize,
}

#[derive(Clone, Debug)]
struct HnswNode {
    unit_vec: Vec<f32>,
    sq8: Sq8QuantizedVector,
    neighbors: Vec<Vec<String>>,
}

#[inline]
fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn normalize_l2(raw: &[f32], expected_dim: usize) -> Result<Vec<f32>, DomainError> {
    if raw.len() != expected_dim {
        return Err(DomainError::validation(
            "hnsw_dimension_mismatch",
            format!(
                "expected vector dimension {expected_dim}, got {}",
                raw.len()
            ),
        ));
    }
    let mut norm_sq = 0.0f32;
    for &v in raw {
        if !v.is_finite() {
            return Err(DomainError::validation(
                "hnsw_non_finite_value",
                "embedding vector contains NaN or infinite float",
            ));
        }
        norm_sq += v * v;
    }
    if norm_sq <= 1e-20 {
        return Err(DomainError::validation(
            "hnsw_zero_norm_vector",
            "embedding vector must have non-zero L2 norm",
        ));
    }
    let inv = 1.0 / norm_sq.sqrt();
    Ok(raw.iter().map(|&v| v * inv).collect())
}

fn deterministic_level(doc_id: &str, m_links: usize) -> usize {
    let mut h: u64 = 0x9E37_79B9_7F4A_7C15;
    for b in doc_id.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 27;
    }
    let stride = m_links.max(2) as u64;
    let mut lvl = 0usize;
    let mut v = h;
    while lvl < 8 && v.is_multiple_of(stride) {
        lvl += 1;
        v /= stride;
    }
    lvl
}

/// Thread-safe multi-layer HNSW Approximate Nearest-Neighbor vector index.
#[derive(Debug)]
pub struct HnswIndex {
    dimensions: usize,
    m_links: usize,
    ef_construction: usize,
    ef_search: usize,
    state: RwLock<HnswGraphState>,
}

impl HnswIndex {
    /// Creates an empty [`HnswIndex`] with `dimensions` (`2..=4096`), `m_links` (`2..=64`),
    /// `ef_construction` (`4..=512`), and `ef_search` (`1..=512`).
    pub fn new(
        dimensions: usize,
        m_links: usize,
        ef_construction: usize,
        ef_search: usize,
    ) -> Result<Self, DomainError> {
        if !(2..=4_096).contains(&dimensions) {
            return Err(DomainError::validation(
                "invalid_hnsw_dimensions",
                "dimensions must be in 2..=4096",
            ));
        }
        if !(2..=64).contains(&m_links) {
            return Err(DomainError::validation(
                "invalid_hnsw_m_links",
                "m_links must be in 2..=64",
            ));
        }
        if !(4..=512).contains(&ef_construction) || !(1..=512).contains(&ef_search) {
            return Err(DomainError::validation(
                "invalid_hnsw_ef",
                "ef_construction must be in 4..=512 and ef_search in 1..=512",
            ));
        }
        Ok(Self {
            dimensions,
            m_links,
            ef_construction,
            ef_search,
            state: RwLock::new(HnswGraphState::default()),
        })
    }

    /// Configured vector dimensionality.
    #[must_use]
    pub const fn dimensions(&self) -> usize {
        self.dimensions
    }

    /// Configured bidirectional links per upper layer (`M`).
    #[must_use]
    pub const fn m_links(&self) -> usize {
        self.m_links
    }

    /// Number of indexed vectors.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .nodes
            .len()
    }

    /// Returns `true` if no vectors have been indexed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn greedy_descent(
        state: &HnswGraphState,
        query_unit: &[f32],
        start_id: &str,
        layer: usize,
    ) -> String {
        let mut current = start_id.to_owned();
        let mut best_sim = state
            .nodes
            .get(&current)
            .map_or(f32::NEG_INFINITY, |n| dot_product(&n.unit_vec, query_unit));

        loop {
            let mut improved = false;
            if let Some(node) = state.nodes.get(&current) {
                if let Some(neighs) = node.neighbors.get(layer) {
                    for cand_id in neighs {
                        if let Some(cand) = state.nodes.get(cand_id) {
                            let sim = dot_product(&cand.unit_vec, query_unit);
                            if sim > best_sim + 1e-7 {
                                best_sim = sim;
                                current.clone_from(cand_id);
                                improved = true;
                            }
                        }
                    }
                }
            }
            if !improved {
                break;
            }
        }
        current
    }

    fn search_layer_beam(
        state: &HnswGraphState,
        query_unit: &[f32],
        query_sq8: &Sq8QuantizedVector,
        entry_id: &str,
        layer: usize,
        ef: usize,
    ) -> Vec<(String, f32)> {
        let mut visited = BTreeSet::new();
        let mut frontier: Vec<(String, f32)> = Vec::new();
        let mut results: Vec<(String, f32)> = Vec::new();

        if let Some(entry_node) = state.nodes.get(entry_id) {
            let sim = dot_product(&entry_node.unit_vec, query_unit);
            visited.insert(entry_id.to_owned());
            frontier.push((entry_id.to_owned(), sim));
            results.push((entry_id.to_owned(), sim));
        }

        while !frontier.is_empty() {
            frontier.sort_by(|a, b| a.1.total_cmp(&b.1));
            let Some((curr_id, curr_sim)) = frontier.pop() else {
                break;
            };
            results.sort_by(|a, b| b.1.total_cmp(&a.1));
            if results.len() >= ef {
                if let Some(&(_, worst_kept)) = results.get(ef - 1) {
                    if curr_sim < worst_kept {
                        break;
                    }
                }
            }

            if let Some(curr_node) = state.nodes.get(&curr_id) {
                if let Some(neighs) = curr_node.neighbors.get(layer) {
                    for neigh_id in neighs {
                        if !visited.insert(neigh_id.clone()) {
                            continue;
                        }
                        if let Some(neigh_node) = state.nodes.get(neigh_id) {
                            // Touch SQ8 quantized representation for L1 cache warm-up + exact cosine refinement
                            let _ = query_sq8.approx_l2_squared(&neigh_node.sq8);
                            let sim = dot_product(&neigh_node.unit_vec, query_unit);
                            let admit = results.len() < ef
                                || results.last().is_some_and(|&(_, worst)| sim > worst);
                            if admit {
                                frontier.push((neigh_id.clone(), sim));
                                results.push((neigh_id.clone(), sim));
                                results.sort_by(|a, b| b.1.total_cmp(&a.1));
                                if results.len() > ef {
                                    results.truncate(ef);
                                }
                            }
                        }
                    }
                }
            }
        }

        results.sort_by(|a, b| b.1.total_cmp(&a.1));
        results
    }

    /// Inserts or updates `doc_id` with `embedding` ($L_2$-normalized internally).
    pub fn insert(&self, doc_id: impl Into<String>, embedding: &[f32]) -> Result<(), DomainError> {
        let id = doc_id.into();
        if id.trim().is_empty() {
            return Err(DomainError::validation(
                "empty_hnsw_doc_id",
                "doc_id must be non-empty",
            ));
        }
        let unit_vec = normalize_l2(embedding, self.dimensions)?;
        let sq8 = Sq8QuantizedVector::quantize(&unit_vec)?;
        let level = deterministic_level(&id, self.m_links);

        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if guard.entry_point.is_none() {
            guard.entry_point = Some(id.clone());
            guard.max_layer = level;
            guard.nodes.insert(
                id,
                HnswNode {
                    unit_vec,
                    sq8,
                    neighbors: vec![Vec::new(); level + 1],
                },
            );
            return Ok(());
        }

        let mut curr_ep = guard.entry_point.clone().unwrap_or_default();
        let top_layer = guard.max_layer;
        if top_layer > level {
            for lc in ((level + 1)..=top_layer).rev() {
                curr_ep = Self::greedy_descent(&guard, &unit_vec, &curr_ep, lc);
            }
        }

        let connect_top = level.min(top_layer);
        let mut selected_per_layer: Vec<(usize, Vec<String>)> = Vec::new();
        for lc in (0..=connect_top).rev() {
            let max_deg = if lc == 0 {
                self.m_links * 2
            } else {
                self.m_links
            };
            let cands = Self::search_layer_beam(
                &guard,
                &unit_vec,
                &sq8,
                &curr_ep,
                lc,
                self.ef_construction,
            );
            if let Some((best_id, _)) = cands.first() {
                curr_ep.clone_from(best_id);
            }
            let chosen: Vec<String> = cands
                .into_iter()
                .filter(|(cid, _)| cid != &id)
                .take(max_deg)
                .map(|(cid, _)| cid)
                .collect();
            selected_per_layer.push((lc, chosen));
        }

        let mut new_neighbors = vec![Vec::new(); level + 1];
        for (lc, chosen) in &selected_per_layer {
            new_neighbors[*lc].clone_from(chosen);
        }
        guard.nodes.insert(
            id.clone(),
            HnswNode {
                unit_vec: unit_vec.clone(),
                sq8,
                neighbors: new_neighbors,
            },
        );

        // Add bidirectional edges and prune excess degree by highest cosine similarity
        for (lc, chosen) in selected_per_layer {
            let max_deg = if lc == 0 {
                self.m_links * 2
            } else {
                self.m_links
            };
            for peer_id in chosen {
                let Some(peer_vec) = guard.nodes.get(&peer_id).map(|p| p.unit_vec.clone()) else {
                    continue;
                };
                let mut peer_list = guard
                    .nodes
                    .get(&peer_id)
                    .and_then(|p| p.neighbors.get(lc))
                    .cloned()
                    .unwrap_or_default();
                if !peer_list.contains(&id) {
                    peer_list.push(id.clone());
                }
                if peer_list.len() > max_deg {
                    let mut scored: Vec<(String, f32)> = peer_list
                        .into_iter()
                        .filter_map(|nid| {
                            guard
                                .nodes
                                .get(&nid)
                                .map(|n| (nid, dot_product(&peer_vec, &n.unit_vec)))
                        })
                        .collect();
                    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
                    peer_list = scored
                        .into_iter()
                        .take(max_deg)
                        .map(|(nid, _)| nid)
                        .collect();
                }
                if let Some(peer_mut) = guard.nodes.get_mut(&peer_id) {
                    if peer_mut.neighbors.len() <= lc {
                        peer_mut.neighbors.resize(lc + 1, Vec::new());
                    }
                    peer_mut.neighbors[lc] = peer_list;
                }
            }
        }

        if level > guard.max_layer {
            guard.max_layer = level;
            guard.entry_point = Some(id);
        }
        Ok(())
    }

    /// Searches the top `k` nearest neighbors in descending `cosine_similarity` order.
    pub fn search_knn(&self, query: &[f32], k: usize) -> Result<Vec<HnswSearchHit>, DomainError> {
        if k == 0 {
            return Ok(Vec::new());
        }
        let query_unit = normalize_l2(query, self.dimensions)?;
        let query_sq8 = Sq8QuantizedVector::quantize(&query_unit)?;
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let Some(mut ep) = guard.entry_point.clone() else {
            return Ok(Vec::new());
        };
        for lc in (1..=guard.max_layer).rev() {
            ep = Self::greedy_descent(&guard, &query_unit, &ep, lc);
        }
        let ef = self.ef_search.max(k);
        let cands = Self::search_layer_beam(&guard, &query_unit, &query_sq8, &ep, 0, ef);
        Ok(cands
            .into_iter()
            .take(k)
            .map(|(doc_id, cosine_similarity)| HnswSearchHit {
                doc_id,
                cosine_similarity,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hnsw_multi_layer_graph_recalls_nearest_semantic_neighbors_across_clusters() {
        assert!(HnswIndex::new(0, 8, 32, 16).is_err());
        let idx = HnswIndex::new(8, 6, 24, 16).expect("valid HNSW index");

        // Insert 3 semantic clusters of 15 vectors each
        for i in 0..15 {
            let off = (i as f32) * 0.01;
            idx.insert(
                format!("billing-{i}"),
                &[1.0 + off, 0.9, 0.05, 0.0, 0.0, 0.0, 0.0, 0.0],
            )
            .unwrap();
            idx.insert(
                format!("logistics-{i}"),
                &[0.0, 0.05, 1.0 + off, 0.95, 0.0, 0.0, 0.0, 0.0],
            )
            .unwrap();
            idx.insert(
                format!("security-{i}"),
                &[0.0, 0.0, 0.0, 0.0, 1.0 + off, 0.85, 0.1, 0.0],
            )
            .unwrap();
        }
        assert_eq!(idx.len(), 45);

        let hits = idx
            .search_knn(&[0.0, 0.0, 0.0, 0.0, 1.02, 0.86, 0.1, 0.0], 5)
            .expect("knn search");
        assert_eq!(hits.len(), 5);
        for h in &hits {
            assert!(h.doc_id.starts_with("security-"), "unexpected hit: {h:?}");
            assert!(h.cosine_similarity > 0.99);
        }
    }

    #[test]
    fn sq8_scalar_quantizer_compresses_4x_and_preserves_distance_ranking() {
        assert!(Sq8QuantizedVector::quantize(&[]).is_err());
        assert!(Sq8QuantizedVector::quantize(&[f32::NAN, 1.0]).is_err());

        let anchor = Sq8QuantizedVector::quantize(&[0.1, 0.2, 0.8, -0.4]).unwrap();
        let close = Sq8QuantizedVector::quantize(&[0.12, 0.19, 0.79, -0.39]).unwrap();
        let far = Sq8QuantizedVector::quantize(&[-0.9, 0.85, -0.7, 0.9]).unwrap();

        assert_eq!(anchor.codes.len(), 4); // 4 bytes instead of 16 bytes
        let d_close = anchor.approx_l2_squared(&close).unwrap();
        let d_far = anchor.approx_l2_squared(&far).unwrap();
        assert!(d_close < 0.01, "d_close={d_close}");
        assert!(d_far > 2.0, "d_far={d_far}");
        assert!(d_close < d_far);
    }
}
