//! Zero-Reflection Bounded Distributed Session Vault (`BoundedSessionVault`) surpassing
//! `Spring Session` with mandatory post-authentication session-fixation ID rotation,
//! per-principal concurrency caps, dual sliding/absolute TTLs & constant-time client binding.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{PoisonError, RwLock};

/// FNV-1a 64-bit offset basis for client binding fingerprints.
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime.
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Concurrency enforcement mode when a principal exceeds `max_per_principal` active sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionConcurrencyPolicy {
    /// Evicts the least-recently-touched session belonging to that principal (`maximumSessions` kick-oldest).
    EvictOldest,
    /// Rejects creating a new session until an existing session expires or logs out (`maxSessionsPreventsLogin`).
    RejectNew,
}

/// Errors returned by [`BoundedSessionVault`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionVaultError {
    /// Vault capacity or TTL parameters violated invariants (`idle_ttl_secs <= abs_ttl_secs`, non-zero limits).
    InvalidVaultLimits,
    /// Principal ID, session ID, or client fingerprint was empty or collided.
    InvalidSessionIdentifier,
    /// Session does not exist or has already been invalidated.
    SessionNotFound,
    /// Session exceeded either its sliding idle TTL or its hard absolute lifetime.
    SessionExpired,
    /// Client network/User-Agent binding fingerprint diverged (potential session hijacking).
    ClientFingerprintMismatch,
    /// Principal reached `max_per_principal` under [`SessionConcurrencyPolicy::RejectNew`].
    ConcurrentSessionsExceeded { max_per_principal: usize },
}

impl fmt::Display for SessionVaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidVaultLimits => f.write_str(
                "invalid session vault limits (expected non-zero capacities and 0 < idle_ttl_secs <= abs_ttl_secs)",
            ),
            Self::InvalidSessionIdentifier => {
                f.write_str("session_id, principal_id, and client_fingerprint must be non-empty and unique")
            }
            Self::SessionNotFound => f.write_str("session not found"),
            Self::SessionExpired => f.write_str("session expired"),
            Self::ClientFingerprintMismatch => {
                f.write_str("session client binding fingerprint mismatch")
            }
            Self::ConcurrentSessionsExceeded { max_per_principal } => write!(
                f,
                "concurrent session limit ({max_per_principal}) exceeded for principal"
            ),
        }
    }
}

impl std::error::Error for SessionVaultError {}

/// Immutable snapshot of one active session inside [`BoundedSessionVault`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub session_id: String,
    pub principal_id: String,
    pub client_fingerprint_hash: u64,
    pub issued_at_secs: u64,
    pub last_touched_secs: u64,
    pub abs_expires_secs: u64,
    pub rotation_generation: u32,
}

impl SessionRecord {
    pub const fn is_expired_at(&self, now_secs: u64, idle_ttl_secs: u64) -> bool {
        now_secs >= self.abs_expires_secs
            || now_secs.saturating_sub(self.last_touched_secs) >= idle_ttl_secs
    }
}

/// Thread-safe bounded session vault with fixation-safe rotation and constant-time binding checks.
pub struct BoundedSessionVault {
    max_total_sessions: usize,
    max_per_principal: usize,
    idle_ttl_secs: u64,
    abs_ttl_secs: u64,
    policy: SessionConcurrencyPolicy,
    sessions: RwLock<BTreeMap<String, SessionRecord>>,
}

impl fmt::Debug for BoundedSessionVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let guard = self.sessions.read().unwrap_or_else(PoisonError::into_inner);
        f.debug_struct("BoundedSessionVault")
            .field("max_total_sessions", &self.max_total_sessions)
            .field("max_per_principal", &self.max_per_principal)
            .field("idle_ttl_secs", &self.idle_ttl_secs)
            .field("abs_ttl_secs", &self.abs_ttl_secs)
            .field("active_sessions", &guard.len())
            .finish()
    }
}

impl BoundedSessionVault {
    pub fn new(
        max_total_sessions: usize,
        max_per_principal: usize,
        idle_ttl_secs: u64,
        abs_ttl_secs: u64,
        policy: SessionConcurrencyPolicy,
    ) -> Result<Self, SessionVaultError> {
        if max_total_sessions == 0
            || max_per_principal == 0
            || max_per_principal > max_total_sessions
            || idle_ttl_secs == 0
            || idle_ttl_secs > abs_ttl_secs
        {
            return Err(SessionVaultError::InvalidVaultLimits);
        }
        Ok(Self {
            max_total_sessions,
            max_per_principal,
            idle_ttl_secs,
            abs_ttl_secs,
            policy,
            sessions: RwLock::new(BTreeMap::new()),
        })
    }

    pub const fn max_per_principal(&self) -> usize {
        self.max_per_principal
    }

    pub const fn idle_ttl_secs(&self) -> u64 {
        self.idle_ttl_secs
    }

    pub const fn abs_ttl_secs(&self) -> u64 {
        self.abs_ttl_secs
    }

    /// Issues a brand-new authenticated session, pruning expired entries and enforcing
    /// per-principal and global concurrency limits.
    pub fn issue_session(
        &self,
        principal_id: &str,
        session_id: &str,
        client_fingerprint: &str,
        now_secs: u64,
    ) -> Result<SessionRecord, SessionVaultError> {
        let pid = principal_id.trim();
        let sid = session_id.trim();
        let fp = client_fingerprint.trim();
        if pid.is_empty() || sid.is_empty() || fp.is_empty() {
            return Err(SessionVaultError::InvalidSessionIdentifier);
        }
        let mut guard = self
            .sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let idle = self.idle_ttl_secs;
        guard.retain(|_, rec| !rec.is_expired_at(now_secs, idle));
        if guard.contains_key(sid) {
            return Err(SessionVaultError::InvalidSessionIdentifier);
        }

        let mut principal_sessions: Vec<(String, u64)> = guard
            .values()
            .filter(|r| r.principal_id == pid)
            .map(|r| (r.session_id.clone(), r.last_touched_secs))
            .collect();
        principal_sessions.sort_by_key(|(_, touched)| *touched);

        if principal_sessions.len() >= self.max_per_principal {
            match self.policy {
                SessionConcurrencyPolicy::RejectNew => {
                    return Err(SessionVaultError::ConcurrentSessionsExceeded {
                        max_per_principal: self.max_per_principal,
                    });
                }
                SessionConcurrencyPolicy::EvictOldest => {
                    let drop_count =
                        (principal_sessions.len() + 1).saturating_sub(self.max_per_principal);
                    for (evict_id, _) in principal_sessions.into_iter().take(drop_count) {
                        guard.remove(&evict_id);
                    }
                }
            }
        }

        if guard.len() >= self.max_total_sessions {
            if let Some(oldest_global_id) = guard
                .values()
                .min_by_key(|r| r.last_touched_secs)
                .map(|r| r.session_id.clone())
            {
                guard.remove(&oldest_global_id);
            }
        }

        let record = SessionRecord {
            session_id: sid.to_owned(),
            principal_id: pid.to_owned(),
            client_fingerprint_hash: fingerprint_fnv1a64(fp),
            issued_at_secs: now_secs,
            last_touched_secs: now_secs,
            abs_expires_secs: now_secs.saturating_add(self.abs_ttl_secs),
            rotation_generation: 0,
        };
        guard.insert(sid.to_owned(), record.clone());
        Ok(record)
    }

    /// Atomically invalidates `old_session_id` and mints `new_session_id` on privilege
    /// elevation (login / MFA step-up), eliminating session-fixation attacks while keeping
    /// the original hard `abs_expires_secs` ceiling.
    pub fn rotate_on_privilege_change(
        &self,
        old_session_id: &str,
        new_session_id: &str,
        now_secs: u64,
    ) -> Result<SessionRecord, SessionVaultError> {
        let old_id = old_session_id.trim();
        let new_id = new_session_id.trim();
        if old_id.is_empty() || new_id.is_empty() || old_id == new_id {
            return Err(SessionVaultError::InvalidSessionIdentifier);
        }
        let mut guard = self
            .sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.contains_key(new_id) {
            return Err(SessionVaultError::InvalidSessionIdentifier);
        }
        let existing = guard
            .remove(old_id)
            .ok_or(SessionVaultError::SessionNotFound)?;
        if existing.is_expired_at(now_secs, self.idle_ttl_secs) {
            return Err(SessionVaultError::SessionExpired);
        }
        let rotated = SessionRecord {
            session_id: new_id.to_owned(),
            principal_id: existing.principal_id,
            client_fingerprint_hash: existing.client_fingerprint_hash,
            issued_at_secs: existing.issued_at_secs,
            last_touched_secs: now_secs,
            abs_expires_secs: existing.abs_expires_secs,
            rotation_generation: existing.rotation_generation.saturating_add(1),
        };
        guard.insert(new_id.to_owned(), rotated.clone());
        Ok(rotated)
    }

    /// Validates client binding in constant time, enforces both sliding-idle and absolute TTLs,
    /// and advances `last_touched_secs`.
    pub fn validate_and_touch(
        &self,
        session_id: &str,
        client_fingerprint: &str,
        now_secs: u64,
    ) -> Result<SessionRecord, SessionVaultError> {
        let sid = session_id.trim();
        let expected_fp = fingerprint_fnv1a64(client_fingerprint.trim());
        let mut guard = self
            .sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(rec) = guard.get_mut(sid) else {
            return Err(SessionVaultError::SessionNotFound);
        };
        if rec.is_expired_at(now_secs, self.idle_ttl_secs) {
            guard.remove(sid);
            return Err(SessionVaultError::SessionExpired);
        }
        // Constant-time 64-bit bitwise comparison against timing side-channels.
        let diff = rec.client_fingerprint_hash ^ expected_fp;
        if diff != 0 {
            return Err(SessionVaultError::ClientFingerprintMismatch);
        }
        rec.last_touched_secs = now_secs;
        Ok(rec.clone())
    }

    /// Revokes all active sessions belonging to `principal_id` (global sign-out), returning the count removed.
    pub fn revoke_principal_sessions(&self, principal_id: &str) -> usize {
        let pid = principal_id.trim();
        let mut guard = self
            .sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let before = guard.len();
        guard.retain(|_, rec| rec.principal_id != pid);
        before.saturating_sub(guard.len())
    }
}

fn fingerprint_fnv1a64(raw: &str) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for b in raw.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_session_against_fixation_and_enforces_fingerprint_and_dual_ttls() {
        let vault =
            BoundedSessionVault::new(128, 2, 300, 1_800, SessionConcurrencyPolicy::EvictOldest)
                .expect("valid session vault");
        let s1 = vault
            .issue_session("user-42", "sess-initial", "10.0.1.0/24|EdgeWin10", 1_000)
            .expect("issued");
        assert_eq!(s1.rotation_generation, 0);

        let rotated = vault
            .rotate_on_privilege_change("sess-initial", "sess-post-mfa", 1_050)
            .expect("rotated");
        assert_eq!(rotated.rotation_generation, 1);
        assert_eq!(rotated.abs_expires_secs, 2_800);
        assert_eq!(
            vault.validate_and_touch("sess-initial", "10.0.1.0/24|EdgeWin10", 1_060),
            Err(SessionVaultError::SessionNotFound)
        );
        assert_eq!(
            vault.validate_and_touch("sess-post-mfa", "203.0.113.0/24|Curl", 1_060),
            Err(SessionVaultError::ClientFingerprintMismatch)
        );
        let touched = vault
            .validate_and_touch("sess-post-mfa", "10.0.1.0/24|EdgeWin10", 1_200)
            .expect("sliding touch");
        assert_eq!(touched.last_touched_secs, 1_200);
        // Idle timeout exceeded (1_200 + 300 = 1_500).
        assert_eq!(
            vault.validate_and_touch("sess-post-mfa", "10.0.1.0/24|EdgeWin10", 1_501),
            Err(SessionVaultError::SessionExpired)
        );
    }

    #[test]
    fn enforces_per_principal_concurrency_eviction_and_reject_new_policies() {
        let evict_vault =
            BoundedSessionVault::new(64, 2, 600, 3_600, SessionConcurrencyPolicy::EvictOldest)
                .expect("evict vault");
        evict_vault
            .issue_session("alice", "s-1", "fp-a", 100)
            .expect("s-1");
        evict_vault
            .issue_session("alice", "s-2", "fp-a", 110)
            .expect("s-2");
        evict_vault
            .issue_session("alice", "s-3", "fp-a", 120)
            .expect("s-3 evicts s-1");
        assert_eq!(
            evict_vault.validate_and_touch("s-1", "fp-a", 125),
            Err(SessionVaultError::SessionNotFound)
        );
        assert!(evict_vault.validate_and_touch("s-2", "fp-a", 125).is_ok());
        assert_eq!(evict_vault.revoke_principal_sessions("alice"), 2);

        let reject_vault =
            BoundedSessionVault::new(64, 1, 600, 3_600, SessionConcurrencyPolicy::RejectNew)
                .expect("reject vault");
        reject_vault
            .issue_session("bob", "b-1", "fp-b", 200)
            .expect("b-1");
        assert_eq!(
            reject_vault.issue_session("bob", "b-2", "fp-b", 205),
            Err(SessionVaultError::ConcurrentSessionsExceeded {
                max_per_principal: 1
            })
        );
    }
}
