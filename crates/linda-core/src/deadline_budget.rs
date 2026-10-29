//! End-to-End Distributed Deadline Budget & Cascading Timeout Propagation
//! (`linda_core::deadline_budget`).
//!
//! Prevents cascading "zombie fan-out" exhaustion across distributed call graphs:
//! every inbound request carries an absolute millisecond deadline (`x-linda-deadline-ms`),
//! verifies remaining budget before touching database/RPC pools, and shaves a deterministic
//! serialization/network reserve (`reserve_overhead_ms`) from child hops.

use crate::architecture::DomainError;

/// Canonical wire header carrying remaining millisecond budget (`u64`) across hops.
pub const DEADLINE_BUDGET_HEADER: &str = "x-linda-deadline-ms";

/// Derived budget slice handed to a downstream RPC or database query hop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildBudgetSlice {
    pub downstream_timeout_ms: u64,
    pub wire_header_value: u64,
}

/// Clean Architecture port for end-to-end deadline enforcement and downstream budget derivation.
pub trait DeadlinePropagationPort: Send + Sync {
    fn check_remaining_ms(&self, now_ms: u64) -> Result<u64, DomainError>;
    fn derive_downstream_budget(
        &self,
        now_ms: u64,
        max_child_timeout_ms: u64,
    ) -> Result<ChildBudgetSlice, DomainError>;
}

/// Immutable deadline budget anchored to `deadline_epoch_ms` with hop reserve margin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeadlineBudget {
    deadline_epoch_ms: u64,
    reserve_overhead_ms: u64,
}

impl DeadlineBudget {
    pub fn from_timeout(
        now_ms: u64,
        timeout_ms: u64,
        reserve_overhead_ms: u64,
    ) -> Result<Self, DomainError> {
        if timeout_ms == 0 || reserve_overhead_ms >= timeout_ms {
            return Err(DomainError::validation(
                "deadline.invalid_timeout",
                "timeout_ms must be > 0 and strictly greater than reserve_overhead_ms",
            ));
        }
        Ok(Self {
            deadline_epoch_ms: now_ms.saturating_add(timeout_ms),
            reserve_overhead_ms,
        })
    }

    pub fn from_wire_header(
        raw_remaining_ms: &str,
        now_ms: u64,
        max_allowed_ms: u64,
        reserve_overhead_ms: u64,
    ) -> Result<Self, DomainError> {
        let parsed = raw_remaining_ms
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|&v| v > 0)
            .ok_or_else(|| {
                DomainError::validation(
                    "deadline.malformed_header",
                    "x-linda-deadline-ms must be a positive integer millisecond budget",
                )
            })?;
        let effective = parsed.min(max_allowed_ms.max(1));
        if effective <= reserve_overhead_ms {
            return Err(DomainError::conflict(
                "deadline.insufficient_inbound_budget",
                "inbound deadline budget is smaller than hop reserve_overhead_ms",
            ));
        }
        Ok(Self {
            deadline_epoch_ms: now_ms.saturating_add(effective),
            reserve_overhead_ms,
        })
    }

    #[must_use]
    pub const fn deadline_epoch_ms(&self) -> u64 {
        self.deadline_epoch_ms
    }

    #[must_use]
    pub const fn reserve_overhead_ms(&self) -> u64 {
        self.reserve_overhead_ms
    }
}

impl DeadlinePropagationPort for DeadlineBudget {
    fn check_remaining_ms(&self, now_ms: u64) -> Result<u64, DomainError> {
        if now_ms >= self.deadline_epoch_ms {
            return Err(DomainError::conflict(
                "deadline.expired",
                "distributed request deadline budget expired",
            ));
        }
        Ok(self.deadline_epoch_ms - now_ms)
    }

    fn derive_downstream_budget(
        &self,
        now_ms: u64,
        max_child_timeout_ms: u64,
    ) -> Result<ChildBudgetSlice, DomainError> {
        if max_child_timeout_ms == 0 {
            return Err(DomainError::validation(
                "deadline.zero_child_cap",
                "max_child_timeout_ms must be greater than zero",
            ));
        }
        let remaining = self.check_remaining_ms(now_ms)?;
        if remaining <= self.reserve_overhead_ms {
            return Err(DomainError::conflict(
                "deadline.insufficient_budget",
                format!(
                    "remaining deadline ({remaining}ms) cannot cover hop reserve ({}ms)",
                    self.reserve_overhead_ms
                ),
            ));
        }
        let downstream_timeout_ms =
            (remaining - self.reserve_overhead_ms).min(max_child_timeout_ms);
        Ok(ChildBudgetSlice {
            downstream_timeout_ms,
            wire_header_value: downstream_timeout_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propagates_shrinking_deadline_across_hops_and_aborts_expired_fanout() {
        let budget = DeadlineBudget::from_timeout(10_000, 500, 25).expect("500ms budget");
        assert_eq!(budget.check_remaining_ms(10_100).unwrap(), 400);

        let child = budget.derive_downstream_budget(10_100, 300).unwrap();
        assert_eq!(child.downstream_timeout_ms, 300);

        assert!(budget.derive_downstream_budget(10_490, 300).is_err());
        assert!(budget.check_remaining_ms(10_505).is_err());
    }

    #[test]
    fn parses_and_formats_wire_deadline_headers_rejecting_malformed_budgets() {
        let parsed = DeadlineBudget::from_wire_header("1200", 5_000, 1_000, 10).unwrap();
        assert_eq!(parsed.deadline_epoch_ms(), 6_000);
        assert!(DeadlineBudget::from_wire_header("0", 5_000, 1_000, 10).is_err());
        assert!(DeadlineBudget::from_wire_header("not-a-ms", 5_000, 1_000, 10).is_err());
    }
}
