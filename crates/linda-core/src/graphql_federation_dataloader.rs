//! Request-Scoped Batching DataLoader ($N+1$ Eliminator), Automatic Persisted Query (`APQ`)
//! Vault & GraphQL Depth/Alias/Complexity Firewall (`Spring for GraphQL` + `Netflix DGS` Killer).
//!
//! Protects GraphQL and federated BFF gateways in pure `std` Rust with zero reflection:
//! - [`QueryComplexityFirewall`]: statically analyzes incoming GraphQL documents before execution,
//!   enforcing `max_depth`, `max_aliases`, `max_total_cost` (including pagination multipliers like
//!   `first: 100` / `limit: 50`), and blocking `__schema` / `__type` introspection when disabled.
//! - [`PersistedQueryVault`]: caches verified query documents by 128-bit `FNV-1a` / SHA-style hash
//!   (`APQ`) and supports strict allowlist-only mode in production.
//! - [`BatchDataLoader`]: coalesces duplicate keys within a batch frame, splits into bounded
//!   `max_batch_size` chunks, memoizes resolved entities per request, and restores exact caller order.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

const FNV1A_64_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Errors emitted by [`QueryComplexityFirewall`], [`PersistedQueryVault`], and [`BatchDataLoader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphqlGatewayError {
    /// Invalid firewall or DataLoader limits.
    InvalidConfiguration(String),
    /// Malformed GraphQL document (e.g., unbalanced `{ ... }` braces or empty query).
    SyntaxError(String),
    /// Introspection (`__schema` / `__type`) is disabled in production.
    IntrospectionBlocked(String),
    /// Nesting depth exceeded `max_depth`.
    MaxDepthExceeded {
        /// Observed nesting depth.
        observed_depth: usize,
        /// Configured ceiling.
        max_depth: usize,
    },
    /// Alias amplification attack exceeded `max_aliases`.
    AliasAmplificationBlocked {
        /// Observed alias count.
        observed_aliases: usize,
        /// Configured ceiling.
        max_aliases: usize,
    },
    /// Estimated query cost exceeded `max_total_cost`.
    ComplexityBudgetExceeded {
        /// Computed query cost.
        computed_cost: u64,
        /// Configured budget.
        max_cost: u64,
    },
    /// Persisted query hash missing (`PersistedQueryNotFound`) or blocked by strict allowlist.
    PersistedQueryRejected(String),
    /// Downstream batch loader failed.
    BatchLoadFailed(String),
}

impl fmt::Display for GraphqlGatewayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => write!(f, "invalid GraphQL gateway config: {msg}"),
            Self::SyntaxError(msg) => write!(f, "GraphQL syntax error: {msg}"),
            Self::IntrospectionBlocked(field) => {
                write!(
                    f,
                    "GraphQL introspection field `{field}` is blocked by policy"
                )
            }
            Self::MaxDepthExceeded {
                observed_depth,
                max_depth,
            } => write!(
                f,
                "GraphQL query depth {observed_depth} exceeds max_depth {max_depth}"
            ),
            Self::AliasAmplificationBlocked {
                observed_aliases,
                max_aliases,
            } => write!(
                f,
                "GraphQL query aliases ({observed_aliases}) exceed max_aliases ({max_aliases})"
            ),
            Self::ComplexityBudgetExceeded {
                computed_cost,
                max_cost,
            } => write!(
                f,
                "GraphQL complexity cost {computed_cost} exceeds budget {max_cost}"
            ),
            Self::PersistedQueryRejected(msg) => write!(f, "persisted query rejected: {msg}"),
            Self::BatchLoadFailed(msg) => write!(f, "DataLoader batch failed: {msg}"),
        }
    }
}

impl Error for GraphqlGatewayError {}

/// Static analysis report produced by [`QueryComplexityFirewall::inspect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryInspectionReport {
    /// Maximum selection-set nesting depth observed.
    pub max_depth: usize,
    /// Number of field aliases (`alias: field`) detected outside arguments.
    pub alias_count: usize,
    /// Total selection fields counted.
    pub field_count: usize,
    /// Computed complexity score factoring pagination multipliers (`first` / `limit`).
    pub computed_cost: u64,
}

/// Pre-execution GraphQL AST/structural firewall defeating nested DoS and alias amplification.
#[derive(Debug, Clone)]
pub struct QueryComplexityFirewall {
    max_depth: usize,
    max_aliases: usize,
    max_total_cost: u64,
    block_introspection: bool,
}

impl QueryComplexityFirewall {
    /// Creates a new [`QueryComplexityFirewall`].
    pub fn new(
        max_depth: usize,
        max_aliases: usize,
        max_total_cost: u64,
        block_introspection: bool,
    ) -> Result<Self, GraphqlGatewayError> {
        if max_depth == 0 || max_total_cost == 0 {
            return Err(GraphqlGatewayError::InvalidConfiguration(
                "max_depth and max_total_cost must be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            max_depth,
            max_aliases,
            max_total_cost,
            block_introspection,
        })
    }

    /// Inspects `query` and enforces depth, alias, introspection, and complexity limits.
    pub fn inspect(&self, query: &str) -> Result<QueryInspectionReport, GraphqlGatewayError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err(GraphqlGatewayError::SyntaxError(
                "empty GraphQL document".to_owned(),
            ));
        }

        let bytes = trimmed.as_bytes();
        let mut idx = 0_usize;
        let mut brace_depth = 0_usize;
        let mut max_seen_depth = 0_usize;
        let mut paren_depth = 0_usize;
        let mut alias_count = 0_usize;
        let mut field_count = 0_usize;
        let mut computed_cost = 0_u64;
        let mut multiplier_stack: Vec<u64> = vec![1];
        let mut pending_multiplier = 1_u64;

        while idx < bytes.len() {
            let b = bytes[idx];
            if b == b'#' {
                while idx < bytes.len() && bytes[idx] != b'\n' {
                    idx += 1;
                }
                continue;
            }
            if b == b'"' {
                idx += 1;
                while idx < bytes.len() {
                    if bytes[idx] == b'\\' {
                        idx = (idx + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[idx] == b'"' {
                        idx += 1;
                        break;
                    }
                    idx += 1;
                }
                continue;
            }
            match b {
                b'(' => {
                    paren_depth += 1;
                    idx += 1;
                }
                b')' => {
                    if paren_depth == 0 {
                        return Err(GraphqlGatewayError::SyntaxError(
                            "unmatched `)` in GraphQL arguments".to_owned(),
                        ));
                    }
                    paren_depth -= 1;
                    idx += 1;
                }
                b'{' => {
                    brace_depth += 1;
                    if brace_depth > max_seen_depth {
                        max_seen_depth = brace_depth;
                    }
                    let parent_mult = multiplier_stack.last().copied().unwrap_or(1);
                    multiplier_stack.push(parent_mult.saturating_mul(pending_multiplier));
                    pending_multiplier = 1;
                    idx += 1;
                }
                b'}' => {
                    if brace_depth == 0 {
                        return Err(GraphqlGatewayError::SyntaxError(
                            "unmatched `}` in GraphQL selection set".to_owned(),
                        ));
                    }
                    brace_depth -= 1;
                    let _ = multiplier_stack.pop();
                    pending_multiplier = 1;
                    idx += 1;
                }
                b':' if paren_depth == 0 && brace_depth > 0 => {
                    alias_count += 1;
                    idx += 1;
                }
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    let start = idx;
                    while idx < bytes.len()
                        && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_')
                    {
                        idx += 1;
                    }
                    let ident = &trimmed[start..idx];
                    if paren_depth == 0 {
                        if self.block_introspection && (ident == "__schema" || ident == "__type") {
                            return Err(GraphqlGatewayError::IntrospectionBlocked(
                                ident.to_owned(),
                            ));
                        }
                        if brace_depth > 0
                            && !matches!(
                                ident,
                                "query" | "mutation" | "subscription" | "fragment" | "on"
                            )
                        {
                            let mut probe = idx;
                            while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
                                probe += 1;
                            }
                            // Only count actual field names (not the left side of `alias: field`)
                            if probe >= bytes.len() || bytes[probe] != b':' {
                                field_count += 1;
                                let mult = multiplier_stack.last().copied().unwrap_or(1);
                                computed_cost = computed_cost.saturating_add(mult);
                            }
                        }
                    } else if matches!(ident, "first" | "last" | "limit" | "pageSize") {
                        let mut probe = idx;
                        while probe < bytes.len()
                            && (bytes[probe].is_ascii_whitespace() || bytes[probe] == b':')
                        {
                            probe += 1;
                        }
                        let num_start = probe;
                        while probe < bytes.len() && bytes[probe].is_ascii_digit() {
                            probe += 1;
                        }
                        if probe > num_start {
                            if let Ok(n) = trimmed[num_start..probe].parse::<u64>() {
                                pending_multiplier = pending_multiplier.max(n.clamp(1, 10_000));
                            }
                        }
                    }
                }
                _ => {
                    idx += 1;
                }
            }
        }

        if brace_depth != 0 || paren_depth != 0 {
            return Err(GraphqlGatewayError::SyntaxError(
                "unbalanced braces or parentheses in GraphQL document".to_owned(),
            ));
        }
        if max_seen_depth == 0 {
            return Err(GraphqlGatewayError::SyntaxError(
                "GraphQL document contains no selection set `{ ... }`".to_owned(),
            ));
        }
        if max_seen_depth > self.max_depth {
            return Err(GraphqlGatewayError::MaxDepthExceeded {
                observed_depth: max_seen_depth,
                max_depth: self.max_depth,
            });
        }
        if alias_count > self.max_aliases {
            return Err(GraphqlGatewayError::AliasAmplificationBlocked {
                observed_aliases: alias_count,
                max_aliases: self.max_aliases,
            });
        }
        if computed_cost > self.max_total_cost {
            return Err(GraphqlGatewayError::ComplexityBudgetExceeded {
                computed_cost,
                max_cost: self.max_total_cost,
            });
        }

        Ok(QueryInspectionReport {
            max_depth: max_seen_depth,
            alias_count,
            field_count,
            computed_cost,
        })
    }
}

/// Automatic Persisted Queries (`APQ`) & strict allowlist vault.
#[derive(Debug, Clone)]
pub struct PersistedQueryVault {
    max_entries: usize,
    strict_allowlist_only: bool,
    queries_by_hash: BTreeMap<String, String>,
}

impl PersistedQueryVault {
    /// Creates a [`PersistedQueryVault`].
    pub fn new(
        max_entries: usize,
        strict_allowlist_only: bool,
    ) -> Result<Self, GraphqlGatewayError> {
        if max_entries == 0 {
            return Err(GraphqlGatewayError::InvalidConfiguration(
                "max_entries must be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            max_entries,
            strict_allowlist_only,
            queries_by_hash: BTreeMap::new(),
        })
    }

    /// Computes a deterministic 32-hex-char fingerprint for a GraphQL query string.
    #[must_use]
    pub fn compute_query_hash(query: &str) -> String {
        let mut h1 = FNV1A_64_OFFSET;
        let mut h2 = FNV1A_64_OFFSET ^ 0x9e37_79b9_7f4a_7c15;
        for &b in query.trim().as_bytes() {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(FNV1A_64_PRIME);
            h2 ^= u64::from(b.rotate_left(3));
            h2 = h2.wrapping_mul(FNV1A_64_PRIME);
        }
        format!("{h1:016x}{h2:016x}")
    }

    /// Pre-registers an approved persisted query and returns its hash.
    pub fn register_allowed_query(&mut self, query: &str) -> Result<String, GraphqlGatewayError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err(GraphqlGatewayError::SyntaxError(
                "persisted query must not be empty".to_owned(),
            ));
        }
        let hash = Self::compute_query_hash(trimmed);
        if !self.queries_by_hash.contains_key(&hash)
            && self.queries_by_hash.len() >= self.max_entries
        {
            return Err(GraphqlGatewayError::PersistedQueryRejected(
                "APQ cache capacity reached".to_owned(),
            ));
        }
        self.queries_by_hash
            .insert(hash.clone(), trimmed.to_owned());
        Ok(hash)
    }

    /// Resolves an APQ request given `(optional_hash, optional_query_body)`.
    pub fn resolve_apq(
        &mut self,
        query_hash: Option<&str>,
        query_body: Option<&str>,
    ) -> Result<String, GraphqlGatewayError> {
        match (query_hash, query_body) {
            (Some(hash), None) => self
                .queries_by_hash
                .get(hash.trim())
                .cloned()
                .ok_or_else(|| {
                    GraphqlGatewayError::PersistedQueryRejected("PersistedQueryNotFound".to_owned())
                }),
            (Some(hash), Some(body)) => {
                let computed = Self::compute_query_hash(body);
                if computed != hash.trim() {
                    return Err(GraphqlGatewayError::PersistedQueryRejected(
                        "provided APQ hash does not match query body".to_owned(),
                    ));
                }
                if self.strict_allowlist_only && !self.queries_by_hash.contains_key(&computed) {
                    return Err(GraphqlGatewayError::PersistedQueryRejected(
                        "ad-hoc query rejected by strict APQ allowlist".to_owned(),
                    ));
                }
                let _ = self.register_allowed_query(body)?;
                Ok(body.trim().to_owned())
            }
            (None, Some(body)) => {
                if self.strict_allowlist_only {
                    return Err(GraphqlGatewayError::PersistedQueryRejected(
                        "persisted query hash required in strict allowlist mode".to_owned(),
                    ));
                }
                Ok(body.trim().to_owned())
            }
            (None, None) => Err(GraphqlGatewayError::PersistedQueryRejected(
                "neither query hash nor query body provided".to_owned(),
            )),
        }
    }
}

/// Request-scoped DataLoader eliminating $N+1$ database queries via key deduplication,
/// bounded chunking, and per-request memoization.
#[derive(Debug, Clone)]
pub struct BatchDataLoader<K: Ord + Clone, V: Clone> {
    max_batch_size: usize,
    memo_cache: BTreeMap<K, V>,
    batch_invocations: usize,
}

impl<K: Ord + Clone, V: Clone> BatchDataLoader<K, V> {
    /// Creates a new request-scoped [`BatchDataLoader`] with `max_batch_size`.
    pub fn new(max_batch_size: usize) -> Result<Self, GraphqlGatewayError> {
        if max_batch_size == 0 {
            return Err(GraphqlGatewayError::InvalidConfiguration(
                "max_batch_size must be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            max_batch_size,
            memo_cache: BTreeMap::new(),
            batch_invocations: 0,
        })
    }

    /// Number of underlying batch round-trips executed so far.
    #[must_use]
    pub const fn batch_invocations(&self) -> usize {
        self.batch_invocations
    }

    /// Resolves `requested_keys` in exact caller order, deduplicating uncached keys into
    /// chunks of at most `max_batch_size`.
    pub fn load_many<F>(
        &mut self,
        requested_keys: &[K],
        mut batch_fn: F,
    ) -> Result<Vec<Option<V>>, GraphqlGatewayError>
    where
        F: FnMut(&[K]) -> Result<BTreeMap<K, V>, String>,
    {
        let mut missing_unique = BTreeSet::new();
        for key in requested_keys {
            if !self.memo_cache.contains_key(key) {
                missing_unique.insert(key.clone());
            }
        }
        let missing_vec: Vec<K> = missing_unique.into_iter().collect();
        for chunk in missing_vec.chunks(self.max_batch_size) {
            self.batch_invocations += 1;
            let fetched = batch_fn(chunk).map_err(GraphqlGatewayError::BatchLoadFailed)?;
            for (k, v) in fetched {
                self.memo_cache.insert(k, v);
            }
        }
        Ok(requested_keys
            .iter()
            .map(|k| self.memo_cache.get(k).cloned())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complexity_firewall_blocks_deep_nesting_alias_amplification_introspection_and_cost() {
        let fw = QueryComplexityFirewall::new(4, 3, 250, true).expect("firewall");

        let ok_report = fw
            .inspect("query { owners(first: 10) { id name pets { id species } } }")
            .expect("legitimate query passes");
        assert_eq!(ok_report.max_depth, 3);
        assert!(ok_report.computed_cost < 250);

        // 1. Introspection blocked
        assert!(matches!(
            fw.inspect("query { __schema { types { name } } }"),
            Err(GraphqlGatewayError::IntrospectionBlocked(_))
        ));

        // 2. Alias amplification blocked (4 aliases > 3)
        assert!(matches!(
            fw.inspect("query { a1: pet { id } a2: pet { id } a3: pet { id } a4: pet { id } }"),
            Err(GraphqlGatewayError::AliasAmplificationBlocked {
                observed_aliases: 4,
                max_aliases: 3
            })
        ));

        // 3. Pagination cost explosion blocked (`first: 100` * nested `first: 50` > 250)
        assert!(matches!(
            fw.inspect("query { owners(first: 100) { pets(first: 50) { visits { id } } } }"),
            Err(GraphqlGatewayError::ComplexityBudgetExceeded { .. })
        ));
    }

    #[test]
    fn batch_dataloader_eliminates_n_plus_1_and_apq_enforces_strict_allowlist() {
        let mut loader = BatchDataLoader::<u64, String>::new(3).expect("loader");
        // 8 requested keys with duplicates -> only 4 unique keys -> 2 chunks of size <= 3!
        let resolved = loader
            .load_many(&[10, 20, 10, 30, 20, 40, 10, 30], |chunk| {
                Ok(chunk
                    .iter()
                    .map(|&id| (id, format!("owner-{id}")))
                    .collect())
            })
            .expect("batch load");
        assert_eq!(loader.batch_invocations(), 2);
        assert_eq!(resolved[0].as_deref(), Some("owner-10"));
        assert_eq!(resolved[5].as_deref(), Some("owner-40"));

        // Second call with already-memoized keys -> 0 new database round-trips!
        let _ = loader
            .load_many(&[40, 10, 20], |_chunk| Err("should not hit DB".to_owned()))
            .expect("memoized");
        assert_eq!(loader.batch_invocations(), 2);

        let mut apq = PersistedQueryVault::new(64, true).expect("apq");
        let h = apq
            .register_allowed_query("query { health { status } }")
            .expect("register");
        assert_eq!(
            apq.resolve_apq(Some(&h), None).expect("hash lookup"),
            "query { health { status } }"
        );
        assert!(apq.resolve_apq(None, Some("query { adHoc }")).is_err());
    }
}
