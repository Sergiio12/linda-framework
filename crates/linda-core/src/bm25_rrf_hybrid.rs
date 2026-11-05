//! Okapi BM25 Sparse Lexical Inverted Index + Cormack-Clarke-Buettcher Reciprocal Rank Fusion
//! (`RRF`, SIGIR 2009) for Hybrid RAG & Multi-Modal Search (`bm25_rrf_hybrid`).

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Ranked lexical retrieval hit scored by Okapi BM25.
#[derive(Clone, Debug, PartialEq)]
pub struct Bm25Hit {
    pub doc_id: String,
    pub score: f64,
}

/// Hybrid retrieval hit produced by Reciprocal Rank Fusion (`RRF`).
#[derive(Clone, Debug, PartialEq)]
pub struct HybridFusionHit {
    pub doc_id: String,
    pub rrf_score: f64,
    pub matched_lists: usize,
}

#[derive(Debug, Default)]
struct Bm25State {
    doc_terms: BTreeMap<String, BTreeMap<String, u32>>,
    doc_lengths: BTreeMap<String, usize>,
    postings: BTreeMap<String, BTreeMap<String, u32>>,
    total_tokens: usize,
}

/// Thread-safe Okapi BM25 inverted index (`k1`, `b`).
#[derive(Debug)]
pub struct Bm25InvertedIndex {
    k1: f64,
    b: f64,
    state: RwLock<Bm25State>,
}

impl Bm25InvertedIndex {
    /// Creates an empty [`Bm25InvertedIndex`] with saturation `k1` (`0.1..=10.0`) and length
    /// normalization `b` (`0.0..=1.0`).
    pub fn new(k1: f64, b: f64) -> Result<Self, DomainError> {
        if !k1.is_finite() || !(0.1..=10.0).contains(&k1) {
            return Err(DomainError::validation(
                "invalid_bm25_k1",
                "k1 must be a finite number in 0.1..=10.0",
            ));
        }
        if !b.is_finite() || !(0.0..=1.0).contains(&b) {
            return Err(DomainError::validation(
                "invalid_bm25_b",
                "b must be a finite number in 0.0..=1.0",
            ));
        }
        Ok(Self {
            k1,
            b,
            state: RwLock::new(Bm25State::default()),
        })
    }

    #[must_use]
    pub const fn k1(&self) -> f64 {
        self.k1
    }

    #[must_use]
    pub const fn b(&self) -> f64 {
        self.b
    }

    /// Number of indexed documents.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .doc_lengths
            .len()
    }

    /// Returns `true` when no documents are indexed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Indexes or replaces `doc_id` with lexical `text`.
    pub fn upsert_document(
        &self,
        doc_id: impl Into<String>,
        text: &str,
    ) -> Result<(), DomainError> {
        let id = doc_id.into();
        if id.trim().is_empty() {
            return Err(DomainError::validation(
                "empty_bm25_doc_id",
                "doc_id must be non-empty",
            ));
        }
        let tokens = tokenize_lexical(text);
        let doc_len = tokens.len();
        let mut term_freqs: BTreeMap<String, u32> = BTreeMap::new();
        for tok in tokens {
            let entry = term_freqs.entry(tok).or_insert(0);
            *entry = entry.saturating_add(1);
        }

        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(old_terms) = guard.doc_terms.remove(&id) {
            if let Some(old_len) = guard.doc_lengths.remove(&id) {
                guard.total_tokens = guard.total_tokens.saturating_sub(old_len);
            }
            for term in old_terms.keys() {
                let mut remove_bucket = false;
                if let Some(bucket) = guard.postings.get_mut(term) {
                    bucket.remove(&id);
                    remove_bucket = bucket.is_empty();
                }
                if remove_bucket {
                    guard.postings.remove(term);
                }
            }
        }

        for (term, tf) in &term_freqs {
            guard
                .postings
                .entry(term.clone())
                .or_default()
                .insert(id.clone(), *tf);
        }
        guard.total_tokens = guard.total_tokens.saturating_add(doc_len);
        guard.doc_lengths.insert(id.clone(), doc_len);
        guard.doc_terms.insert(id, term_freqs);
        Ok(())
    }

    /// Evaluates an Okapi BM25 query and returns the top-`k` ranked [`Bm25Hit`]s.
    #[must_use]
    pub fn search(&self, query: &str, top_k: usize) -> Vec<Bm25Hit> {
        if top_k == 0 {
            return Vec::new();
        }
        let query_terms: BTreeSet<String> = tokenize_lexical(query).into_iter().collect();
        if query_terms.is_empty() {
            return Vec::new();
        }

        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let n_docs = guard.doc_lengths.len();
        if n_docs == 0 {
            return Vec::new();
        }
        let avgdl = (guard.total_tokens as f64 / n_docs as f64).max(1.0);
        let n_f64 = n_docs as f64;

        let mut scores: BTreeMap<String, f64> = BTreeMap::new();
        for term in &query_terms {
            let Some(postings) = guard.postings.get(term) else {
                continue;
            };
            let df = postings.len() as f64;
            let idf = (1.0 + (n_f64 - df + 0.5) / (df + 0.5)).ln();
            for (doc_id, &tf) in postings {
                let dl = guard.doc_lengths.get(doc_id).copied().unwrap_or(1) as f64;
                let tf_f = f64::from(tf);
                let norm = tf_f + self.k1 * (1.0 - self.b + self.b * (dl / avgdl));
                let delta = idf * ((tf_f * (self.k1 + 1.0)) / norm);
                *scores.entry(doc_id.clone()).or_insert(0.0) += delta;
            }
        }

        let mut hits: Vec<Bm25Hit> = scores
            .into_iter()
            .map(|(doc_id, score)| Bm25Hit { doc_id, score })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.doc_id.cmp(&b.doc_id))
        });
        hits.truncate(top_k);
        hits
    }
}

/// Cormack-Clarke-Buettcher Reciprocal Rank Fusion (`RRF_score(d) = \sum weight_i / (k + rank_i)`).
#[derive(Clone, Copy, Debug)]
pub struct ReciprocalRankFusion {
    smoothing_k: u32,
}

impl ReciprocalRankFusion {
    /// Creates a [`ReciprocalRankFusion`] combiner with smoothing constant `smoothing_k` (`1..=10_000`, standard `60`).
    pub fn new(smoothing_k: u32) -> Result<Self, DomainError> {
        if !(1..=10_000).contains(&smoothing_k) {
            return Err(DomainError::validation(
                "invalid_rrf_smoothing_k",
                "smoothing_k must be in 1..=10_000",
            ));
        }
        Ok(Self { smoothing_k })
    }

    #[must_use]
    pub const fn smoothing_k(&self) -> u32 {
        self.smoothing_k
    }

    /// Fuses weighted ranked document-ID lists (`1`-indexed ranks internally) into top-`k` [`HybridFusionHit`]s.
    #[must_use]
    pub fn fuse_weighted_lists(
        &self,
        ranked_lists: &[(&[String], f64)],
        top_k: usize,
    ) -> Vec<HybridFusionHit> {
        if top_k == 0 {
            return Vec::new();
        }
        let k_f64 = f64::from(self.smoothing_k);
        let mut accum: BTreeMap<String, (f64, usize)> = BTreeMap::new();

        for (list, weight) in ranked_lists {
            if !weight.is_finite() || *weight <= 0.0 {
                continue;
            }
            let mut seen_in_list = BTreeSet::new();
            let mut rank_1based = 0_usize;
            for doc_id in *list {
                if !seen_in_list.insert(doc_id.as_str()) {
                    continue;
                }
                rank_1based += 1;
                let contrib = *weight / (k_f64 + rank_1based as f64);
                let entry = accum.entry(doc_id.clone()).or_insert((0.0, 0));
                entry.0 += contrib;
                entry.1 += 1;
            }
        }

        let mut fused: Vec<HybridFusionHit> = accum
            .into_iter()
            .map(|(doc_id, (rrf_score, matched_lists))| HybridFusionHit {
                doc_id,
                rrf_score,
                matched_lists,
            })
            .collect();
        fused.sort_by(|a, b| {
            b.rrf_score
                .total_cmp(&a.rrf_score)
                .then_with(|| b.matched_lists.cmp(&a.matched_lists))
                .then_with(|| a.doc_id.cmp(&b.doc_id))
        });
        fused.truncate(top_k);
        fused
    }
}

fn tokenize_lexical(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(|tok| tok.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bm25_inverted_index_ranks_rare_discriminative_terms_and_normalizes_doc_length() {
        let idx = Bm25InvertedIndex::new(1.2, 0.75).expect("valid bm25 params");
        idx.upsert_document(
            "doc-short-exact",
            "zanzibar rebac causal zookie consistency",
        )
        .expect("doc1");
        idx.upsert_document(
            "doc-long-diluted",
            "consistency in databases with many words padding padding padding padding padding zookie",
        )
        .expect("doc2");
        idx.upsert_document("doc-unrelated", "windows winsock registered io kernel ring")
            .expect("doc3");

        let hits = idx.search("zanzibar zookie", 2);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].doc_id, "doc-short-exact");
        assert!(hits[0].score > hits[1].score);
        assert!(Bm25InvertedIndex::new(0.0, 0.75).is_err());
        assert!(Bm25InvertedIndex::new(1.2, 1.5).is_err());
    }

    #[test]
    fn reciprocal_rank_fusion_promotes_consensus_hits_across_sparse_and_dense_lists() {
        let rrf = ReciprocalRankFusion::new(60).expect("valid k=60");
        let dense_hnsw = vec![
            "doc-dense-only".to_owned(),
            "doc-consensus".to_owned(),
            "doc-tail".to_owned(),
        ];
        let sparse_bm25 = vec!["doc-sparse-only".to_owned(), "doc-consensus".to_owned()];
        let fused = rrf.fuse_weighted_lists(&[(&dense_hnsw, 1.0), (&sparse_bm25, 1.0)], 3);
        assert_eq!(fused[0].doc_id, "doc-consensus");
        assert_eq!(fused[0].matched_lists, 2);
        assert!(fused[0].rrf_score > fused[1].rrf_score);
        assert!(ReciprocalRankFusion::new(0).is_err());
    }
}
