//! Zero-reflection Enterprise Integration Patterns (`EipContentRouter` &
//! `BoundedCorrelationAggregator`) surpassing Java `Spring Integration` with
//! bounded memory correlation groups, deterministic sequence resequencing,
//! content-based routing, and mandatory dead-letter channel guarantees.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

/// Maximum permitted correlation groups tracked simultaneously in memory.
pub const MAX_EIP_INFLIGHT_GROUPS: usize = 1_048_576;
/// Maximum permitted fragments per correlation group.
pub const MAX_EIP_GROUP_FRAGMENTS: u32 = 10_000;

/// Immutable Enterprise Integration Pattern (Hohpe & Woolf) message envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationEnvelope {
    pub message_id: String,
    pub correlation_id: String,
    pub sequence_number: u32,
    pub sequence_size: u32,
    pub timestamp_ms: u64,
    pub headers: BTreeMap<String, String>,
    pub payload: Vec<u8>,
}

impl IntegrationEnvelope {
    /// Constructs a standalone single-part message envelope (`1 of 1`).
    pub fn single(
        message_id: impl Into<String>,
        correlation_id: impl Into<String>,
        timestamp_ms: u64,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            message_id: message_id.into(),
            correlation_id: correlation_id.into(),
            sequence_number: 1,
            sequence_size: 1,
            timestamp_ms,
            headers: BTreeMap::new(),
            payload,
        }
    }

    /// Attaches a routing header in builder style.
    pub fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(key.into(), value.into());
        self
    }
}

/// Errors emitted by EIP routing and correlation aggregation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EipRouterError {
    InvalidCapacity(&'static str),
    EmptyChannelName,
    InvalidSequenceBounds {
        sequence_number: u32,
        sequence_size: u32,
    },
    DuplicateSequenceSlot {
        correlation_id: String,
        sequence_number: u32,
    },
    SequenceSizeMismatch {
        correlation_id: String,
        expected: u32,
        actual: u32,
    },
}

impl fmt::Display for EipRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCapacity(msg) => write!(f, "invalid EIP aggregator capacity: {msg}"),
            Self::EmptyChannelName => write!(f, "EIP channel name cannot be empty"),
            Self::InvalidSequenceBounds {
                sequence_number,
                sequence_size,
            } => write!(
                f,
                "invalid EIP sequence bounds: {sequence_number} of {sequence_size}"
            ),
            Self::DuplicateSequenceSlot {
                correlation_id,
                sequence_number,
            } => write!(
                f,
                "duplicate EIP sequence slot {sequence_number} for correlation `{correlation_id}`"
            ),
            Self::SequenceSizeMismatch {
                correlation_id,
                expected,
                actual,
            } => write!(
                f,
                "EIP sequence_size mismatch for `{correlation_id}`: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for EipRouterError {}

/// Pure header criterion used by `ContentBasedRouteRule`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderMatchCriterion {
    /// Header must exist and equal the exact expected value.
    Equals { key: String, expected: String },
    /// Header must exist and start with `prefix`.
    StartsWith { key: String, prefix: String },
    /// Header key must exist with any non-empty value.
    Present { key: String },
}

impl HeaderMatchCriterion {
    fn matches(&self, headers: &BTreeMap<String, String>) -> bool {
        match self {
            Self::Equals { key, expected } => headers.get(key).is_some_and(|v| v == expected),
            Self::StartsWith { key, prefix } => {
                headers.get(key).is_some_and(|v| v.starts_with(prefix))
            }
            Self::Present { key } => headers.get(key).is_some_and(|v| !v.is_empty()),
        }
    }
}

/// Deterministic Content-Based Router rule mapping matching envelopes to a target channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentBasedRouteRule {
    pub rule_name: String,
    pub criteria: Vec<HeaderMatchCriterion>,
    pub target_channel: String,
}

impl ContentBasedRouteRule {
    /// Constructs a validated content-based route rule.
    pub fn new(
        rule_name: impl Into<String>,
        criteria: Vec<HeaderMatchCriterion>,
        target_channel: impl Into<String>,
    ) -> Result<Self, EipRouterError> {
        let target = target_channel.into();
        if target.trim().is_empty() {
            return Err(EipRouterError::EmptyChannelName);
        }
        Ok(Self {
            rule_name: rule_name.into(),
            criteria,
            target_channel: target,
        })
    }
}

/// Outcome of routing an `IntegrationEnvelope` through `EipContentRouter`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedChannelDecision {
    pub destination_channel: String,
    pub matched_rule: Option<String>,
    pub used_dead_letter: bool,
}

/// Deterministic Content-Based Router with mandatory Dead-Letter Channel fallback.
#[derive(Debug, Clone)]
pub struct EipContentRouter {
    rules: Vec<ContentBasedRouteRule>,
    dead_letter_channel: String,
    dispatched_per_channel: BTreeMap<String, u64>,
}

impl EipContentRouter {
    /// Creates a content-based router with a mandatory non-empty `dead_letter_channel`.
    pub fn new(
        rules: Vec<ContentBasedRouteRule>,
        dead_letter_channel: impl Into<String>,
    ) -> Result<Self, EipRouterError> {
        let dlq = dead_letter_channel.into();
        if dlq.trim().is_empty() {
            return Err(EipRouterError::EmptyChannelName);
        }
        Ok(Self {
            rules,
            dead_letter_channel: dlq,
            dispatched_per_channel: BTreeMap::new(),
        })
    }

    /// Evaluates rules in priority order, routing unmatched envelopes to `dead_letter_channel`.
    pub fn route(&mut self, envelope: &IntegrationEnvelope) -> RoutedChannelDecision {
        for rule in &self.rules {
            if rule.criteria.iter().all(|c| c.matches(&envelope.headers)) {
                *self
                    .dispatched_per_channel
                    .entry(rule.target_channel.clone())
                    .or_insert(0) += 1;
                return RoutedChannelDecision {
                    destination_channel: rule.target_channel.clone(),
                    matched_rule: Some(rule.rule_name.clone()),
                    used_dead_letter: false,
                };
            }
        }

        *self
            .dispatched_per_channel
            .entry(self.dead_letter_channel.clone())
            .or_insert(0) += 1;
        RoutedChannelDecision {
            destination_channel: self.dead_letter_channel.clone(),
            matched_rule: None,
            used_dead_letter: true,
        }
    }

    /// Per-channel message dispatch telemetry counters.
    pub fn dispatched_counts(&self) -> &BTreeMap<String, u64> {
        &self.dispatched_per_channel
    }
}

/// Completed, strictly ordered (`1..=sequence_size`) correlation batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedCorrelationBatch {
    pub correlation_id: String,
    pub ordered_envelopes: Vec<IntegrationEnvelope>,
}

/// Reason an incomplete correlation group was evicted to the Dead-Letter Channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationEvictionReason {
    CapacityOverflowOldestEvicted,
    DeadlineExpired,
}

/// Incomplete correlation group evicted to Dead-Letter storage to preserve bounded RAM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvictedCorrelationGroup {
    pub correlation_id: String,
    pub reason: CorrelationEvictionReason,
    pub partial_envelopes: Vec<IntegrationEnvelope>,
}

/// Result of submitting one fragment to `BoundedCorrelationAggregator`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregationStepOutcome {
    pub completed_batch: Option<CompletedCorrelationBatch>,
    pub evicted_to_dlq: Option<EvictedCorrelationGroup>,
}

#[derive(Debug)]
struct InflightGroupState {
    expected_size: u32,
    created_at_ms: u64,
    slots: BTreeMap<u32, IntegrationEnvelope>,
}

/// Bounded correlation aggregator and resequencer (Hohpe & Woolf EIP) preventing OOMs.
#[derive(Debug)]
pub struct BoundedCorrelationAggregator {
    max_inflight_groups: usize,
    max_group_size: u32,
    arrival_order: VecDeque<String>,
    groups: BTreeMap<String, InflightGroupState>,
}

impl BoundedCorrelationAggregator {
    /// Creates a bounded correlation aggregator and resequencer.
    pub fn new(max_inflight_groups: usize, max_group_size: u32) -> Result<Self, EipRouterError> {
        if !(1..=MAX_EIP_INFLIGHT_GROUPS).contains(&max_inflight_groups) {
            return Err(EipRouterError::InvalidCapacity(
                "max_inflight_groups must be within 1..=1_048_576",
            ));
        }
        if !(1..=MAX_EIP_GROUP_FRAGMENTS).contains(&max_group_size) {
            return Err(EipRouterError::InvalidCapacity(
                "max_group_size must be within 1..=10_000",
            ));
        }
        Ok(Self {
            max_inflight_groups,
            max_group_size,
            arrival_order: VecDeque::new(),
            groups: BTreeMap::new(),
        })
    }

    /// Maximum concurrent incomplete correlation groups held in memory.
    pub fn max_inflight_groups(&self) -> usize {
        self.max_inflight_groups
    }

    /// Maximum sequence size permitted per correlation group.
    pub fn max_group_size(&self) -> u32 {
        self.max_group_size
    }

    /// Number of currently active incomplete correlation groups.
    pub fn inflight_group_count(&self) -> usize {
        self.groups.len()
    }

    /// Ingests an envelope fragment, resequencing `1..=sequence_size` when complete and
    /// shedding the oldest incomplete group to DLQ if `max_inflight_groups` would be exceeded.
    pub fn ingest(
        &mut self,
        envelope: IntegrationEnvelope,
    ) -> Result<AggregationStepOutcome, EipRouterError> {
        if envelope.sequence_size == 0
            || envelope.sequence_size > self.max_group_size
            || envelope.sequence_number == 0
            || envelope.sequence_number > envelope.sequence_size
        {
            return Err(EipRouterError::InvalidSequenceBounds {
                sequence_number: envelope.sequence_number,
                sequence_size: envelope.sequence_size,
            });
        }

        if envelope.sequence_size == 1 {
            return Ok(AggregationStepOutcome {
                completed_batch: Some(CompletedCorrelationBatch {
                    correlation_id: envelope.correlation_id.clone(),
                    ordered_envelopes: vec![envelope],
                }),
                evicted_to_dlq: None,
            });
        }

        let mut evicted_to_dlq = None;
        if !self.groups.contains_key(&envelope.correlation_id)
            && self.groups.len() >= self.max_inflight_groups
        {
            evicted_to_dlq =
                self.pop_oldest_group(CorrelationEvictionReason::CapacityOverflowOldestEvicted);
        }

        let corr_id = envelope.correlation_id.clone();
        let is_new_group = !self.groups.contains_key(&corr_id);
        let group = self
            .groups
            .entry(corr_id.clone())
            .or_insert_with(|| InflightGroupState {
                expected_size: envelope.sequence_size,
                created_at_ms: envelope.timestamp_ms,
                slots: BTreeMap::new(),
            });

        if is_new_group {
            self.arrival_order.push_back(corr_id.clone());
        }

        if group.expected_size != envelope.sequence_size {
            return Err(EipRouterError::SequenceSizeMismatch {
                correlation_id: corr_id,
                expected: group.expected_size,
                actual: envelope.sequence_size,
            });
        }
        if group.slots.contains_key(&envelope.sequence_number) {
            return Err(EipRouterError::DuplicateSequenceSlot {
                correlation_id: corr_id,
                sequence_number: envelope.sequence_number,
            });
        }

        group.slots.insert(envelope.sequence_number, envelope);
        if group.slots.len() as u32 == group.expected_size {
            let finished = self.groups.remove(&corr_id);
            self.arrival_order.retain(|id| id != &corr_id);
            let ordered_envelopes = finished
                .map(|g| g.slots.into_values().collect())
                .unwrap_or_default();
            return Ok(AggregationStepOutcome {
                completed_batch: Some(CompletedCorrelationBatch {
                    correlation_id: corr_id,
                    ordered_envelopes,
                }),
                evicted_to_dlq,
            });
        }

        Ok(AggregationStepOutcome {
            completed_batch: None,
            evicted_to_dlq,
        })
    }

    /// Evicts all incomplete correlation groups created at or before `cutoff_timestamp_ms`.
    pub fn evict_expired_before(
        &mut self,
        cutoff_timestamp_ms: u64,
    ) -> Vec<EvictedCorrelationGroup> {
        let expired_ids: Vec<String> = self
            .groups
            .iter()
            .filter(|(_, state)| state.created_at_ms <= cutoff_timestamp_ms)
            .map(|(id, _)| id.clone())
            .collect();

        let mut evicted = Vec::with_capacity(expired_ids.len());
        for corr_id in expired_ids {
            self.arrival_order.retain(|id| id != &corr_id);
            if let Some(group) = self.groups.remove(&corr_id) {
                evicted.push(EvictedCorrelationGroup {
                    correlation_id: corr_id,
                    reason: CorrelationEvictionReason::DeadlineExpired,
                    partial_envelopes: group.slots.into_values().collect(),
                });
            }
        }
        evicted
    }

    fn pop_oldest_group(
        &mut self,
        reason: CorrelationEvictionReason,
    ) -> Option<EvictedCorrelationGroup> {
        while let Some(oldest_id) = self.arrival_order.pop_front() {
            if let Some(group) = self.groups.remove(&oldest_id) {
                return Some(EvictedCorrelationGroup {
                    correlation_id: oldest_id,
                    reason,
                    partial_envelopes: group.slots.into_values().collect(),
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_messages_by_header_predicates_and_falls_back_to_dead_letter_channel() {
        let high_prio = ContentBasedRouteRule::new(
            "eu-priority-payments",
            vec![
                HeaderMatchCriterion::Equals {
                    key: "region".into(),
                    expected: "eu-west".into(),
                },
                HeaderMatchCriterion::StartsWith {
                    key: "event_type".into(),
                    prefix: "payment.".into(),
                },
            ],
            "ch.payments.eu",
        )
        .expect("valid route rule");

        let mut router =
            EipContentRouter::new(vec![high_prio], "ch.dead_letter").expect("valid router");

        let matched = IntegrationEnvelope::single("m-1", "c-1", 1_000, b"{}".to_vec())
            .with_header("region", "eu-west")
            .with_header("event_type", "payment.captured");
        let decision_ok = router.route(&matched);
        assert_eq!(decision_ok.destination_channel, "ch.payments.eu");
        assert!(!decision_ok.used_dead_letter);

        let unmatched = IntegrationEnvelope::single("m-2", "c-2", 1_001, b"{}".to_vec())
            .with_header("region", "ap-south");
        let decision_dlq = router.route(&unmatched);
        assert_eq!(decision_dlq.destination_channel, "ch.dead_letter");
        assert!(decision_dlq.used_dead_letter);
        assert_eq!(router.dispatched_counts().get("ch.payments.eu"), Some(&1));
        assert_eq!(router.dispatched_counts().get("ch.dead_letter"), Some(&1));
    }

    #[test]
    fn resequences_out_of_order_fragments_and_evicts_expired_or_overflow_groups_to_dlq() {
        let mut agg = BoundedCorrelationAggregator::new(2, 4).expect("valid bounded aggregator");

        // Group A arrives out of order: fragment 3 then fragment 1 (still missing fragment 2)
        let a3 = IntegrationEnvelope {
            message_id: "a-3".into(),
            correlation_id: "corr-A".into(),
            sequence_number: 3,
            sequence_size: 3,
            timestamp_ms: 100,
            headers: BTreeMap::new(),
            payload: b"part-3".to_vec(),
        };
        let a1 = IntegrationEnvelope {
            message_id: "a-1".into(),
            correlation_id: "corr-A".into(),
            sequence_number: 1,
            sequence_size: 3,
            timestamp_ms: 105,
            headers: BTreeMap::new(),
            payload: b"part-1".to_vec(),
        };
        assert!(agg.ingest(a3).expect("a3").completed_batch.is_none());
        assert!(agg
            .ingest(a1.clone())
            .expect("a1")
            .completed_batch
            .is_none());
        // Duplicate slot must be rejected cleanly
        assert!(matches!(
            agg.ingest(a1),
            Err(EipRouterError::DuplicateSequenceSlot { .. })
        ));

        // Group B arrives out of order (2 of 2, then 1 of 2) -> completes in ascending sequence order!
        let b2 = IntegrationEnvelope {
            message_id: "b-2".into(),
            correlation_id: "corr-B".into(),
            sequence_number: 2,
            sequence_size: 2,
            timestamp_ms: 200,
            headers: BTreeMap::new(),
            payload: b"B2".to_vec(),
        };
        let b1 = IntegrationEnvelope {
            message_id: "b-1".into(),
            correlation_id: "corr-B".into(),
            sequence_number: 1,
            sequence_size: 2,
            timestamp_ms: 201,
            headers: BTreeMap::new(),
            payload: b"B1".to_vec(),
        };
        assert!(agg.ingest(b2).expect("b2").completed_batch.is_none());
        let done_b = agg
            .ingest(b1)
            .expect("b1")
            .completed_batch
            .expect("corr-B completed");
        assert_eq!(done_b.ordered_envelopes[0].payload, b"B1");
        assert_eq!(done_b.ordered_envelopes[1].payload, b"B2");

        // Fill capacity (corr-A is 1st; add corr-C as 2nd; adding corr-D evicts corr-A to DLQ!)
        let c1 = IntegrationEnvelope {
            message_id: "c-1".into(),
            correlation_id: "corr-C".into(),
            sequence_number: 1,
            sequence_size: 2,
            timestamp_ms: 300,
            headers: BTreeMap::new(),
            payload: b"C1".to_vec(),
        };
        let d1 = IntegrationEnvelope {
            message_id: "d-1".into(),
            correlation_id: "corr-D".into(),
            sequence_number: 1,
            sequence_size: 2,
            timestamp_ms: 400,
            headers: BTreeMap::new(),
            payload: b"D1".to_vec(),
        };
        assert!(agg.ingest(c1).expect("c1").evicted_to_dlq.is_none());
        let step_d = agg.ingest(d1).expect("d1");
        let evicted = step_d.evicted_to_dlq.expect("oldest group corr-A evicted");
        assert_eq!(evicted.correlation_id, "corr-A");
        assert_eq!(
            evicted.reason,
            CorrelationEvictionReason::CapacityOverflowOldestEvicted
        );
        assert_eq!(evicted.partial_envelopes.len(), 2);

        // Deadline sweep evicts corr-C (created at 300 <= 350) while keeping corr-D (400)
        let expired = agg.evict_expired_before(350);
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].correlation_id, "corr-C");
        assert_eq!(agg.inflight_group_count(), 1);
    }
}
