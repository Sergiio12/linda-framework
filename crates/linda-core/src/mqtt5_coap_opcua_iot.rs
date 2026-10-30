//! Industrial IoT & Edge Telemetry Engine: `MQTT v5.0` Shared Subscriptions, Topic Aliases &
//! `QoS 2` Exactly-Once State Machine + `RFC 7252 / RFC 7959 CoAP` `CON/NON` Block-Wise
//! Deduplicator + `IEC 62541 OPC UA` `MonitoredItem` Deadband & Sequence Guard,
//! surpassing `Spring Integration MQTT (Eclipse Paho)`, `Eclipse Californium`, and `Eclipse Milo`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Maximum legal `MQTT v5.0` Topic Alias value (`u16::MAX`).
pub const MAX_MQTT5_TOPIC_ALIAS: u16 = u16::MAX;
/// Maximum RFC 7252 CoAP Token length in bytes (`0..=8`).
pub const MAX_COAP_TOKEN_BYTES: usize = 8;
/// Basis-point scale (`10_000 = 100.00%`) used for OPC UA Percent Deadband filtering.
pub const OPCUA_DEADBAND_BPS_SCALE: i64 = 10_000;

/// Typed errors emitted by the Industrial IoT (`MQTT 5.0` / `CoAP` / `OPC UA`) engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndustrialIotError {
    /// Invalid broker, CoAP, or OPC UA policy parameter.
    InvalidPolicy(&'static str),
    /// MQTT 5.0 Topic Alias `0` or exceeding `topic_alias_maximum` (`0x94 Topic Alias invalid`).
    InvalidTopicAlias { alias: u16, maximum: u16 },
    /// Client sent an unmapped MQTT 5.0 Topic Alias with an empty topic string (`0x82 Protocol Error`).
    UnmappedTopicAlias(u16),
    /// Malformed MQTT topic or `$share/<ShareName>/<Filter>` subscription syntax.
    InvalidMqttTopic(&'static str),
    /// MQTT QoS 2 (`PUBREC`/`PUBREL`/`PUBCOMP`) packet-identifier state violation or capacity overflow.
    Qos2ProtocolViolation(&'static str),
    /// CoAP Token exceeds RFC 7252 8-byte ceiling or Block `SZX` exceeds `6` (`1024` bytes).
    MalformedCoapFrame(&'static str),
    /// CoAP RFC 7959 Block-Wise reassembly payload exceeds configured memory cap (`4.13 Request Entity Too Large`).
    CoapBlockPayloadTooLarge {
        assembled_bytes: usize,
        limit_bytes: usize,
    },
    /// OPC UA `SecurityPolicy` sequence replay or out-of-window packet rejected (`BadSequenceNumberInvalid`).
    OpcUaSequenceReplay { last_seq: u32, offered_seq: u32 },
}

impl fmt::Display for IndustrialIotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPolicy(msg) => write!(f, "invalid Industrial IoT policy: {msg}"),
            Self::InvalidTopicAlias { alias, maximum } => {
                write!(f, "MQTT 5.0 topic alias {alias} outside 1..={maximum}")
            }
            Self::UnmappedTopicAlias(alias) => {
                write!(f, "MQTT 5.0 topic alias {alias} has no prior mapping")
            }
            Self::InvalidMqttTopic(msg) => write!(f, "invalid MQTT 5.0 topic/filter: {msg}"),
            Self::Qos2ProtocolViolation(msg) => write!(f, "MQTT 5.0 QoS 2 violation: {msg}"),
            Self::MalformedCoapFrame(msg) => write!(f, "malformed RFC 7252/7959 CoAP frame: {msg}"),
            Self::CoapBlockPayloadTooLarge {
                assembled_bytes,
                limit_bytes,
            } => write!(
                f,
                "CoAP Block1 reassembly {assembled_bytes} B exceeds cap {limit_bytes} B"
            ),
            Self::OpcUaSequenceReplay {
                last_seq,
                offered_seq,
            } => write!(
                f,
                "OPC UA sequence replay/regression: offered {offered_seq} <= last {last_seq}"
            ),
        }
    }
}

impl std::error::Error for IndustrialIotError {}

/// MQTT v5.0 Quality-of-Service delivery guarantee level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MqttQos {
    AtMostOnce,
    AtLeastOnce,
    ExactlyOnce,
}

/// MQTT v5.0 `QoS 2` 4-step handshake state (`PUBLISH -> PUBREC -> PUBREL -> PUBCOMP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Qos2ExchangeState {
    AwaitingPubRel,
    ReleasedCompSent,
}

/// Dispatched MQTT v5.0 message routed to a concrete subscriber or `$share` group member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mqtt5RoutedDelivery {
    pub subscriber_id: String,
    pub share_group: Option<String>,
    pub resolved_topic: String,
    pub payload_utf8: String,
    pub remaining_expiry_secs: Option<u32>,
}

/// Deterministic `MQTT v5.0` broker supporting Topic Aliases, `$share/<group>/<filter>`
/// round-robin shared subscriptions, `MessageExpiryInterval` pruning, and `QoS 2` deduplication.
#[derive(Debug, Clone)]
pub struct Mqtt5SharedSubscriptionBroker {
    topic_alias_maximum: u16,
    max_inflight_qos2: usize,
    /// `(client_id, alias) -> resolved_topic`
    aliases: BTreeMap<(String, u16), String>,
    /// Direct non-shared subscriptions: `(filter, subscriber_id)`
    direct_subs: BTreeSet<(String, String)>,
    /// Shared subscriptions: `(share_group, filter) -> Vec<subscriber_id>`
    shared_groups: BTreeMap<(String, String), Vec<String>>,
    /// Round-robin cursor per `(share_group, filter)`
    shared_cursors: BTreeMap<(String, String), usize>,
    /// Active QoS 2 inbound packet IDs `(client_id, packet_id) -> Qos2ExchangeState`
    qos2_inflight: BTreeMap<(String, u16), Qos2ExchangeState>,
}

impl Mqtt5SharedSubscriptionBroker {
    /// Creates a validated [`Mqtt5SharedSubscriptionBroker`].
    pub fn new(
        topic_alias_maximum: u16,
        max_inflight_qos2: usize,
    ) -> Result<Self, IndustrialIotError> {
        if topic_alias_maximum == 0 {
            return Err(IndustrialIotError::InvalidPolicy(
                "topic_alias_maximum must be >= 1",
            ));
        }
        if !(1..=65_535).contains(&max_inflight_qos2) {
            return Err(IndustrialIotError::InvalidPolicy(
                "max_inflight_qos2 must be in 1..=65535",
            ));
        }
        Ok(Self {
            topic_alias_maximum,
            max_inflight_qos2,
            aliases: BTreeMap::new(),
            direct_subs: BTreeSet::new(),
            shared_groups: BTreeMap::new(),
            shared_cursors: BTreeMap::new(),
            qos2_inflight: BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn topic_alias_maximum(&self) -> u16 {
        self.topic_alias_maximum
    }

    /// Subscribes `subscriber_id` to either a standard MQTT filter (`plant/+/temp`) or an
    /// OASIS MQTT v5.0 Shared Subscription (`$share/<GroupName>/<Filter>`).
    pub fn subscribe(
        &mut self,
        subscriber_id: &str,
        raw_filter: &str,
    ) -> Result<(), IndustrialIotError> {
        let sub = subscriber_id.trim();
        let filt = raw_filter.trim();
        if sub.is_empty() || filt.is_empty() {
            return Err(IndustrialIotError::InvalidMqttTopic(
                "subscriber_id and topic filter must be non-empty",
            ));
        }
        if let Some(rest) = filt.strip_prefix("$share/") {
            let Some((group, inner_filter)) = rest.split_once('/') else {
                return Err(IndustrialIotError::InvalidMqttTopic(
                    "$share subscription must match $share/<GroupName>/<TopicFilter>",
                ));
            };
            if group.is_empty()
                || group.contains('+')
                || group.contains('#')
                || inner_filter.is_empty()
            {
                return Err(IndustrialIotError::InvalidMqttTopic(
                    "$share GroupName must be non-empty and free of +/# wildcards",
                ));
            }
            validate_mqtt_filter(inner_filter)?;
            let members = self
                .shared_groups
                .entry((group.to_owned(), inner_filter.to_owned()))
                .or_default();
            if !members.iter().any(|m| m == sub) {
                members.push(sub.to_owned());
            }
        } else {
            validate_mqtt_filter(filt)?;
            self.direct_subs.insert((filt.to_owned(), sub.to_owned()));
        }
        Ok(())
    }

    /// Resolves or registers an `MQTT v5.0` Topic Alias for `publisher_id`.
    pub fn resolve_publish_topic(
        &mut self,
        publisher_id: &str,
        topic: &str,
        topic_alias: Option<u16>,
    ) -> Result<String, IndustrialIotError> {
        let pub_id = publisher_id.trim();
        if pub_id.is_empty() {
            return Err(IndustrialIotError::InvalidMqttTopic(
                "publisher_id must be non-empty",
            ));
        }
        let clean_topic = topic.trim();
        if clean_topic.contains('+') || clean_topic.contains('#') {
            return Err(IndustrialIotError::InvalidMqttTopic(
                "PUBLISH topic name must not contain + or # wildcards",
            ));
        }
        match topic_alias {
            None => {
                if clean_topic.is_empty() {
                    return Err(IndustrialIotError::InvalidMqttTopic(
                        "empty PUBLISH topic without Topic Alias",
                    ));
                }
                Ok(clean_topic.to_owned())
            }
            Some(alias) => {
                if alias == 0 || alias > self.topic_alias_maximum {
                    return Err(IndustrialIotError::InvalidTopicAlias {
                        alias,
                        maximum: self.topic_alias_maximum,
                    });
                }
                if !clean_topic.is_empty() {
                    self.aliases
                        .insert((pub_id.to_owned(), alias), clean_topic.to_owned());
                    Ok(clean_topic.to_owned())
                } else {
                    self.aliases
                        .get(&(pub_id.to_owned(), alias))
                        .cloned()
                        .ok_or(IndustrialIotError::UnmappedTopicAlias(alias))
                }
            }
        }
    }

    /// Publishes an `MQTT v5.0` packet, enforcing `QoS 2` `PacketIdentifier` uniqueness and
    /// `MessageExpiryInterval` TTL pruning before routing across direct and `$share` subscribers.
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &mut self,
        publisher_id: &str,
        topic: &str,
        topic_alias: Option<u16>,
        qos: MqttQos,
        packet_id: Option<u16>,
        payload_utf8: &str,
        published_at_secs: u64,
        message_expiry_secs: Option<u32>,
        now_secs: u64,
    ) -> Result<Vec<Mqtt5RoutedDelivery>, IndustrialIotError> {
        let resolved_topic = self.resolve_publish_topic(publisher_id, topic, topic_alias)?;

        if qos == MqttQos::ExactlyOnce {
            let Some(pid) = packet_id else {
                return Err(IndustrialIotError::Qos2ProtocolViolation(
                    "QoS 2 PUBLISH requires non-zero packet_id",
                ));
            };
            if pid == 0 {
                return Err(IndustrialIotError::Qos2ProtocolViolation(
                    "packet_id 0 is forbidden in MQTT QoS 2",
                ));
            }
            let key = (publisher_id.trim().to_owned(), pid);
            if self.qos2_inflight.contains_key(&key) {
                // Duplicate QoS 2 PUBLISH while awaiting PUBREL: suppress re-delivery!
                return Ok(Vec::new());
            }
            if self.qos2_inflight.len() >= self.max_inflight_qos2 {
                return Err(IndustrialIotError::Qos2ProtocolViolation(
                    "QoS 2 Receive Maximum inflight window exhausted",
                ));
            }
            self.qos2_inflight
                .insert(key, Qos2ExchangeState::AwaitingPubRel);
        }

        let remaining_expiry_secs = match message_expiry_secs {
            None => None,
            Some(ttl) => {
                let elapsed = now_secs.saturating_sub(published_at_secs);
                if elapsed >= u64::from(ttl) {
                    // Expired in transit/queue — silently drop per MQTT v5.0 §3.3.2.3.3.
                    return Ok(Vec::new());
                }
                let rem = u64::from(ttl).saturating_sub(elapsed);
                Some(u32::try_from(rem).unwrap_or(u32::MAX))
            }
        };

        let mut deliveries = Vec::new();
        for (filter, sub_id) in &self.direct_subs {
            if mqtt_topic_matches(filter, &resolved_topic) {
                deliveries.push(Mqtt5RoutedDelivery {
                    subscriber_id: sub_id.clone(),
                    share_group: None,
                    resolved_topic: resolved_topic.clone(),
                    payload_utf8: payload_utf8.to_owned(),
                    remaining_expiry_secs,
                });
            }
        }

        for ((group, filter), members) in &self.shared_groups {
            if !members.is_empty() && mqtt_topic_matches(filter, &resolved_topic) {
                let cursor_entry = self
                    .shared_cursors
                    .entry((group.clone(), filter.clone()))
                    .or_insert(0);
                let idx = *cursor_entry % members.len();
                *cursor_entry = cursor_entry.wrapping_add(1);
                deliveries.push(Mqtt5RoutedDelivery {
                    subscriber_id: members[idx].clone(),
                    share_group: Some(group.clone()),
                    resolved_topic: resolved_topic.clone(),
                    payload_utf8: payload_utf8.to_owned(),
                    remaining_expiry_secs,
                });
            }
        }

        Ok(deliveries)
    }

    /// Completes the `PUBREL -> PUBCOMP` second phase of an `MQTT v5.0` `QoS 2` exchange,
    /// freeing the `PacketIdentifier` slot for reuse.
    pub fn complete_qos2_pubrel(
        &mut self,
        publisher_id: &str,
        packet_id: u16,
    ) -> Result<(), IndustrialIotError> {
        let key = (publisher_id.trim().to_owned(), packet_id);
        match self.qos2_inflight.remove(&key) {
            Some(Qos2ExchangeState::AwaitingPubRel | Qos2ExchangeState::ReleasedCompSent) => Ok(()),
            None => Err(IndustrialIotError::Qos2ProtocolViolation(
                "PUBREL received for unknown PacketIdentifier",
            )),
        }
    }
}

fn validate_mqtt_filter(filter: &str) -> Result<(), IndustrialIotError> {
    for (idx, level) in filter.split('/').enumerate() {
        if level.contains('#') && (level != "#" || idx + 1 != filter.split('/').count()) {
            return Err(IndustrialIotError::InvalidMqttTopic(
                "multi-level '#' wildcard must occupy the final topic level alone",
            ));
        }
        if level.contains('+') && level != "+" {
            return Err(IndustrialIotError::InvalidMqttTopic(
                "single-level '+' wildcard must occupy an entire topic level",
            ));
        }
    }
    Ok(())
}

#[must_use]
pub fn mqtt_topic_matches(filter: &str, topic: &str) -> bool {
    let mut f_iter = filter.split('/');
    let mut t_iter = topic.split('/');
    loop {
        match (f_iter.next(), t_iter.next()) {
            (Some("#"), _) => return true,
            (Some("+"), Some(_)) => continue,
            (Some(fl), Some(tl)) if fl == tl => continue,
            (None, None) => return true,
            _ => return false,
        }
    }
}

/// Outcome of processing a `CoAP RFC 7252 / RFC 7959` `CON` or `Block1` datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoapExchangeOutcome {
    /// Fresh single-packet or final reassembled `Block1` payload ready for application dispatch.
    AssembledPayload {
        payload: Vec<u8>,
        total_blocks: usize,
    },
    /// Intermediate `Block1 (more=true)` fragment buffered (`2.31 Continue`).
    ContinueBlock1 { next_expected_num: u32 },
    /// Retransmitted `Confirmable (CON)` `Message ID` deduplicated without re-executing handler.
    DuplicateMidIgnored { message_id: u16 },
}

/// Bounded `RFC 7252 CoAP` `Message ID` deduplicator + `RFC 7959 Block1` reassembler.
#[derive(Debug, Clone)]
pub struct CoapExchangeDeduplicator {
    max_dedup_entries: usize,
    max_reassembly_bytes: usize,
    seen_order: VecDeque<(String, u16)>,
    seen_set: BTreeSet<(String, u16)>,
    /// `(peer_endpoint, token_hex) -> (next_block_num, accumulated_bytes)`
    block1_buffers: BTreeMap<(String, String), (u32, Vec<u8>)>,
}

impl CoapExchangeDeduplicator {
    /// Creates a validated [`CoapExchangeDeduplicator`].
    pub fn new(
        max_dedup_entries: usize,
        max_reassembly_bytes: usize,
    ) -> Result<Self, IndustrialIotError> {
        if max_dedup_entries == 0 || max_reassembly_bytes < 16 {
            return Err(IndustrialIotError::InvalidPolicy(
                "max_dedup_entries >= 1 and max_reassembly_bytes >= 16 required",
            ));
        }
        Ok(Self {
            max_dedup_entries,
            max_reassembly_bytes,
            seen_order: VecDeque::new(),
            seen_set: BTreeSet::new(),
            block1_buffers: BTreeMap::new(),
        })
    }

    /// Processes an inbound CoAP `CON` / `Block1` datagram (`szx` in `0..=6` -> `2^(szx+4)` bytes).
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_datagram(
        &mut self,
        peer_endpoint: &str,
        message_id: u16,
        token_bytes: &[u8],
        block1_num_more_szx: Option<(u32, bool, u8)>,
        fragment: &[u8],
    ) -> Result<CoapExchangeOutcome, IndustrialIotError> {
        if token_bytes.len() > MAX_COAP_TOKEN_BYTES {
            return Err(IndustrialIotError::MalformedCoapFrame(
                "CoAP Token length exceeds 8 bytes",
            ));
        }
        let mid_key = (peer_endpoint.trim().to_owned(), message_id);
        if self.seen_set.contains(&mid_key) {
            return Ok(CoapExchangeOutcome::DuplicateMidIgnored { message_id });
        }
        if self.seen_order.len() >= self.max_dedup_entries {
            if let Some(evicted) = self.seen_order.pop_front() {
                self.seen_set.remove(&evicted);
            }
        }
        self.seen_order.push_back(mid_key.clone());
        self.seen_set.insert(mid_key);

        let Some((block_num, more, szx)) = block1_num_more_szx else {
            if fragment.len() > self.max_reassembly_bytes {
                return Err(IndustrialIotError::CoapBlockPayloadTooLarge {
                    assembled_bytes: fragment.len(),
                    limit_bytes: self.max_reassembly_bytes,
                });
            }
            return Ok(CoapExchangeOutcome::AssembledPayload {
                payload: fragment.to_vec(),
                total_blocks: 1,
            });
        };

        if szx > 6 {
            return Err(IndustrialIotError::MalformedCoapFrame(
                "CoAP Block1 SZX must be in 0..=6 (16..=1024 B)",
            ));
        }
        let expected_block_size = 1usize << usize::from(szx + 4);
        if more && fragment.len() != expected_block_size {
            return Err(IndustrialIotError::MalformedCoapFrame(
                "non-final CoAP Block1 fragment size does not match SZX",
            ));
        }

        let mut token_hex = String::with_capacity(token_bytes.len() * 2);
        for b in token_bytes {
            let _ = fmt::Write::write_fmt(&mut token_hex, format_args!("{b:02x}"));
        }
        let buf_key = (peer_endpoint.trim().to_owned(), token_hex);

        let entry = self
            .block1_buffers
            .entry(buf_key.clone())
            .or_insert_with(|| (0, Vec::new()));
        if block_num != entry.0 {
            return Err(IndustrialIotError::MalformedCoapFrame(
                "out-of-order CoAP Block1 block number",
            ));
        }
        let projected_len = entry.1.len().saturating_add(fragment.len());
        if projected_len > self.max_reassembly_bytes {
            self.block1_buffers.remove(&buf_key);
            return Err(IndustrialIotError::CoapBlockPayloadTooLarge {
                assembled_bytes: projected_len,
                limit_bytes: self.max_reassembly_bytes,
            });
        }
        entry.1.extend_from_slice(fragment);
        entry.0 = block_num.saturating_add(1);

        if more {
            let next_expected_num = entry.0;
            Ok(CoapExchangeOutcome::ContinueBlock1 { next_expected_num })
        } else {
            let (_, payload) = self
                .block1_buffers
                .remove(&buf_key)
                .unwrap_or((0, Vec::new()));
            Ok(CoapExchangeOutcome::AssembledPayload {
                payload,
                total_blocks: usize::try_from(block_num.saturating_add(1)).unwrap_or(1),
            })
        }
    }
}

/// `IEC 62541 OPC UA` `MonitoredItem` Percent Deadband & SecureChannel sequence filter.
///
/// Values and Engineering-Unit (`EURange`) bounds are represented in integer micro-units
/// (`1_000_000 = 1.0`) to guarantee bit-exact cross-platform SCADA determinism without `NaN`s.
#[derive(Debug, Clone)]
pub struct OpcUaMonitoredItemFilter {
    eu_low_micro: i64,
    eu_high_micro: i64,
    percent_deadband_bps: i64,
    last_sequence_number: Option<u32>,
    last_reported_micro: Option<i64>,
}

impl OpcUaMonitoredItemFilter {
    /// Creates a validated [`OpcUaMonitoredItemFilter`].
    pub fn new(
        eu_low_micro: i64,
        eu_high_micro: i64,
        percent_deadband_bps: u16,
    ) -> Result<Self, IndustrialIotError> {
        if eu_high_micro <= eu_low_micro {
            return Err(IndustrialIotError::InvalidPolicy(
                "OPC UA EURange eu_high_micro must be > eu_low_micro",
            ));
        }
        if percent_deadband_bps > 10_000 {
            return Err(IndustrialIotError::InvalidPolicy(
                "percent_deadband_bps must be in 0..=10000",
            ));
        }
        Ok(Self {
            eu_low_micro,
            eu_high_micro,
            percent_deadband_bps: i64::from(percent_deadband_bps),
            last_sequence_number: None,
            last_reported_micro: None,
        })
    }

    /// Evaluates an `OPC UA` `Publish` notification sample, rejecting sequence replays and
    /// returning `Ok(true)` only when the sample exceeds the `PercentDeadband` threshold.
    pub fn evaluate_sample(
        &mut self,
        sequence_number: u32,
        sample_micro: i64,
    ) -> Result<bool, IndustrialIotError> {
        if let Some(last_seq) = self.last_sequence_number {
            if sequence_number <= last_seq {
                return Err(IndustrialIotError::OpcUaSequenceReplay {
                    last_seq,
                    offered_seq: sequence_number,
                });
            }
        }
        self.last_sequence_number = Some(sequence_number);

        let Some(prev_val) = self.last_reported_micro else {
            self.last_reported_micro = Some(sample_micro);
            return Ok(true);
        };

        let span = i128::from(self.eu_high_micro) - i128::from(self.eu_low_micro);
        let threshold =
            (span * i128::from(self.percent_deadband_bps)) / i128::from(OPCUA_DEADBAND_BPS_SCALE);
        let delta = (i128::from(sample_micro) - i128::from(prev_val)).abs();
        if delta > threshold {
            self.last_reported_micro = Some(sample_micro);
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mqtt5_topic_alias_shared_subscriptions_and_qos2_dedup_work_end_to_end() {
        let mut broker = Mqtt5SharedSubscriptionBroker::new(16, 128).unwrap();
        broker
            .subscribe("historian-all", "factory/+/telemetry/#")
            .unwrap();
        broker
            .subscribe("worker-a", "$share/scada-pool/factory/line1/telemetry/temp")
            .unwrap();
        broker
            .subscribe("worker-b", "$share/scada-pool/factory/line1/telemetry/temp")
            .unwrap();

        // First publish registers Topic Alias 3 and delivers to historian + worker-a
        let d1 = broker
            .publish(
                "plc-01",
                "factory/line1/telemetry/temp",
                Some(3),
                MqttQos::ExactlyOnce,
                Some(101),
                "{\"celsius\":72.4}",
                1_000,
                Some(60),
                1_015,
            )
            .unwrap();
        assert_eq!(d1.len(), 2);
        assert_eq!(d1[0].remaining_expiry_secs, Some(45));
        assert_eq!(d1[1].subscriber_id, "worker-a");

        // Duplicate QoS 2 PUBLISH with same packet_id=101 before PUBREL is suppressed!
        let dup = broker
            .publish(
                "plc-01",
                "",
                Some(3),
                MqttQos::ExactlyOnce,
                Some(101),
                "{\"celsius\":72.4}",
                1_000,
                Some(60),
                1_016,
            )
            .unwrap();
        assert!(dup.is_empty());

        broker.complete_qos2_pubrel("plc-01", 101).unwrap();

        // Second publish with empty topic uses Topic Alias 3 and round-robins to worker-b!
        let d2 = broker
            .publish(
                "plc-01",
                "",
                Some(3),
                MqttQos::ExactlyOnce,
                Some(102),
                "{\"celsius\":73.1}",
                1_020,
                Some(60),
                1_025,
            )
            .unwrap();
        assert_eq!(d2.len(), 2);
        assert_eq!(d2[1].subscriber_id, "worker-b");
    }

    #[test]
    fn coap_block1_reassembles_fragments_deduplicates_con_and_enforces_cap() {
        let mut coap = CoapExchangeDeduplicator::new(64, 48).unwrap();
        let tok = [0xAA, 0xBB];

        let c1 = coap
            .ingest_datagram("10.0.0.9:5683", 5001, &tok, Some((0, true, 0)), &[b'A'; 16])
            .unwrap();
        assert_eq!(
            c1,
            CoapExchangeOutcome::ContinueBlock1 {
                next_expected_num: 1
            }
        );

        // Retransmitted CON mid=5001 is deduplicated cleanly
        let dup = coap
            .ingest_datagram("10.0.0.9:5683", 5001, &tok, Some((0, true, 0)), &[b'A'; 16])
            .unwrap();
        assert_eq!(
            dup,
            CoapExchangeOutcome::DuplicateMidIgnored { message_id: 5001 }
        );

        let c2 = coap
            .ingest_datagram("10.0.0.9:5683", 5002, &tok, Some((1, false, 0)), b"DONE")
            .unwrap();
        assert_eq!(
            c2,
            CoapExchangeOutcome::AssembledPayload {
                payload: [b"AAAAAAAAAAAAAAAA".as_slice(), b"DONE".as_slice()].concat(),
                total_blocks: 2
            }
        );

        // Oversized payload is rejected with 4.13
        assert!(matches!(
            coap.ingest_datagram("10.0.0.9:5683", 5003, &tok, None, &[0u8; 64]),
            Err(IndustrialIotError::CoapBlockPayloadTooLarge { .. })
        ));
    }

    #[test]
    fn opcua_deadband_suppresses_noise_and_blocks_sequence_replays() {
        // Range 0..=100.0 (0..=100_000_000 micro), 2.00% deadband (200 bps => threshold 2_000_000 micro)
        let mut filter = OpcUaMonitoredItemFilter::new(0, 100_000_000, 200).unwrap();
        assert!(filter.evaluate_sample(1, 50_000_000).unwrap());
        // +1.5% jitter stays inside deadband -> suppressed
        assert!(!filter.evaluate_sample(2, 51_500_000).unwrap());
        // +2.5% jump exceeds deadband -> reported
        assert!(filter.evaluate_sample(3, 52_500_000).unwrap());
        // Replayed sequence number 3 -> rejected!
        assert!(matches!(
            filter.evaluate_sample(3, 55_000_000),
            Err(IndustrialIotError::OpcUaSequenceReplay {
                last_seq: 3,
                offered_seq: 3
            })
        ));
    }
}
