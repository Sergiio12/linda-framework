//! Hierarchical Token Bucket (`HTB`) Guaranteed-CIR & Borrowable-EIR Traffic Shaper
//! (`linda_core::htb_shaper`).
//!
//! Enforces multi-tier bandwidth/token shaping across shared egress or API pools:
//! each traffic class (`realtime`, `interactive`, `bulk`) receives a guaranteed
//! Committed Information Rate (`cir_tokens_per_sec`) plus a maximum ceiling
//! (`ceil_tokens_per_sec`) allowing idle parent root tokens to be borrowed safely.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::architecture::DomainError;

/// Configuration for a child traffic class inside a [`HierarchicalTokenBucket`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtbClassSpec {
    pub class_name: String,
    pub cir_tokens_per_sec: u64,
    pub ceil_tokens_per_sec: u64,
    pub burst_tokens: u64,
}

/// Outcome of attempting to admit `tokens` in a [`HierarchicalTokenBucket`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtbAdmissionVerdict {
    /// Admitted strictly within the class's own guaranteed CIR bucket.
    AdmittedGuaranteed { remaining_class_tokens: u64 },
    /// Admitted by borrowing excess capacity from the parent root ceiling bucket.
    AdmittedBorrowed { remaining_root_tokens: u64 },
    /// Throttled because either the class `ceil` or root ceiling is exhausted.
    Throttled { retry_after_ms: u64 },
}

/// Clean Architecture port for hierarchical CIR/EIR bandwidth shaping.
pub trait HierarchicalShaperPort: Send + Sync {
    fn register_class(&self, spec: HtbClassSpec) -> Result<(), DomainError>;
    fn try_consume(
        &self,
        class_name: &str,
        tokens: u64,
        now_ms: u64,
    ) -> Result<HtbAdmissionVerdict, DomainError>;
}

struct HtbClassBucket {
    spec: HtbClassSpec,
    cir_max_milli: u128,
    ceil_max_milli: u128,
    cir_tokens_milli: u128,
    ceil_tokens_milli: u128,
    last_refill_ms: Option<u64>,
}

struct HtbState {
    root_max_milli: u128,
    root_tokens_milli: u128,
    last_root_refill_ms: Option<u64>,
    classes: BTreeMap<String, HtbClassBucket>,
}

/// Thread-safe Hierarchical Token Bucket (`HTB`) shaper with CIR guarantee & EIR borrowing.
pub struct HierarchicalTokenBucket {
    root_ceil_tokens_per_sec: u64,
    state: Mutex<HtbState>,
}

impl HierarchicalTokenBucket {
    pub fn new(root_ceil_tokens_per_sec: u64, root_burst_tokens: u64) -> Result<Self, DomainError> {
        if root_ceil_tokens_per_sec == 0 || root_burst_tokens == 0 {
            return Err(DomainError::validation(
                "htb.invalid_root",
                "HTB root_ceil_tokens_per_sec and root_burst_tokens must be greater than zero",
            ));
        }
        let root_max_milli = u128::from(root_burst_tokens).saturating_mul(1_000);
        Ok(Self {
            root_ceil_tokens_per_sec,
            state: Mutex::new(HtbState {
                root_max_milli,
                root_tokens_milli: root_max_milli,
                last_root_refill_ms: None,
                classes: BTreeMap::new(),
            }),
        })
    }

    #[must_use]
    pub const fn root_ceil_tokens_per_sec(&self) -> u64 {
        self.root_ceil_tokens_per_sec
    }
}

impl HierarchicalShaperPort for HierarchicalTokenBucket {
    fn register_class(&self, spec: HtbClassSpec) -> Result<(), DomainError> {
        if spec.class_name.trim().is_empty() {
            return Err(DomainError::validation(
                "htb.empty_class",
                "HTB class_name must not be empty",
            ));
        }
        if spec.cir_tokens_per_sec == 0 || spec.burst_tokens == 0 {
            return Err(DomainError::validation(
                "htb.invalid_cir",
                "HTB cir_tokens_per_sec and burst_tokens must be greater than zero",
            ));
        }
        if spec.ceil_tokens_per_sec < spec.cir_tokens_per_sec {
            return Err(DomainError::validation(
                "htb.ceil_below_cir",
                "HTB ceil_tokens_per_sec must be greater than or equal to cir_tokens_per_sec",
            ));
        }
        if spec.ceil_tokens_per_sec > self.root_ceil_tokens_per_sec {
            return Err(DomainError::validation(
                "htb.ceil_exceeds_root",
                "HTB class ceil_tokens_per_sec must not exceed parent root_ceil_tokens_per_sec",
            ));
        }

        let cir_max_milli = u128::from(spec.burst_tokens).saturating_mul(1_000);
        let ceil_max_milli = (cir_max_milli * u128::from(spec.ceil_tokens_per_sec))
            / u128::from(spec.cir_tokens_per_sec);

        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.classes.insert(
            spec.class_name.clone(),
            HtbClassBucket {
                spec,
                cir_max_milli,
                ceil_max_milli,
                cir_tokens_milli: cir_max_milli,
                ceil_tokens_milli: ceil_max_milli,
                last_refill_ms: None,
            },
        );
        Ok(())
    }

    fn try_consume(
        &self,
        class_name: &str,
        tokens: u64,
        now_ms: u64,
    ) -> Result<HtbAdmissionVerdict, DomainError> {
        if tokens == 0 {
            return Err(DomainError::validation(
                "htb.zero_tokens",
                "requested token count must be greater than zero",
            ));
        }
        let needed_milli = u128::from(tokens).saturating_mul(1_000);
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if !guard.classes.contains_key(class_name) {
            return Err(DomainError::not_found("htb.class", class_name));
        }

        // Refill parent root bucket monotonically.
        if let Some(prev_ms) = guard.last_root_refill_ms {
            let elapsed = u128::from(now_ms.saturating_sub(prev_ms));
            let added = elapsed.saturating_mul(u128::from(self.root_ceil_tokens_per_sec));
            guard.root_tokens_milli =
                (guard.root_tokens_milli.saturating_add(added)).min(guard.root_max_milli);
        }
        guard.last_root_refill_ms =
            Some(guard.last_root_refill_ms.map_or(now_ms, |p| p.max(now_ms)));

        let root_avail = guard.root_tokens_milli;
        let root_rate = u128::from(self.root_ceil_tokens_per_sec);

        let Some(bucket) = guard.classes.get_mut(class_name) else {
            return Err(DomainError::not_found("htb.class", class_name));
        };
        if let Some(prev_ms) = bucket.last_refill_ms {
            let elapsed = u128::from(now_ms.saturating_sub(prev_ms));
            let cir_added = elapsed.saturating_mul(u128::from(bucket.spec.cir_tokens_per_sec));
            let ceil_added = elapsed.saturating_mul(u128::from(bucket.spec.ceil_tokens_per_sec));
            bucket.cir_tokens_milli =
                (bucket.cir_tokens_milli.saturating_add(cir_added)).min(bucket.cir_max_milli);
            bucket.ceil_tokens_milli =
                (bucket.ceil_tokens_milli.saturating_add(ceil_added)).min(bucket.ceil_max_milli);
        }
        bucket.last_refill_ms = Some(bucket.last_refill_ms.map_or(now_ms, |p| p.max(now_ms)));

        if bucket.ceil_tokens_milli < needed_milli || root_avail < needed_milli {
            let ceil_deficit = needed_milli.saturating_sub(bucket.ceil_tokens_milli);
            let root_deficit = needed_milli.saturating_sub(root_avail);
            let wait_ceil = ceil_deficit.div_ceil(u128::from(bucket.spec.ceil_tokens_per_sec));
            let wait_root = root_deficit.div_ceil(root_rate);
            let retry_after_ms = u64::try_from(wait_ceil.max(wait_root).max(1)).unwrap_or(u64::MAX);
            return Ok(HtbAdmissionVerdict::Throttled { retry_after_ms });
        }

        if bucket.cir_tokens_milli >= needed_milli {
            bucket.cir_tokens_milli -= needed_milli;
            bucket.ceil_tokens_milli -= needed_milli;
            let rem_class = u64::try_from(bucket.cir_tokens_milli / 1_000).unwrap_or(u64::MAX);
            guard.root_tokens_milli -= needed_milli;
            Ok(HtbAdmissionVerdict::AdmittedGuaranteed {
                remaining_class_tokens: rem_class,
            })
        } else {
            bucket.cir_tokens_milli = 0;
            bucket.ceil_tokens_milli -= needed_milli;
            guard.root_tokens_milli -= needed_milli;
            let rem_root = u64::try_from(guard.root_tokens_milli / 1_000).unwrap_or(u64::MAX);
            Ok(HtbAdmissionVerdict::AdmittedBorrowed {
                remaining_root_tokens: rem_root,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarantees_cir_tokens_borrows_idle_parent_capacity_and_caps_at_class_ceil() {
        let htb = HierarchicalTokenBucket::new(10_000, 1_000).expect("valid htb");
        htb.register_class(HtbClassSpec {
            class_name: "interactive".to_owned(),
            cir_tokens_per_sec: 2_000,
            ceil_tokens_per_sec: 6_000,
            burst_tokens: 200,
        })
        .unwrap();

        // First 200 tokens come from guaranteed CIR burst.
        let v1 = htb.try_consume("interactive", 200, 1_000).unwrap();
        assert!(matches!(v1, HtbAdmissionVerdict::AdmittedGuaranteed { .. }));

        // Next 300 tokens borrow from idle parent up to ceil burst (600 max window).
        let v2 = htb.try_consume("interactive", 300, 1_000).unwrap();
        assert!(matches!(v2, HtbAdmissionVerdict::AdmittedBorrowed { .. }));

        // Exceeding class ceil throttles even if root still has tokens!
        let v3 = htb.try_consume("interactive", 500, 1_000).unwrap();
        assert!(matches!(v3, HtbAdmissionVerdict::Throttled { .. }));
    }

    #[test]
    fn refills_tokens_over_elapsed_milliseconds_and_rejects_ceil_below_cir() {
        let htb = HierarchicalTokenBucket::new(5_000, 500).unwrap();
        assert!(htb
            .register_class(HtbClassSpec {
                class_name: "bad".to_owned(),
                cir_tokens_per_sec: 3_000,
                ceil_tokens_per_sec: 1_000,
                burst_tokens: 100,
            })
            .is_err());

        htb.register_class(HtbClassSpec {
            class_name: "realtime".to_owned(),
            cir_tokens_per_sec: 1_000,
            ceil_tokens_per_sec: 2_000,
            burst_tokens: 100,
        })
        .unwrap();
        let _ = htb.try_consume("realtime", 100, 1_000).unwrap();
        // After 100ms at 1000 tokens/sec, 100 CIR tokens replenish!
        let refilled = htb.try_consume("realtime", 100, 1_100).unwrap();
        assert!(matches!(
            refilled,
            HtbAdmissionVerdict::AdmittedGuaranteed { .. }
        ));
    }
}
