//! Typed Event Stream Binder, Cooperative-Sticky Partition Rebalancer, Poison-Pill DLQ,
//! and Field-Level Schema Evolution Compatibility Gate.
//!
//! Surpasses **Spring Cloud Stream** and **Confluent Schema Registry** with zero runtime
//! reflection, zero GC pauses, deterministic `FNV-1a` partition routing, incremental
//! **Cooperative-Sticky** consumer-group partition rebalancing (minimizing partition migrations
//! during scale-out / scale-in compared to eager stop-the-world rebalances), bounded delivery
//! attempt tracking with automatic Dead-Letter Queue (`DLQ`) routing, and `Backward` / `Forward` /
//! `Full` field-contract compatibility verification.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Default partition count for newly registered stream topics.
pub const DEFAULT_STREAM_PARTITIONS: u16 = 8;
/// Maximum allowed partitions per topic in a single in-memory broker instance.
pub const MAX_STREAM_PARTITIONS: u16 = 1_024;
/// Default maximum delivery attempts before routing a poison-pill record to the DLQ.
pub const DEFAULT_MAX_DELIVERY_ATTEMPTS: u8 = 3;
/// Maximum retained Dead-Letter Queue envelopes per topic.
pub const DEFAULT_MAX_DLQ_RETENTION: usize = 512;

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Domain error returned by [`PartitionedStreamBroker`] and [`SchemaCompatibilityGate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamBinderError {
    /// Topic, consumer group, member ID, or field identifier was empty or invalid.
    InvalidIdentifier { field: &'static str, reason: String },
    /// Partition count or retention limit violated structural bounds.
    InvalidConfiguration(String),
    /// Requested topic or consumer group does not exist.
    TopicNotFound(String),
    /// Schema evolution violated the configured compatibility mode.
    IncompatibleSchema {
        subject: String,
        mode: StreamCompatibilityMode,
        reason: String,
    },
    /// Offset or partition index was out of range.
    InvalidPartitionOrOffset { partition: u16, offset: u64 },
}

impl fmt::Display for StreamBinderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier { field, reason } => {
                write!(f, "invalid stream identifier `{field}`: {reason}")
            }
            Self::InvalidConfiguration(msg) => write!(f, "invalid stream configuration: {msg}"),
            Self::TopicNotFound(topic) => write!(f, "stream topic `{topic}` is not registered"),
            Self::IncompatibleSchema {
                subject,
                mode,
                reason,
            } => write!(
                f,
                "incompatible schema for `{subject}` under `{mode:?}` mode: {reason}"
            ),
            Self::InvalidPartitionOrOffset { partition, offset } => {
                write!(
                    f,
                    "invalid stream partition `{partition}` or offset `{offset}`"
                )
            }
        }
    }
}

impl Error for StreamBinderError {}

/// Compatibility rule enforced when evolving message schemas on a stream topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamCompatibilityMode {
    /// New readers can decode records written by the previous schema (new fields must carry defaults,
    /// existing required fields may be dropped, field types cannot change).
    Backward,
    /// Old readers can decode records written by the new schema (existing required fields cannot be
    /// removed, newly added fields are ignored by old readers, field types cannot change).
    Forward,
    /// Both [`Self::Backward`] and [`Self::Forward`] invariants must hold simultaneously:
    /// only optional/defaulted fields may be added or removed, and existing field types stay fixed.
    Full,
}

/// Scalar wire type of a schema field used by [`SchemaFieldSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaWireKind {
    StringUtf8,
    Int64,
    Float64,
    Boolean,
    Bytes,
    TimestampMillis,
}

/// Single field specification in a versioned stream message schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaFieldSpec {
    /// Canonical snake_case or camelCase field name.
    pub name: String,
    /// Wire scalar kind.
    pub wire_kind: SchemaWireKind,
    /// Whether writers must populate the field and readers require it without a fallback default.
    pub required_without_default: bool,
}

impl SchemaFieldSpec {
    /// Constructs a validated [`SchemaFieldSpec`].
    pub fn new(
        name: &str,
        wire_kind: SchemaWireKind,
        required_without_default: bool,
    ) -> Result<Self, StreamBinderError> {
        let trimmed = name.trim();
        if trimmed.is_empty()
            || !trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(StreamBinderError::InvalidIdentifier {
                field: "schema_field",
                reason: "must contain only ASCII alphanumeric, `_`, or `-` characters".to_owned(),
            });
        }
        Ok(Self {
            name: trimmed.to_owned(),
            wire_kind,
            required_without_default,
        })
    }
}

/// Registry verifying schema evolution across stream subjects without runtime reflection.
#[derive(Debug, Clone, Default)]
pub struct SchemaCompatibilityGate {
    subjects: BTreeMap<String, (StreamCompatibilityMode, u32, Vec<SchemaFieldSpec>)>,
}

impl SchemaCompatibilityGate {
    /// Creates an empty [`SchemaCompatibilityGate`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers version `1` or evolves an existing subject to `version + 1` if compatible.
    pub fn register_or_evolve(
        &mut self,
        subject: &str,
        mode: StreamCompatibilityMode,
        fields: Vec<SchemaFieldSpec>,
    ) -> Result<u32, StreamBinderError> {
        let subj = validate_token("subject", subject)?;
        if fields.is_empty() {
            return Err(StreamBinderError::InvalidConfiguration(
                "schema must declare at least one field".to_owned(),
            ));
        }
        let mut seen = BTreeSet::new();
        for f in &fields {
            if !seen.insert(f.name.clone()) {
                return Err(StreamBinderError::InvalidConfiguration(format!(
                    "duplicate schema field `{}`",
                    f.name
                )));
            }
        }

        if let Some((active_mode, current_version, prev_fields)) = self.subjects.get(&subj) {
            let effective_mode = *active_mode;
            verify_compatibility(&subj, effective_mode, prev_fields, &fields)?;
            let next_version = current_version.saturating_add(1);
            self.subjects.insert(subj, (mode, next_version, fields));
            Ok(next_version)
        } else {
            self.subjects.insert(subj, (mode, 1, fields));
            Ok(1)
        }
    }
}

fn verify_compatibility(
    subject: &str,
    mode: StreamCompatibilityMode,
    prev: &[SchemaFieldSpec],
    next: &[SchemaFieldSpec],
) -> Result<(), StreamBinderError> {
    let prev_map: BTreeMap<&str, &SchemaFieldSpec> =
        prev.iter().map(|f| (f.name.as_str(), f)).collect();
    let next_map: BTreeMap<&str, &SchemaFieldSpec> =
        next.iter().map(|f| (f.name.as_str(), f)).collect();

    // Wire type stability is mandatory in all modes.
    for (name, next_spec) in &next_map {
        if let Some(prev_spec) = prev_map.get(name) {
            if prev_spec.wire_kind != next_spec.wire_kind {
                return Err(StreamBinderError::IncompatibleSchema {
                    subject: subject.to_owned(),
                    mode,
                    reason: format!(
                        "field `{name}` changed wire type from `{:?}` to `{:?}`",
                        prev_spec.wire_kind, next_spec.wire_kind
                    ),
                });
            }
        }
    }

    // Backward check: new reader decoding old payload cannot demand a newly added field without default.
    if matches!(
        mode,
        StreamCompatibilityMode::Backward | StreamCompatibilityMode::Full
    ) {
        for (name, next_spec) in &next_map {
            if !prev_map.contains_key(name) && next_spec.required_without_default {
                return Err(StreamBinderError::IncompatibleSchema {
                    subject: subject.to_owned(),
                    mode,
                    reason: format!(
                        "added required field `{name}` without default breaks Backward compatibility"
                    ),
                });
            }
        }
    }

    // Forward check: old reader decoding new payload fails if a previously required field was dropped.
    if matches!(
        mode,
        StreamCompatibilityMode::Forward | StreamCompatibilityMode::Full
    ) {
        for (name, prev_spec) in &prev_map {
            if !next_map.contains_key(name) && prev_spec.required_without_default {
                return Err(StreamBinderError::IncompatibleSchema {
                    subject: subject.to_owned(),
                    mode,
                    reason: format!("removed required field `{name}` breaks Forward compatibility"),
                });
            }
        }
    }

    Ok(())
}

/// Immutable record appended to a topic partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRecord {
    /// Target topic name.
    pub topic: String,
    /// Assigned partition (`0..num_partitions`).
    pub partition: u16,
    /// Monotonic per-partition offset (`0, 1, 2, ...`).
    pub offset: u64,
    /// Partitioning key used for deterministic `FNV-1a` routing.
    pub partition_key: String,
    /// W3C `traceparent` header propagated across asynchronous consumers.
    pub traceparent: String,
    /// Schema version attached to payload.
    pub schema_version: u32,
    /// Serialized message payload bytes.
    pub payload: Vec<u8>,
}

/// Dead-Letter Queue envelope emitted when a poison-pill record exhausts `max_delivery_attempts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadLetterEnvelope {
    /// Original stream record.
    pub record: StreamRecord,
    /// Consumer group that quarantined the message.
    pub consumer_group: String,
    /// Total failed delivery attempts.
    pub attempts: u8,
    /// Last diagnostic failure reason.
    pub failure_reason: String,
    /// Epoch timestamp in milliseconds when quarantined.
    pub quarantined_at_ms: u64,
}

/// Result of an incremental Cooperative-Sticky consumer-group rebalance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CooperativeRebalancePlan {
    /// Consumer member ID -> sorted list of owned partition IDs.
    pub assignments: BTreeMap<String, Vec<u16>>,
    /// Number of partitions kept on their previous owner without stop-the-world revocation.
    pub retained_partitions: usize,
    /// Number of partitions migrated to a new consumer instance.
    pub migrated_partitions: usize,
}

#[derive(Debug, Clone)]
struct TopicState {
    num_partitions: u16,
    max_delivery_attempts: u8,
    max_dlq_retention: usize,
    partitions: BTreeMap<u16, Vec<StreamRecord>>,
    committed_offsets: BTreeMap<(String, u16), u64>,
    failed_attempts: BTreeMap<(String, u16, u64), u8>,
    previous_assignments: BTreeMap<String, BTreeMap<String, Vec<u16>>>,
    dlq: Vec<DeadLetterEnvelope>,
}

/// Clean Architecture port for publishing, rebalancing, and acknowledging partitioned event streams.
pub trait EventStreamBinderPort {
    /// Publishes a record to a deterministic `FNV-1a` partition derived from `partition_key`.
    fn publish(
        &mut self,
        topic: &str,
        partition_key: &str,
        traceparent: &str,
        schema_version: u32,
        payload: Vec<u8>,
    ) -> Result<(u16, u64), StreamBinderError>;

    /// Computes an incremental Cooperative-Sticky partition assignment across `active_members`.
    fn rebalance_cooperative_sticky(
        &mut self,
        topic: &str,
        consumer_group: &str,
        active_members: &[String],
    ) -> Result<CooperativeRebalancePlan, StreamBinderError>;
}

/// Pure-`std` partitioned event stream broker surpassing Spring Cloud Stream binders.
#[derive(Debug, Clone, Default)]
pub struct PartitionedStreamBroker {
    topics: BTreeMap<String, TopicState>,
}

impl PartitionedStreamBroker {
    /// Creates an empty [`PartitionedStreamBroker`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a partitioned topic with explicit DLQ retry and retention bounds.
    pub fn create_topic(
        &mut self,
        topic: &str,
        num_partitions: u16,
        max_delivery_attempts: u8,
        max_dlq_retention: usize,
    ) -> Result<(), StreamBinderError> {
        let name = validate_token("topic", topic)?;
        if num_partitions == 0 || num_partitions > MAX_STREAM_PARTITIONS {
            return Err(StreamBinderError::InvalidConfiguration(format!(
                "num_partitions must be in 1..={MAX_STREAM_PARTITIONS}, got {num_partitions}"
            )));
        }
        if max_delivery_attempts == 0 {
            return Err(StreamBinderError::InvalidConfiguration(
                "max_delivery_attempts must be >= 1".to_owned(),
            ));
        }
        if max_dlq_retention == 0 {
            return Err(StreamBinderError::InvalidConfiguration(
                "max_dlq_retention must be >= 1".to_owned(),
            ));
        }
        let mut partitions = BTreeMap::new();
        for p in 0..num_partitions {
            partitions.insert(p, Vec::new());
        }
        self.topics.insert(
            name,
            TopicState {
                num_partitions,
                max_delivery_attempts,
                max_dlq_retention,
                partitions,
                committed_offsets: BTreeMap::new(),
                failed_attempts: BTreeMap::new(),
                previous_assignments: BTreeMap::new(),
                dlq: Vec::new(),
            },
        );
        Ok(())
    }

    /// Returns the deterministic partition index (`0..num_partitions`) for `partition_key`.
    #[must_use]
    pub fn route_partition(partition_key: &str, num_partitions: u16) -> u16 {
        if num_partitions <= 1 {
            return 0;
        }
        let hash = fnv1a_64(partition_key.as_bytes());
        (hash % u64::from(num_partitions)) as u16
    }

    /// Acknowledges successful processing of `offset` on `(topic, consumer_group, partition)`,
    /// advancing the committed watermark to `offset + 1`.
    pub fn commit_offset(
        &mut self,
        topic: &str,
        consumer_group: &str,
        partition: u16,
        offset: u64,
    ) -> Result<u64, StreamBinderError> {
        let group = validate_token("consumer_group", consumer_group)?;
        let state = self
            .topics
            .get_mut(topic.trim())
            .ok_or_else(|| StreamBinderError::TopicNotFound(topic.trim().to_owned()))?;
        let Some(log) = state.partitions.get(&partition) else {
            return Err(StreamBinderError::InvalidPartitionOrOffset { partition, offset });
        };
        if offset >= log.len() as u64 {
            return Err(StreamBinderError::InvalidPartitionOrOffset { partition, offset });
        }
        let next_watermark = offset.saturating_add(1);
        let entry = state
            .committed_offsets
            .entry((group.clone(), partition))
            .or_insert(0);
        if next_watermark > *entry {
            *entry = next_watermark;
        }
        state.failed_attempts.remove(&(group, partition, offset));
        Ok(*entry)
    }

    /// Records a failed delivery attempt; once `max_delivery_attempts` is reached, moves the
    /// poison-pill record into the Dead-Letter Queue (`DLQ`) and advances the committed watermark.
    pub fn record_nack(
        &mut self,
        topic: &str,
        consumer_group: &str,
        partition: u16,
        offset: u64,
        reason: &str,
        now_ms: u64,
    ) -> Result<Option<DeadLetterEnvelope>, StreamBinderError> {
        let group = validate_token("consumer_group", consumer_group)?;
        let state = self
            .topics
            .get_mut(topic.trim())
            .ok_or_else(|| StreamBinderError::TopicNotFound(topic.trim().to_owned()))?;
        let Some(log) = state.partitions.get(&partition) else {
            return Err(StreamBinderError::InvalidPartitionOrOffset { partition, offset });
        };
        let Some(record) = log.get(offset as usize).cloned() else {
            return Err(StreamBinderError::InvalidPartitionOrOffset { partition, offset });
        };

        let attempts_ref = state
            .failed_attempts
            .entry((group.clone(), partition, offset))
            .or_insert(0);
        *attempts_ref = attempts_ref.saturating_add(1);
        let attempts = *attempts_ref;

        if attempts >= state.max_delivery_attempts {
            state
                .failed_attempts
                .remove(&(group.clone(), partition, offset));
            let watermark = state
                .committed_offsets
                .entry((group.clone(), partition))
                .or_insert(0);
            let next_wm = offset.saturating_add(1);
            if next_wm > *watermark {
                *watermark = next_wm;
            }
            let envelope = DeadLetterEnvelope {
                record,
                consumer_group: group,
                attempts,
                failure_reason: reason.trim().to_owned(),
                quarantined_at_ms: now_ms,
            };
            if state.dlq.len() >= state.max_dlq_retention {
                state.dlq.remove(0);
            }
            state.dlq.push(envelope.clone());
            Ok(Some(envelope))
        } else {
            Ok(None)
        }
    }

    /// Returns the Dead-Letter Queue envelopes currently quarantined for `topic`.
    pub fn dlq_records(&self, topic: &str) -> Result<&[DeadLetterEnvelope], StreamBinderError> {
        let state = self
            .topics
            .get(topic.trim())
            .ok_or_else(|| StreamBinderError::TopicNotFound(topic.trim().to_owned()))?;
        Ok(&state.dlq)
    }

    /// Calculates total uncommitted consumer lag across all partitions for `(topic, consumer_group)`.
    pub fn consumer_group_lag(
        &self,
        topic: &str,
        consumer_group: &str,
    ) -> Result<u64, StreamBinderError> {
        let group = validate_token("consumer_group", consumer_group)?;
        let state = self
            .topics
            .get(topic.trim())
            .ok_or_else(|| StreamBinderError::TopicNotFound(topic.trim().to_owned()))?;
        let mut total_lag = 0_u64;
        for (&part, records) in &state.partitions {
            let head = records.len() as u64;
            let committed = state
                .committed_offsets
                .get(&(group.clone(), part))
                .copied()
                .unwrap_or(0);
            total_lag = total_lag.saturating_add(head.saturating_sub(committed));
        }
        Ok(total_lag)
    }
}

impl EventStreamBinderPort for PartitionedStreamBroker {
    fn publish(
        &mut self,
        topic: &str,
        partition_key: &str,
        traceparent: &str,
        schema_version: u32,
        payload: Vec<u8>,
    ) -> Result<(u16, u64), StreamBinderError> {
        let key = validate_token("partition_key", partition_key)?;
        let state = self
            .topics
            .get_mut(topic.trim())
            .ok_or_else(|| StreamBinderError::TopicNotFound(topic.trim().to_owned()))?;
        let partition = Self::route_partition(&key, state.num_partitions);
        let Some(log) = state.partitions.get_mut(&partition) else {
            return Err(StreamBinderError::InvalidPartitionOrOffset {
                partition,
                offset: 0,
            });
        };
        let offset = log.len() as u64;
        log.push(StreamRecord {
            topic: topic.trim().to_owned(),
            partition,
            offset,
            partition_key: key,
            traceparent: traceparent.trim().to_owned(),
            schema_version,
            payload,
        });
        Ok((partition, offset))
    }

    fn rebalance_cooperative_sticky(
        &mut self,
        topic: &str,
        consumer_group: &str,
        active_members: &[String],
    ) -> Result<CooperativeRebalancePlan, StreamBinderError> {
        let group = validate_token("consumer_group", consumer_group)?;
        let state = self
            .topics
            .get_mut(topic.trim())
            .ok_or_else(|| StreamBinderError::TopicNotFound(topic.trim().to_owned()))?;
        if active_members.is_empty() {
            return Err(StreamBinderError::InvalidConfiguration(
                "active_members cannot be empty during rebalance".to_owned(),
            ));
        }

        let mut deduplicated_members = Vec::new();
        let mut seen_members = BTreeSet::new();
        for raw in active_members {
            let m = validate_token("member_id", raw)?;
            if seen_members.insert(m.clone()) {
                deduplicated_members.push(m);
            }
        }
        deduplicated_members.sort();

        let total_parts = usize::from(state.num_partitions);
        let member_count = deduplicated_members.len();
        let base_quota = total_parts / member_count;
        let remainder = total_parts % member_count;

        let prev = state
            .previous_assignments
            .get(&group)
            .cloned()
            .unwrap_or_default();
        let mut prev_owner_of: BTreeMap<u16, String> = BTreeMap::new();
        for (member, parts) in &prev {
            for &p in parts {
                prev_owner_of.insert(p, member.clone());
            }
        }

        let mut quota_of: BTreeMap<String, usize> = BTreeMap::new();
        for (idx, m) in deduplicated_members.iter().enumerate() {
            let cap = base_quota + usize::from(idx < remainder);
            quota_of.insert(m.clone(), cap);
        }

        let mut next_assignments: BTreeMap<String, Vec<u16>> = deduplicated_members
            .iter()
            .map(|m| (m.clone(), Vec::new()))
            .collect();
        let mut unassigned: Vec<u16> = Vec::new();
        let mut retained = 0_usize;

        for p in 0..state.num_partitions {
            if let Some(prev_member) = prev_owner_of.get(&p) {
                if let (Some(slot), Some(&cap)) = (
                    next_assignments.get_mut(prev_member),
                    quota_of.get(prev_member),
                ) {
                    if slot.len() < cap {
                        slot.push(p);
                        retained += 1;
                        continue;
                    }
                }
            }
            unassigned.push(p);
        }

        for p in unassigned {
            for m in &deduplicated_members {
                let cap = quota_of.get(m).copied().unwrap_or(0);
                if let Some(slot) = next_assignments.get_mut(m) {
                    if slot.len() < cap {
                        slot.push(p);
                        break;
                    }
                }
            }
        }

        for parts in next_assignments.values_mut() {
            parts.sort_unstable();
        }
        let migrated = total_parts.saturating_sub(retained);
        state
            .previous_assignments
            .insert(group, next_assignments.clone());

        Ok(CooperativeRebalancePlan {
            assignments: next_assignments,
            retained_partitions: retained,
            migrated_partitions: migrated,
        })
    }
}

fn validate_token(field: &'static str, raw: &str) -> Result<String, StreamBinderError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b':')
    {
        return Err(StreamBinderError::InvalidIdentifier {
            field,
            reason: "must be 1..=128 ASCII chars in `[A-Za-z0-9_.:-]`".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooperative_sticky_rebalance_preserves_existing_partition_affinity_on_scale_out() {
        let mut broker = PartitionedStreamBroker::new();
        broker
            .create_topic("orders.events.v1", 6, 3, 64)
            .expect("topic created");

        let plan_2 = broker
            .rebalance_cooperative_sticky(
                "orders.events.v1",
                "billing-cg",
                &["worker-a".to_owned(), "worker-b".to_owned()],
            )
            .expect("initial rebalance");
        assert_eq!(plan_2.assignments["worker-a"].len(), 3);
        assert_eq!(plan_2.assignments["worker-b"].len(), 3);

        // Scale out from 2 -> 3 consumers: each consumer keeps 2 of its 3 partitions (4 retained, only 2 migrated!).
        let plan_3 = broker
            .rebalance_cooperative_sticky(
                "orders.events.v1",
                "billing-cg",
                &[
                    "worker-a".to_owned(),
                    "worker-b".to_owned(),
                    "worker-c".to_owned(),
                ],
            )
            .expect("scale-out rebalance");
        assert_eq!(plan_3.retained_partitions, 4);
        assert_eq!(plan_3.migrated_partitions, 2);
        assert_eq!(plan_3.assignments["worker-c"].len(), 2);
    }

    #[test]
    fn poison_pill_exhausting_retries_routes_to_dlq_and_clears_consumer_lag() {
        let mut broker = PartitionedStreamBroker::new();
        broker
            .create_topic("payments.commands", 4, 2, 16)
            .expect("topic");
        let (part, off) = broker
            .publish(
                "payments.commands",
                "acct-99",
                "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                1,
                b"{\"amount\":-50}".to_vec(),
            )
            .expect("publish");
        assert_eq!(
            broker
                .consumer_group_lag("payments.commands", "ledger-cg")
                .expect("lag"),
            1
        );

        let first = broker
            .record_nack(
                "payments.commands",
                "ledger-cg",
                part,
                off,
                "negative amount",
                1_700_000_001,
            )
            .expect("first nack");
        assert!(first.is_none());

        let second = broker
            .record_nack(
                "payments.commands",
                "ledger-cg",
                part,
                off,
                "negative amount",
                1_700_000_002,
            )
            .expect("second nack -> DLQ");
        assert!(second.is_some());
        assert_eq!(
            broker.dlq_records("payments.commands").expect("dlq").len(),
            1
        );
        assert_eq!(
            broker
                .consumer_group_lag("payments.commands", "ledger-cg")
                .expect("lag"),
            0
        );
    }

    #[test]
    fn schema_compatibility_gate_enforces_full_backward_and_forward_rules() {
        let mut gate = SchemaCompatibilityGate::new();
        let v1 = gate
            .register_or_evolve(
                "orders.value",
                StreamCompatibilityMode::Full,
                vec![
                    SchemaFieldSpec::new("order_id", SchemaWireKind::StringUtf8, true).expect("f1"),
                    SchemaFieldSpec::new("total_cents", SchemaWireKind::Int64, true).expect("f2"),
                ],
            )
            .expect("v1");
        assert_eq!(v1, 1);

        // Adding an optional/defaulted field passes FULL compatibility.
        let v2 = gate
            .register_or_evolve(
                "orders.value",
                StreamCompatibilityMode::Full,
                vec![
                    SchemaFieldSpec::new("order_id", SchemaWireKind::StringUtf8, true).expect("f1"),
                    SchemaFieldSpec::new("total_cents", SchemaWireKind::Int64, true).expect("f2"),
                    SchemaFieldSpec::new("currency", SchemaWireKind::StringUtf8, false)
                        .expect("f3"),
                ],
            )
            .expect("v2");
        assert_eq!(v2, 2);

        // Adding a required field WITHOUT default violates Backward/Full compatibility.
        let err = gate.register_or_evolve(
            "orders.value",
            StreamCompatibilityMode::Full,
            vec![
                SchemaFieldSpec::new("order_id", SchemaWireKind::StringUtf8, true).expect("f1"),
                SchemaFieldSpec::new("total_cents", SchemaWireKind::Int64, true).expect("f2"),
                SchemaFieldSpec::new("currency", SchemaWireKind::StringUtf8, false).expect("f3"),
                SchemaFieldSpec::new("tax_id", SchemaWireKind::StringUtf8, true).expect("f4"),
            ],
        );
        assert!(matches!(
            err,
            Err(StreamBinderError::IncompatibleSchema { .. })
        ));
    }
}
