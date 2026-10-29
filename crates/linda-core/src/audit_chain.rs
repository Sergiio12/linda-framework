//! Cryptographic SHA-256 hash-chained tamper-evident audit ledger (`linda_core::audit_chain`).
//!
//! Provides an append-only Clean Architecture [`AuditLogPort`] where every entry
//! commits via FIPS 180-4 SHA-256 to its predecessor's `entry_hash_hex` starting
//! from [`GENESIS_AUDIT_HASH`]. Any out-of-band SQL mutation, row deletion, or
//! sequence reordering is mathematically detected by [`verify_audit_chain`].

use crate::architecture::{redact_connection_url, DomainError, ExecutionContext};
use crate::security_policy::constant_time_eq;
use crate::webhook::sha256;
use std::fmt;
use std::sync::RwLock;

/// Canonical 64-hex-zero genesis anchor for sequence `1` of an audit chain.
pub const GENESIS_AUDIT_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// Uncommitted audit event draft prepared by an Application Use Case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecordDraft {
    pub occurred_at_millis: u64,
    pub actor: Option<String>,
    pub tenant: Option<String>,
    pub action: String,
    pub resource_id: String,
    pub correlation_id: String,
    pub metadata_json: String,
}

impl AuditRecordDraft {
    /// Builds a draft directly from a Clean Architecture [`ExecutionContext`],
    /// redacting any connection-string credentials inside `metadata_json`.
    pub fn from_context(
        ctx: &ExecutionContext,
        action: impl Into<String>,
        resource_id: impl Into<String>,
        metadata_json: impl Into<String>,
        occurred_at_millis: u64,
    ) -> Self {
        let raw_meta = metadata_json.into();
        Self {
            occurred_at_millis,
            actor: ctx.actor().map(str::to_owned),
            tenant: ctx.tenant().map(str::to_owned),
            action: action.into(),
            resource_id: resource_id.into(),
            correlation_id: ctx.correlation_id().to_owned(),
            metadata_json: redact_connection_url(&raw_meta),
        }
    }
}

/// Immutable, SHA-256 hash-chained audit ledger entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainedAuditEntry {
    pub sequence: u64,
    pub occurred_at_millis: u64,
    pub actor: Option<String>,
    pub tenant: Option<String>,
    pub action: String,
    pub resource_id: String,
    pub correlation_id: String,
    pub metadata_json: String,
    pub prev_hash_hex: String,
    pub entry_hash_hex: String,
}

impl ChainedAuditEntry {
    /// Deterministically computes the canonical SHA-256 digest hex (`64` lowercase chars)
    /// binding all fields of this entry to `prev_hash_hex`.
    #[must_use]
    pub fn compute_expected_hash(&self) -> String {
        compute_audit_entry_hash(
            self.sequence,
            self.occurred_at_millis,
            self.actor.as_deref(),
            self.tenant.as_deref(),
            &self.action,
            &self.resource_id,
            &self.correlation_id,
            &self.metadata_json,
            &self.prev_hash_hex,
        )
    }
}

/// Computes the canonical length-prefixed SHA-256 digest for a chained audit entry.
///
/// Length-prefixing every variable-length field eliminates delimiter-collision
/// ambiguity (`"a|b"` vs `"a"` + `"b"`).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn compute_audit_entry_hash(
    sequence: u64,
    occurred_at_millis: u64,
    actor: Option<&str>,
    tenant: Option<&str>,
    action: &str,
    resource_id: &str,
    correlation_id: &str,
    metadata_json: &str,
    prev_hash_hex: &str,
) -> String {
    let actor_s = actor.unwrap_or("");
    let tenant_s = tenant.unwrap_or("");
    let canonical = format!(
        "v1|seq={sequence}|ts={occurred_at_millis}|actor={}:{actor_s}|tenant={}:{tenant_s}|\
         act={}:{action}|res={}:{resource_id}|corr={}:{correlation_id}|meta={}:{metadata_json}|prev={prev_hash_hex}",
        actor_s.len(),
        tenant_s.len(),
        action.len(),
        resource_id.len(),
        correlation_id.len(),
        metadata_json.len(),
    );
    hex_encode_32(&sha256(canonical.as_bytes()))
}

fn hex_encode_32(digest: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Exact integrity violation detected while auditing a hash-chained ledger slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditChainViolation {
    SequenceGap {
        expected_sequence: u64,
        actual_sequence: u64,
    },
    BrokenPreviousLink {
        sequence: u64,
        expected_prev_hash: String,
        actual_prev_hash: String,
    },
    TamperedEntryHash {
        sequence: u64,
        expected_hash: String,
        actual_hash: String,
    },
}

impl fmt::Display for AuditChainViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SequenceGap {
                expected_sequence,
                actual_sequence,
            } => write!(
                f,
                "audit chain sequence gap: expected {expected_sequence}, got {actual_sequence}"
            ),
            Self::BrokenPreviousLink {
                sequence,
                expected_prev_hash,
                actual_prev_hash,
            } => write!(
                f,
                "audit chain broken prev_hash at sequence {sequence}: expected {expected_prev_hash}, got {actual_prev_hash}"
            ),
            Self::TamperedEntryHash {
                sequence,
                expected_hash,
                actual_hash,
            } => write!(
                f,
                "audit entry {sequence} tampered: expected SHA-256 {expected_hash}, got {actual_hash}"
            ),
        }
    }
}

impl std::error::Error for AuditChainViolation {}

/// Verifies a contiguous slice of [`ChainedAuditEntry`] records starting from
/// `expected_first_sequence` (`1` for genesis) and `expected_anchor_prev_hash`
/// ([`GENESIS_AUDIT_HASH`] for genesis).
pub fn verify_audit_chain(
    entries: &[ChainedAuditEntry],
    expected_first_sequence: u64,
    expected_anchor_prev_hash: &str,
) -> Result<(), AuditChainViolation> {
    let mut expected_seq = expected_first_sequence;
    let mut expected_prev = expected_anchor_prev_hash.to_owned();

    for entry in entries {
        if entry.sequence != expected_seq {
            return Err(AuditChainViolation::SequenceGap {
                expected_sequence: expected_seq,
                actual_sequence: entry.sequence,
            });
        }
        if !constant_time_eq(entry.prev_hash_hex.as_bytes(), expected_prev.as_bytes()) {
            return Err(AuditChainViolation::BrokenPreviousLink {
                sequence: entry.sequence,
                expected_prev_hash: expected_prev,
                actual_prev_hash: entry.prev_hash_hex.clone(),
            });
        }
        let recomputed = entry.compute_expected_hash();
        if !constant_time_eq(recomputed.as_bytes(), entry.entry_hash_hex.as_bytes()) {
            return Err(AuditChainViolation::TamperedEntryHash {
                sequence: entry.sequence,
                expected_hash: recomputed,
                actual_hash: entry.entry_hash_hex.clone(),
            });
        }
        expected_prev = entry.entry_hash_hex.clone();
        expected_seq = expected_seq.saturating_add(1);
    }
    Ok(())
}

/// Clean Architecture Application Port for tamper-evident audit ledgers.
pub trait AuditLogPort: Send + Sync {
    /// Appends a new audit record chained onto the current ledger tail.
    fn record(&self, draft: AuditRecordDraft) -> Result<ChainedAuditEntry, DomainError>;

    /// Returns all committed entries in sequence order and verifies full chain integrity.
    fn verified_entries(&self) -> Result<Vec<ChainedAuditEntry>, DomainError>;
}

/// Thread-safe in-memory [`AuditLogPort`] adapter for slice tests and compliance checks.
pub struct InMemoryAuditLedger {
    entries: RwLock<Vec<ChainedAuditEntry>>,
}

impl Default for InMemoryAuditLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryAuditLedger {
    pub const fn new() -> Self {
        Self {
            entries: RwLock::new(Vec::new()),
        }
    }
}

impl AuditLogPort for InMemoryAuditLedger {
    fn record(&self, draft: AuditRecordDraft) -> Result<ChainedAuditEntry, DomainError> {
        if draft.action.trim().is_empty() || draft.resource_id.trim().is_empty() {
            return Err(DomainError::validation(
                "AUDIT_INVALID_DRAFT",
                "action and resource_id must not be empty",
            ));
        }
        let mut guard = self
            .entries
            .write()
            .map_err(|_| DomainError::infrastructure("AUDIT_LOCK_POISONED", "RwLock poisoned"))?;

        let (sequence, prev_hash_hex) = match guard.last() {
            Some(tail) => (tail.sequence.saturating_add(1), tail.entry_hash_hex.clone()),
            None => (1, GENESIS_AUDIT_HASH.to_owned()),
        };

        let entry_hash_hex = compute_audit_entry_hash(
            sequence,
            draft.occurred_at_millis,
            draft.actor.as_deref(),
            draft.tenant.as_deref(),
            &draft.action,
            &draft.resource_id,
            &draft.correlation_id,
            &draft.metadata_json,
            &prev_hash_hex,
        );

        let entry = ChainedAuditEntry {
            sequence,
            occurred_at_millis: draft.occurred_at_millis,
            actor: draft.actor,
            tenant: draft.tenant,
            action: draft.action,
            resource_id: draft.resource_id,
            correlation_id: draft.correlation_id,
            metadata_json: draft.metadata_json,
            prev_hash_hex,
            entry_hash_hex,
        };
        guard.push(entry.clone());
        Ok(entry)
    }

    fn verified_entries(&self) -> Result<Vec<ChainedAuditEntry>, DomainError> {
        let guard = self
            .entries
            .read()
            .map_err(|_| DomainError::infrastructure("AUDIT_LOCK_POISONED", "RwLock poisoned"))?;
        verify_audit_chain(&guard, 1, GENESIS_AUDIT_HASH)
            .map_err(|v| DomainError::conflict("AUDIT_CHAIN_TAMPERED", v.to_string()))?;
        Ok(guard.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_chain_links_entries_redacts_urls_and_pinpoints_tampering_or_deletion() {
        let ledger = InMemoryAuditLedger::new();
        let ctx = ExecutionContext::new("corr-audit-1")
            .with_actor("admin-01")
            .with_tenant("clinica-sur");

        let e1 = ledger
            .record(AuditRecordDraft::from_context(
                &ctx,
                "owner.update",
                "owner-77",
                "postgres://root:SuperSecret123@db.internal:5432/pets",
                1_760_000_000_000,
            ))
            .unwrap();
        assert_eq!(e1.sequence, 1);
        assert_eq!(e1.prev_hash_hex, GENESIS_AUDIT_HASH);
        assert!(!e1.metadata_json.contains("SuperSecret123"));

        let e2 = ledger
            .record(AuditRecordDraft::from_context(
                &ctx,
                "pet.delete",
                "pet-99",
                r#"{"reason":"duplicate"}"#,
                1_760_000_005_000,
            ))
            .unwrap();
        assert_eq!(e2.sequence, 2);
        assert_eq!(e2.prev_hash_hex, e1.entry_hash_hex);

        let mut chain = ledger.verified_entries().unwrap();
        assert_eq!(chain.len(), 2);

        // Mutating a single character in entry #1 breaks entry #1's hash!
        let mut mutated = chain.clone();
        mutated[0].resource_id = "owner-88".to_owned();
        assert!(matches!(
            verify_audit_chain(&mutated, 1, GENESIS_AUDIT_HASH),
            Err(AuditChainViolation::TamperedEntryHash { sequence: 1, .. })
        ));

        // Deleting entry #1 breaks sequence continuity!
        chain.remove(0);
        assert!(matches!(
            verify_audit_chain(&chain, 1, GENESIS_AUDIT_HASH),
            Err(AuditChainViolation::SequenceGap {
                expected_sequence: 1,
                actual_sequence: 2
            })
        ));
    }
}
