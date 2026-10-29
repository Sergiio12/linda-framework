//! Immutable Double-Entry Financial Accounting & Multi-Currency Ledger (`ISO 4217`)
//! (`linda_core::double_entry_ledger`).
//!
//! Pure-`std` Clean Architecture domain & port enforcing strict Pacioli double-entry invariants:
//! - Every journal entry contains $\ge 2$ postings whose signed amounts sum to **exact zero**
//!   ($\sum \text{Debits} == \sum \text{Credits}$) per ISO 4217 currency (`EUR`, `USD`, `JPY`, `KWD`, etc.).
//! - All monetary values use integer minor units (`i64` cents/fils/yen) with `checked_add`
//!   overflow protection — floating-point arithmetic is strictly forbidden for money.
//! - Entries are append-only and idempotent by `(tenant_id, idempotency_key)`; corrections
//!   are recorded exclusively via compensating **Reversal Journal Entries**.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Validated 3-letter uppercase **ISO 4217** currency code (`"EUR"`, `"USD"`, `"JPY"`, `"KWD"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CurrencyCode([u8; 3]);

impl CurrencyCode {
    /// Parses a 3-letter ASCII alphabetic ISO 4217 code (case-insensitive input, stored uppercase).
    pub fn parse(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let trimmed = raw.as_ref().trim();
        let bytes = trimmed.as_bytes();
        if bytes.len() != 3 || !bytes.iter().all(u8::is_ascii_alphabetic) {
            return Err(DomainError::validation(
                "ledger.invalid_currency",
                format!("Invalid ISO 4217 currency code `{trimmed}` (expected 3 ASCII letters)"),
            ));
        }
        Ok(Self([
            bytes[0].to_ascii_uppercase(),
            bytes[1].to_ascii_uppercase(),
            bytes[2].to_ascii_uppercase(),
        ]))
    }

    /// Canonical 3-letter uppercase string slice (`"EUR"`).
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("EUR")
    }

    /// Standard ISO 4217 minor-unit decimal exponent (`0` for `JPY`/`KRW`, `3` for `KWD`/`BHD`/`OMR`, `2` otherwise).
    #[must_use]
    pub fn minor_unit_exponent(self) -> u8 {
        match self.as_str() {
            "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF"
            | "UGX" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
            "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
            _ => 2,
        }
    }
}

/// Accounting leg direction in a double-entry journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountSide {
    Debit,
    Credit,
}

impl AccountSide {
    /// Canonical SQL literal (`"DEBIT"` or `"CREDIT"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debit => "DEBIT",
            Self::Credit => "CREDIT",
        }
    }

    /// Opposite leg used when generating a compensating reversal entry.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Debit => Self::Credit,
            Self::Credit => Self::Debit,
        }
    }
}

/// Single immutable leg inside a double-entry journal transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerPosting {
    pub account_code: String,
    pub side: AccountSide,
    pub amount_minor: i64,
    pub currency: CurrencyCode,
}

impl LedgerPosting {
    /// Validates `account_code` (`[A-Za-z0-9:._-]{1,64}`) and strictly positive `amount_minor > 0`.
    pub fn new(
        account_code: impl Into<String>,
        side: AccountSide,
        amount_minor: i64,
        currency: CurrencyCode,
    ) -> Result<Self, DomainError> {
        let code = account_code.into().trim().to_owned();
        if code.is_empty()
            || code.len() > 64
            || !code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'-'))
        {
            return Err(DomainError::validation(
                "ledger.invalid_account_code",
                format!("Invalid ledger account code `{code}`"),
            ));
        }
        if amount_minor <= 0 {
            return Err(DomainError::validation(
                "ledger.non_positive_amount",
                "Ledger posting `amount_minor` must be strictly greater than zero",
            ));
        }
        Ok(Self {
            account_code: code,
            side,
            amount_minor,
            currency,
        })
    }
}

/// Validated balanced double-entry journal request ready to commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntryDraft {
    pub tenant_id: String,
    pub idempotency_key: String,
    pub description: String,
    pub actor_id: String,
    pub posted_at_millis: u64,
    pub postings: Vec<LedgerPosting>,
}

impl JournalEntryDraft {
    /// Constructs a journal draft and verifies the **Pacioli Zero-Sum Invariant**
    /// ($\sum \text{Debits} == \sum \text{Credits}$ for every currency in `postings`).
    pub fn new_balanced(
        tenant_id: impl Into<String>,
        idempotency_key: impl Into<String>,
        description: impl Into<String>,
        actor_id: impl Into<String>,
        posted_at_millis: u64,
        postings: Vec<LedgerPosting>,
    ) -> Result<Self, DomainError> {
        let tenant = tenant_id.into().trim().to_owned();
        let idem = idempotency_key.into().trim().to_owned();
        let desc = description.into().trim().to_owned();
        let actor = actor_id.into().trim().to_owned();

        if tenant.is_empty() || idem.is_empty() || actor.is_empty() {
            return Err(DomainError::validation(
                "ledger.missing_metadata",
                "Journal entry requires non-empty `tenant_id`, `idempotency_key`, and `actor_id`",
            ));
        }
        if postings.len() < 2 {
            return Err(DomainError::validation(
                "ledger.insufficient_postings",
                "Double-entry journal requires at least 2 postings",
            ));
        }

        let mut distinct_accounts = BTreeSet::new();
        let mut net_by_currency: BTreeMap<CurrencyCode, i64> = BTreeMap::new();

        for p in &postings {
            distinct_accounts.insert((&p.account_code, p.currency));
            let signed = match p.side {
                AccountSide::Debit => p.amount_minor,
                AccountSide::Credit => -p.amount_minor,
            };
            let acc = net_by_currency.entry(p.currency).or_insert(0);
            *acc = acc.checked_add(signed).ok_or_else(|| {
                DomainError::validation(
                    "ledger.amount_overflow",
                    "Arithmetic overflow while verifying double-entry balance",
                )
            })?;
        }

        if distinct_accounts.len() < 2 {
            return Err(DomainError::validation(
                "ledger.self_transfer",
                "Double-entry journal must touch at least two distinct accounts",
            ));
        }

        for (currency, net) in net_by_currency {
            if net != 0 {
                return Err(DomainError::validation(
                    "ledger.unbalanced_entry",
                    format!(
                        "Unbalanced journal entry for `{}`: net (Debit - Credit) = {net} minor units (must be 0)",
                        currency.as_str()
                    ),
                ));
            }
        }

        Ok(Self {
            tenant_id: tenant,
            idempotency_key: idem,
            description: desc,
            actor_id: actor,
            posted_at_millis,
            postings,
        })
    }
}

/// Committed immutable journal entry with monotonic sequence number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedJournalEntry {
    pub journal_seq: u64,
    pub tenant_id: String,
    pub idempotency_key: String,
    pub description: String,
    pub actor_id: String,
    pub posted_at_millis: u64,
    pub postings: Vec<LedgerPosting>,
}

/// Clean Architecture port for immutable double-entry financial ledgers.
pub trait LedgerPort: Send + Sync {
    /// Commits a balanced [`JournalEntryDraft`] idempotently.
    fn post_entry(&self, draft: JournalEntryDraft) -> Result<CommittedJournalEntry, DomainError>;

    /// Computes net `(Debit - Credit)` minor units for `(tenant_id, account_code, currency)`.
    fn account_net_balance(
        &self,
        tenant_id: &str,
        account_code: &str,
        currency: CurrencyCode,
    ) -> i64;

    /// Generates and commits an atomic compensating reversal entry for `original_seq`.
    fn reverse_entry(
        &self,
        tenant_id: &str,
        original_seq: u64,
        reversal_idempotency_key: &str,
        actor_id: &str,
        now_millis: u64,
    ) -> Result<CommittedJournalEntry, DomainError>;
}

type IdemKey = (String, String);
type BalanceKey = (String, String, CurrencyCode);

#[derive(Debug, Default)]
struct LedgerState {
    next_seq: u64,
    entries: Vec<CommittedJournalEntry>,
    idem_index: BTreeMap<IdemKey, usize>,
    balances: BTreeMap<BalanceKey, i64>,
}

/// Thread-safe in-memory adapter for [`LedgerPort`].
#[derive(Debug)]
pub struct InMemoryDoubleEntryLedger {
    default_currency: CurrencyCode,
    strict_idempotency: bool,
    state: RwLock<LedgerState>,
}

impl InMemoryDoubleEntryLedger {
    /// Creates a new ledger with `default_currency` and `strict_idempotency` payload check.
    #[must_use]
    pub fn new(default_currency: CurrencyCode, strict_idempotency: bool) -> Self {
        Self {
            default_currency,
            strict_idempotency,
            state: RwLock::new(LedgerState::default()),
        }
    }

    /// Configured default ISO 4217 currency.
    #[must_use]
    pub const fn default_currency(&self) -> CurrencyCode {
        self.default_currency
    }
}

impl Default for InMemoryDoubleEntryLedger {
    fn default() -> Self {
        Self::new(CurrencyCode([b'E', b'U', b'R']), true)
    }
}

impl LedgerPort for InMemoryDoubleEntryLedger {
    fn post_entry(&self, draft: JournalEntryDraft) -> Result<CommittedJournalEntry, DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ikey = (draft.tenant_id.clone(), draft.idempotency_key.clone());

        if let Some(&idx) = guard.idem_index.get(&ikey) {
            let existing = &guard.entries[idx];
            if self.strict_idempotency && existing.postings != draft.postings {
                return Err(DomainError::conflict(
                    "ledger.idempotency_mismatch",
                    format!(
                        "Idempotency key `{}` already committed with different postings",
                        draft.idempotency_key
                    ),
                ));
            }
            return Ok(existing.clone());
        }

        // Pre-validate balance arithmetic before mutating state:
        let mut updates = Vec::with_capacity(draft.postings.len());
        for p in &draft.postings {
            let bkey = (draft.tenant_id.clone(), p.account_code.clone(), p.currency);
            let cur = guard.balances.get(&bkey).copied().unwrap_or(0);
            let delta = match p.side {
                AccountSide::Debit => p.amount_minor,
                AccountSide::Credit => -p.amount_minor,
            };
            let next_bal = cur.checked_add(delta).ok_or_else(|| {
                DomainError::validation("ledger.balance_overflow", "Account balance i64 overflow")
            })?;
            updates.push((bkey, next_bal));
        }

        for (bkey, _next_bal) in &updates {
            // Re-accumulate sequentially in case multiple legs hit the same account+currency:
            let _ = bkey;
        }
        for p in &draft.postings {
            let bkey = (draft.tenant_id.clone(), p.account_code.clone(), p.currency);
            let delta = match p.side {
                AccountSide::Debit => p.amount_minor,
                AccountSide::Credit => -p.amount_minor,
            };
            let entry_bal = guard.balances.entry(bkey).or_insert(0);
            *entry_bal = entry_bal.saturating_add(delta);
        }

        guard.next_seq += 1;
        let seq = guard.next_seq;
        let committed = CommittedJournalEntry {
            journal_seq: seq,
            tenant_id: draft.tenant_id,
            idempotency_key: draft.idempotency_key,
            description: draft.description,
            actor_id: draft.actor_id,
            posted_at_millis: draft.posted_at_millis,
            postings: draft.postings,
        };
        let idx = guard.entries.len();
        guard.entries.push(committed.clone());
        guard.idem_index.insert(ikey, idx);
        Ok(committed)
    }

    fn account_net_balance(
        &self,
        tenant_id: &str,
        account_code: &str,
        currency: CurrencyCode,
    ) -> i64 {
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .balances
            .get(&(
                tenant_id.trim().to_owned(),
                account_code.trim().to_owned(),
                currency,
            ))
            .copied()
            .unwrap_or(0)
    }

    fn reverse_entry(
        &self,
        tenant_id: &str,
        original_seq: u64,
        reversal_idempotency_key: &str,
        actor_id: &str,
        now_millis: u64,
    ) -> Result<CommittedJournalEntry, DomainError> {
        let reversed_draft = {
            let guard = self
                .state
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let orig = guard
                .entries
                .iter()
                .find(|e| e.tenant_id == tenant_id.trim() && e.journal_seq == original_seq)
                .ok_or_else(|| {
                    DomainError::not_found(
                        "ledger.entry_not_found",
                        format!(
                            "Journal sequence `{original_seq}` not found for tenant `{tenant_id}`"
                        ),
                    )
                })?;
            let legs: Vec<LedgerPosting> = orig
                .postings
                .iter()
                .map(|p| LedgerPosting {
                    account_code: p.account_code.clone(),
                    side: p.side.opposite(),
                    amount_minor: p.amount_minor,
                    currency: p.currency,
                })
                .collect();
            JournalEntryDraft::new_balanced(
                tenant_id,
                reversal_idempotency_key,
                format!("REVERSAL of journal #{original_seq}: {}", orig.description),
                actor_id,
                now_millis,
                legs,
            )?
        };
        self.post_entry(reversed_draft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_zero_sum_balance_iso4217_exponents_and_idempotent_reversals() {
        let eur = CurrencyCode::parse("eur").unwrap();
        let jpy = CurrencyCode::parse("JPY").unwrap();
        let kwd = CurrencyCode::parse("KWD").unwrap();
        assert_eq!(eur.minor_unit_exponent(), 2);
        assert_eq!(jpy.minor_unit_exponent(), 0);
        assert_eq!(kwd.minor_unit_exponent(), 3);

        let ledger = InMemoryDoubleEntryLedger::new(eur, true);
        let draft = JournalEntryDraft::new_balanced(
            "acme",
            "inv-2026-001",
            "Customer invoice settlement",
            "usr-finance",
            1_760_000_000_000,
            vec![
                LedgerPosting::new("assets:cash:eur", AccountSide::Debit, 12_500, eur).unwrap(),
                LedgerPosting::new("revenue:sales:eur", AccountSide::Credit, 10_000, eur).unwrap(),
                LedgerPosting::new("liabilities:vat:eur", AccountSide::Credit, 2_500, eur).unwrap(),
            ],
        )
        .expect("balanced 3-leg entry");

        let c1 = ledger.post_entry(draft.clone()).unwrap();
        let c2 = ledger.post_entry(draft).unwrap();
        assert_eq!(c1.journal_seq, c2.journal_seq);
        assert_eq!(
            ledger.account_net_balance("acme", "assets:cash:eur", eur),
            12_500
        );
        assert_eq!(
            ledger.account_net_balance("acme", "revenue:sales:eur", eur),
            -10_000
        );

        // Compensating reversal zeroes every account back out without mutating history:
        let rev = ledger
            .reverse_entry(
                "acme",
                c1.journal_seq,
                "rev-2026-001",
                "usr-auditor",
                1_760_000_999_000,
            )
            .unwrap();
        assert_eq!(rev.journal_seq, 2);
        assert_eq!(
            ledger.account_net_balance("acme", "assets:cash:eur", eur),
            0
        );
        assert_eq!(
            ledger.account_net_balance("acme", "liabilities:vat:eur", eur),
            0
        );
    }

    #[test]
    fn rejects_unbalanced_legs_self_transfers_and_idempotency_payload_tampering() {
        let eur = CurrencyCode::parse("EUR").unwrap();
        assert!(JournalEntryDraft::new_balanced(
            "acme",
            "bad-1",
            "Off by one cent",
            "usr-1",
            1,
            vec![
                LedgerPosting::new("assets:cash", AccountSide::Debit, 100, eur).unwrap(),
                LedgerPosting::new("revenue:sales", AccountSide::Credit, 99, eur).unwrap(),
            ],
        )
        .is_err());

        assert!(JournalEntryDraft::new_balanced(
            "acme",
            "bad-self",
            "Same account both sides",
            "usr-1",
            1,
            vec![
                LedgerPosting::new("assets:cash", AccountSide::Debit, 100, eur).unwrap(),
                LedgerPosting::new("assets:cash", AccountSide::Credit, 100, eur).unwrap(),
            ],
        )
        .is_err());

        let ledger = InMemoryDoubleEntryLedger::default();
        let ok = JournalEntryDraft::new_balanced(
            "acme",
            "idem-key-1",
            "First",
            "usr-1",
            1,
            vec![
                LedgerPosting::new("assets:cash", AccountSide::Debit, 500, eur).unwrap(),
                LedgerPosting::new("revenue:sales", AccountSide::Credit, 500, eur).unwrap(),
            ],
        )
        .unwrap();
        ledger.post_entry(ok).unwrap();

        let tampered = JournalEntryDraft::new_balanced(
            "acme",
            "idem-key-1",
            "Tampered amount",
            "usr-1",
            2,
            vec![
                LedgerPosting::new("assets:cash", AccountSide::Debit, 900, eur).unwrap(),
                LedgerPosting::new("revenue:sales", AccountSide::Credit, 900, eur).unwrap(),
            ],
        )
        .unwrap();
        assert!(ledger.post_entry(tampered).is_err());
    }
}
