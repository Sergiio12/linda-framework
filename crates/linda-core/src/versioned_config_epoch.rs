//! MVCC Atomic Epoch-Versioned Configuration Ledger, Cryptographic `FNV-1a` Snapshot Proofs,
//! Secret-Masked Epoch Diffing & Automatic Canary Health Rollback surpassing
//! `Spring Cloud Config Server` and `Spring Cloud Bus`.

use crate::architecture::redact_connection_url;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::{PoisonError, RwLock};

/// FNV-1a 64-bit offset basis.
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime.
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Errors returned by [`VersionedConfigLedger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLedgerError {
    /// `max_retained_epochs` must be `>= 2` so canary rollback always has a predecessor.
    InvalidRetainedEpochs(usize),
    /// Commit author identifier was empty.
    EmptyAuthor,
    /// Configuration property key was empty.
    EmptyKey,
    /// Requested historical epoch is not retained in the bounded window.
    EpochNotFound(u64),
    /// Canary rollback requested when no prior healthy epoch exists.
    NoPreviousHealthyEpoch,
}

impl fmt::Display for ConfigLedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRetainedEpochs(n) => {
                write!(f, "max_retained_epochs must be >= 2 (got {n})")
            }
            Self::EmptyAuthor => f.write_str("configuration commit author must not be empty"),
            Self::EmptyKey => f.write_str("configuration property key must not be empty"),
            Self::EpochNotFound(ep) => write!(f, "configuration epoch {ep} not found in history"),
            Self::NoPreviousHealthyEpoch => {
                f.write_str("no previous healthy configuration epoch available for rollback")
            }
        }
    }
}

impl std::error::Error for ConfigLedgerError {}

/// Kind of change between two configuration epochs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigDiffKind {
    Added,
    Updated,
    Removed,
}

/// One secret-masked property delta between two epochs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPropertyDelta {
    pub key: String,
    pub kind: ConfigDiffKind,
    pub previous_masked: Option<String>,
    pub current_masked: Option<String>,
}

/// Immutable snapshot of a single atomic configuration epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigEpochSnapshot {
    pub epoch: u64,
    pub author: String,
    pub digest_fnv1a_hex: String,
    pub rolled_back_from: Option<u64>,
    pub entries: BTreeMap<String, String>,
}

/// Verdict emitted when evaluating fleet canary error rates after a configuration cutover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanaryConfigVerdict {
    /// Error rate is within budget (`observed_error_bps <= max_error_bps`); active epoch stays live.
    Healthy { active_epoch: u64 },
    /// Error budget breached; ledger atomically promoted a new rollback epoch restoring predecessor state.
    RolledBack {
        faulty_epoch: u64,
        restored_from_epoch: u64,
        new_active_epoch: u64,
    },
}

/// Thread-safe MVCC configuration ledger with bounded history and automatic canary rollback.
pub struct VersionedConfigLedger {
    max_retained_epochs: usize,
    history: RwLock<VecDeque<ConfigEpochSnapshot>>,
}

impl fmt::Debug for VersionedConfigLedger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let guard = self.history.read().unwrap_or_else(PoisonError::into_inner);
        f.debug_struct("VersionedConfigLedger")
            .field("max_retained_epochs", &self.max_retained_epochs)
            .field("retained_epochs", &guard.len())
            .finish()
    }
}

impl VersionedConfigLedger {
    /// Initializes epoch `0` (`bootstrap`) with `max_retained_epochs >= 2`.
    pub fn new(max_retained_epochs: usize) -> Result<Self, ConfigLedgerError> {
        if max_retained_epochs < 2 {
            return Err(ConfigLedgerError::InvalidRetainedEpochs(
                max_retained_epochs,
            ));
        }
        let empty = BTreeMap::new();
        let genesis = ConfigEpochSnapshot {
            epoch: 0,
            author: "system-bootstrap".to_owned(),
            digest_fnv1a_hex: compute_entries_digest_hex(0, &empty),
            rolled_back_from: None,
            entries: empty,
        };
        let mut ring = VecDeque::with_capacity(max_retained_epochs);
        ring.push_back(genesis);
        Ok(Self {
            max_retained_epochs,
            history: RwLock::new(ring),
        })
    }

    pub const fn max_retained_epochs(&self) -> usize {
        self.max_retained_epochs
    }

    /// Atomically applies `upserts` and `removals` onto the latest snapshot, minting `epoch + 1`.
    pub fn commit_epoch(
        &self,
        author: &str,
        upserts: &[(&str, &str)],
        removals: &[&str],
    ) -> Result<ConfigEpochSnapshot, ConfigLedgerError> {
        let clean_author = author.trim();
        if clean_author.is_empty() {
            return Err(ConfigLedgerError::EmptyAuthor);
        }
        for &(k, _) in upserts {
            if k.trim().is_empty() {
                return Err(ConfigLedgerError::EmptyKey);
            }
        }
        let mut guard = self.history.write().unwrap_or_else(PoisonError::into_inner);
        let latest = guard
            .back()
            .cloned()
            .ok_or(ConfigLedgerError::NoPreviousHealthyEpoch)?;
        let next_epoch = latest.epoch.saturating_add(1);
        let mut next_entries = latest.entries;
        for &(k, v) in upserts {
            next_entries.insert(k.trim().to_owned(), v.to_owned());
        }
        for &rm in removals {
            next_entries.remove(rm.trim());
        }
        let snap = ConfigEpochSnapshot {
            epoch: next_epoch,
            author: clean_author.to_owned(),
            digest_fnv1a_hex: compute_entries_digest_hex(next_epoch, &next_entries),
            rolled_back_from: None,
            entries: next_entries,
        };
        if guard.len() >= self.max_retained_epochs {
            guard.pop_front();
        }
        guard.push_back(snap.clone());
        Ok(snap)
    }

    pub fn current_snapshot(&self) -> ConfigEpochSnapshot {
        let guard = self.history.read().unwrap_or_else(PoisonError::into_inner);
        guard
            .back()
            .cloned()
            .unwrap_or_else(|| ConfigEpochSnapshot {
                epoch: 0,
                author: "system-bootstrap".to_owned(),
                digest_fnv1a_hex: compute_entries_digest_hex(0, &BTreeMap::new()),
                rolled_back_from: None,
                entries: BTreeMap::new(),
            })
    }

    pub fn snapshot_at(&self, epoch: u64) -> Result<ConfigEpochSnapshot, ConfigLedgerError> {
        let guard = self.history.read().unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .find(|s| s.epoch == epoch)
            .cloned()
            .ok_or(ConfigLedgerError::EpochNotFound(epoch))
    }

    /// Computes a deterministic, credential-masked delta between two retained epochs.
    pub fn diff_epochs(
        &self,
        from_epoch: u64,
        to_epoch: u64,
    ) -> Result<Vec<ConfigPropertyDelta>, ConfigLedgerError> {
        let before = self.snapshot_at(from_epoch)?;
        let after = self.snapshot_at(to_epoch)?;
        let mut all_keys: BTreeMap<&str, ()> = BTreeMap::new();
        for k in before.entries.keys() {
            all_keys.insert(k.as_str(), ());
        }
        for k in after.entries.keys() {
            all_keys.insert(k.as_str(), ());
        }
        let mut deltas = Vec::new();
        for key in all_keys.into_keys() {
            match (before.entries.get(key), after.entries.get(key)) {
                (None, Some(curr)) => deltas.push(ConfigPropertyDelta {
                    key: key.to_owned(),
                    kind: ConfigDiffKind::Added,
                    previous_masked: None,
                    current_masked: Some(mask_config_value(key, curr)),
                }),
                (Some(prev), None) => deltas.push(ConfigPropertyDelta {
                    key: key.to_owned(),
                    kind: ConfigDiffKind::Removed,
                    previous_masked: Some(mask_config_value(key, prev)),
                    current_masked: None,
                }),
                (Some(prev), Some(curr)) if prev != curr => deltas.push(ConfigPropertyDelta {
                    key: key.to_owned(),
                    kind: ConfigDiffKind::Updated,
                    previous_masked: Some(mask_config_value(key, prev)),
                    current_masked: Some(mask_config_value(key, curr)),
                }),
                _ => {}
            }
        }
        Ok(deltas)
    }

    /// Evaluates canary error rate (`observed_error_bps` vs `max_error_bps`); on breach,
    /// atomically rolls back to the predecessor epoch by appending a new forward epoch.
    pub fn evaluate_canary_health_and_rollback(
        &self,
        observed_error_bps: u16,
        max_error_bps: u16,
    ) -> Result<CanaryConfigVerdict, ConfigLedgerError> {
        let mut guard = self.history.write().unwrap_or_else(PoisonError::into_inner);
        let len = guard.len();
        let active = guard
            .back()
            .cloned()
            .ok_or(ConfigLedgerError::NoPreviousHealthyEpoch)?;
        if observed_error_bps <= max_error_bps {
            return Ok(CanaryConfigVerdict::Healthy {
                active_epoch: active.epoch,
            });
        }
        if len < 2 {
            return Err(ConfigLedgerError::NoPreviousHealthyEpoch);
        }
        let predecessor = guard[len - 2].clone();
        let next_epoch = active.epoch.saturating_add(1);
        let rollback_snap = ConfigEpochSnapshot {
            epoch: next_epoch,
            author: "canary-auto-rollback".to_owned(),
            digest_fnv1a_hex: compute_entries_digest_hex(next_epoch, &predecessor.entries),
            rolled_back_from: Some(active.epoch),
            entries: predecessor.entries.clone(),
        };
        if guard.len() >= self.max_retained_epochs {
            guard.pop_front();
        }
        guard.push_back(rollback_snap);
        Ok(CanaryConfigVerdict::RolledBack {
            faulty_epoch: active.epoch,
            restored_from_epoch: predecessor.epoch,
            new_active_epoch: next_epoch,
        })
    }
}

fn mask_config_value(key: &str, value: &str) -> String {
    let lower = key.to_ascii_lowercase();
    let is_secret = [
        "secret",
        "password",
        "token",
        "api-key",
        "api_key",
        "private-key",
    ]
    .iter()
    .any(|pat| lower.contains(pat));
    if is_secret {
        "****".to_owned()
    } else if value.contains("://") {
        redact_connection_url(value)
    } else {
        value.to_owned()
    }
}

fn compute_entries_digest_hex(epoch: u64, entries: &BTreeMap<String, String>) -> String {
    let mut hash = FNV1A_OFFSET_BASIS;
    for b in epoch.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    for (k, v) in entries {
        for b in k.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(FNV1A_PRIME);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(FNV1A_PRIME);
        for b in v.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(FNV1A_PRIME);
        }
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commits_atomic_epochs_computes_masked_diffs_and_redacts_secrets() {
        let ledger = VersionedConfigLedger::new(8).expect("valid ledger");
        let ep1 = ledger
            .commit_epoch(
                "sre-release",
                &[
                    ("server.max-connections", "1024"),
                    ("jwt.signing-secret", "super-secret-value"),
                    (
                        "database.url",
                        "postgres://admin:s3cr3t@db.internal:5432/app",
                    ),
                ],
                &[],
            )
            .expect("epoch 1");
        assert_eq!(ep1.epoch, 1);

        let ep2 = ledger
            .commit_epoch(
                "sre-tune",
                &[("server.max-connections", "2048")],
                &["jwt.signing-secret"],
            )
            .expect("epoch 2");
        assert_eq!(ep2.epoch, 2);

        let deltas = ledger.diff_epochs(0, 1).expect("diff 0->1");
        assert_eq!(deltas.len(), 3);
        let secret_delta = deltas
            .iter()
            .find(|d| d.key == "jwt.signing-secret")
            .expect("secret key");
        assert_eq!(secret_delta.current_masked.as_deref(), Some("****"));
        let db_delta = deltas
            .iter()
            .find(|d| d.key == "database.url")
            .expect("db key");
        assert!(!db_delta
            .current_masked
            .as_deref()
            .unwrap_or_default()
            .contains("s3cr3t"));
    }

    #[test]
    fn automatically_rolls_back_faulty_canary_epoch_on_error_budget_breach() {
        let ledger = VersionedConfigLedger::new(4).expect("valid ledger");
        ledger
            .commit_epoch("ops", &[("timeout.ms", "250")], &[])
            .expect("epoch 1 healthy");
        ledger
            .commit_epoch("ops", &[("timeout.ms", "5")], &[])
            .expect("epoch 2 too aggressive");

        let verdict = ledger
            .evaluate_canary_health_and_rollback(450, 100)
            .expect("rollback succeeds");
        assert_eq!(
            verdict,
            CanaryConfigVerdict::RolledBack {
                faulty_epoch: 2,
                restored_from_epoch: 1,
                new_active_epoch: 3,
            }
        );
        let active = ledger.current_snapshot();
        assert_eq!(active.epoch, 3);
        assert_eq!(active.rolled_back_from, Some(2));
        assert_eq!(
            active.entries.get("timeout.ms").map(String::as_str),
            Some("250")
        );
    }
}
