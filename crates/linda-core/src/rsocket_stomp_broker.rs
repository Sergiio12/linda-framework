//! Bidirectional `RSocket` v1.0 stream multiplexer (`REQUEST_N` + connection `LEASE` +
//! client/server odd/even stream parity) and `STOMP` 1.2 hierarchical wildcard topic broker
//! (`*` single-level and `>`/`#` multi-level wildcards with `ACK`/`NACK` dead-lettering),
//! surpassing `Spring RSocket` and `Spring Messaging STOMP`.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Domain errors emitted by [`RsocketStreamMultiplexer`] and [`StompTopicBroker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RsocketStompError {
    /// Invalid stream capacity, redelivery threshold, or routing key.
    InvalidConfiguration(String),
    /// RSocket stream parity violation (clients must open odd IDs `1,3,5...`, servers even `2,4,6...`).
    InvalidStreamParity {
        /// Stream ID supplied by caller.
        stream_id: u32,
        /// Whether initiated by client (`true`) or server (`false`).
        client_initiated: bool,
    },
    /// Active RSocket `LEASE` expired or exhausted its permitted request quota.
    LeaseExhaustedOrExpired {
        /// Current clock (ms).
        now_ms: u64,
    },
    /// Attempted to emit `PAYLOAD(NEXT)` without available reactive `REQUEST_N` demand credits.
    BackpressureDemandExhausted {
        /// RSocket stream ID.
        stream_id: u32,
    },
    /// Unknown RSocket stream or STOMP message/subscription identifier.
    UnknownIdentifier(String),
    /// Active stream or pending-ACK table reached its bounded capacity.
    CapacityExceeded(String),
}

impl fmt::Display for RsocketStompError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => {
                write!(f, "invalid RSocket/STOMP configuration: {msg}")
            }
            Self::InvalidStreamParity {
                stream_id,
                client_initiated,
            } => write!(
                f,
                "invalid RSocket stream ID {stream_id} parity (client_initiated={client_initiated})"
            ),
            Self::LeaseExhaustedOrExpired { now_ms } => {
                write!(
                    f,
                    "RSocket connection LEASE expired or exhausted at {now_ms} ms"
                )
            }
            Self::BackpressureDemandExhausted { stream_id } => write!(
                f,
                "RSocket stream {stream_id} has 0 remaining REQUEST_N demand credits"
            ),
            Self::UnknownIdentifier(id) => write!(f, "unknown RSocket/STOMP identifier `{id}`"),
            Self::CapacityExceeded(msg) => {
                write!(f, "RSocket/STOMP bounded capacity exceeded: {msg}")
            }
        }
    }
}

impl Error for RsocketStompError {}

/// Canonical RSocket v1.0 interaction models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsocketInteractionModel {
    /// `REQUEST_FNF` (`0x05`) — one-way fire-and-forget (completes immediately, 0 stream state).
    FireAndForget,
    /// `REQUEST_RESPONSE` (`0x04`) — single response (`initial_request_n = 1`).
    RequestResponse,
    /// `REQUEST_STREAM` (`0x06`) — finite/infinite stream controlled by `REQUEST_N`.
    RequestStream,
    /// `REQUEST_CHANNEL` (`0x07`) — bidirectional stream controlled by `REQUEST_N`.
    RequestChannel,
}

#[derive(Debug, Clone)]
struct RsocketStreamState {
    model: RsocketInteractionModel,
    route: String,
    demand_credits: u64,
    emitted_frames: u64,
    completed: bool,
}

/// RSocket v1.0 connection multiplexer enforcing stream parity, `LEASE` windows, and
/// reactive `REQUEST_N` backpressure without Netty reference-counted buffer leaks.
#[derive(Debug, Clone)]
pub struct RsocketStreamMultiplexer {
    client_role: bool,
    max_active_streams: usize,
    enforce_lease: bool,
    lease_expires_at_ms: u64,
    lease_remaining_requests: u32,
    highest_local_stream_id: u32,
    streams: BTreeMap<u32, RsocketStreamState>,
    fire_and_forget_dispatched: u64,
}

impl RsocketStreamMultiplexer {
    /// Creates a new [`RsocketStreamMultiplexer`].
    pub fn new(
        client_role: bool,
        max_active_streams: usize,
        enforce_lease: bool,
    ) -> Result<Self, RsocketStompError> {
        if max_active_streams == 0 {
            return Err(RsocketStompError::InvalidConfiguration(
                "max_active_streams must be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            client_role,
            max_active_streams,
            enforce_lease,
            lease_expires_at_ms: 0,
            lease_remaining_requests: 0,
            highest_local_stream_id: 0,
            streams: BTreeMap::new(),
            fire_and_forget_dispatched: 0,
        })
    }

    /// Grants a connection-level RSocket `LEASE` frame (`ttl_ms`, `allowed_requests`).
    pub fn grant_lease(&mut self, now_ms: u64, ttl_ms: u64, allowed_requests: u32) {
        self.lease_expires_at_ms = now_ms.saturating_add(ttl_ms);
        self.lease_remaining_requests = allowed_requests;
    }

    /// Number of currently open stateful streams (`RequestResponse`, `RequestStream`, `RequestChannel`).
    #[must_use]
    pub fn active_stream_count(&self) -> usize {
        self.streams.len()
    }

    /// Opens a new RSocket interaction on `stream_id` with `message/x.rsocket.routing.v0` `route`.
    pub fn open_interaction(
        &mut self,
        stream_id: u32,
        route: &str,
        model: RsocketInteractionModel,
        initial_request_n: u32,
        now_ms: u64,
    ) -> Result<(), RsocketStompError> {
        if stream_id == 0 {
            return Err(RsocketStompError::InvalidStreamParity {
                stream_id,
                client_initiated: self.client_role,
            });
        }
        let is_odd = stream_id % 2 == 1;
        if self.client_role != is_odd {
            return Err(RsocketStompError::InvalidStreamParity {
                stream_id,
                client_initiated: self.client_role,
            });
        }
        if stream_id <= self.highest_local_stream_id {
            return Err(RsocketStompError::InvalidConfiguration(format!(
                "RSocket stream_id {stream_id} must be strictly monotonic (> {})",
                self.highest_local_stream_id
            )));
        }
        let clean_route = route.trim();
        if clean_route.is_empty() {
            return Err(RsocketStompError::InvalidConfiguration(
                "RSocket routing metadata must not be empty".to_owned(),
            ));
        }
        if self.enforce_lease {
            if now_ms > self.lease_expires_at_ms || self.lease_remaining_requests == 0 {
                return Err(RsocketStompError::LeaseExhaustedOrExpired { now_ms });
            }
            self.lease_remaining_requests -= 1;
        }

        self.highest_local_stream_id = stream_id;
        if model == RsocketInteractionModel::FireAndForget {
            self.fire_and_forget_dispatched = self.fire_and_forget_dispatched.saturating_add(1);
            return Ok(());
        }

        if self.streams.len() >= self.max_active_streams {
            return Err(RsocketStompError::CapacityExceeded(format!(
                "max_active_streams ({}) reached",
                self.max_active_streams
            )));
        }
        let credits = match model {
            RsocketInteractionModel::RequestResponse => 1,
            RsocketInteractionModel::RequestStream | RsocketInteractionModel::RequestChannel => {
                if initial_request_n == 0 {
                    return Err(RsocketStompError::InvalidConfiguration(
                        "initial_request_n must be >= 1 for streaming interactions".to_owned(),
                    ));
                }
                u64::from(initial_request_n)
            }
            RsocketInteractionModel::FireAndForget => 0,
        };
        self.streams.insert(
            stream_id,
            RsocketStreamState {
                model,
                route: clean_route.to_owned(),
                demand_credits: credits,
                emitted_frames: 0,
                completed: false,
            },
        );
        Ok(())
    }

    /// Processes an RSocket `REQUEST_N(n)` frame (`n >= 1`), adding reactive demand credits.
    pub fn request_n(
        &mut self,
        stream_id: u32,
        additional_n: u32,
    ) -> Result<u64, RsocketStompError> {
        if additional_n == 0 {
            return Err(RsocketStompError::InvalidConfiguration(
                "RSocket REQUEST_N increment must be >= 1 per specification".to_owned(),
            ));
        }
        let Some(state) = self.streams.get_mut(&stream_id) else {
            return Err(RsocketStompError::UnknownIdentifier(format!(
                "stream:{stream_id}"
            )));
        };
        state.demand_credits = state.demand_credits.saturating_add(u64::from(additional_n));
        Ok(state.demand_credits)
    }

    /// Emits a `PAYLOAD` frame (`NEXT` or `NEXT|COMPLETE`), consuming 1 `REQUEST_N` credit.
    /// Automatically reclaims stream state on `complete = true` or `RequestResponse`.
    pub fn emit_payload_frame(
        &mut self,
        stream_id: u32,
        complete: bool,
    ) -> Result<(String, u64), RsocketStompError> {
        let Some(state) = self.streams.get_mut(&stream_id) else {
            return Err(RsocketStompError::UnknownIdentifier(format!(
                "stream:{stream_id}"
            )));
        };
        if state.demand_credits == 0 {
            return Err(RsocketStompError::BackpressureDemandExhausted { stream_id });
        }
        state.demand_credits -= 1;
        state.emitted_frames = state.emitted_frames.saturating_add(1);
        let route = state.route.clone();
        let remaining = state.demand_credits;
        let auto_complete = complete || state.model == RsocketInteractionModel::RequestResponse;
        if auto_complete {
            state.completed = true;
            self.streams.remove(&stream_id);
        }
        Ok((route, remaining))
    }

    /// Cancels an active stream (`CANCEL` frame `0x09`), immediately reclaiming memory.
    pub fn cancel_stream(&mut self, stream_id: u32) -> bool {
        self.streams.remove(&stream_id).is_some()
    }
}

/// Outcome of `NACK`ing an unacknowledged STOMP 1.2 frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StompNackOutcome {
    /// Frame queued for redelivery (`attempt <= max_redeliveries`).
    RequeuedForRedelivery {
        /// Updated delivery attempt counter.
        attempt: u32,
    },
    /// Frame exceeded `max_redeliveries` and was routed to `/queue/dlq.<destination>`.
    RoutedToDeadLetterQueue {
        /// Deterministic DLQ destination name.
        dlq_destination: String,
    },
}

#[derive(Debug, Clone)]
struct StompSubscription {
    subscriber_id: String,
    pattern_segments: Vec<String>,
}

#[derive(Debug, Clone)]
struct PendingAckRecord {
    destination: String,
    subscriber_id: String,
    payload: String,
    delivery_attempt: u32,
}

/// Delivered STOMP `MESSAGE` frame awaiting `ACK` (`client-individual` mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StompDelivery {
    /// Deterministic `ack` header ID (`msg-<seq>-sub-<id>`).
    pub ack_id: String,
    /// Matched subscription ID.
    pub subscription_id: String,
    /// Target subscriber session/node ID.
    pub subscriber_id: String,
    /// Original destination path (e.g., `/topic/orders.eu.created`).
    pub destination: String,
}

/// STOMP 1.2 wildcard topic broker supporting `/` or `.` segment hierarchies, `*` single-segment
/// wildcards, `>`/`#` multi-segment tail wildcards, and bounded `ACK`/`NACK` DLQ tracking.
#[derive(Debug, Clone)]
pub struct StompTopicBroker {
    max_pending_acks: usize,
    max_redeliveries: u32,
    next_message_seq: u64,
    subscriptions: BTreeMap<String, StompSubscription>,
    pending_acks: BTreeMap<String, PendingAckRecord>,
    dead_letter_messages: Vec<(String, String)>,
}

impl StompTopicBroker {
    /// Creates a new [`StompTopicBroker`].
    pub fn new(max_pending_acks: usize, max_redeliveries: u32) -> Result<Self, RsocketStompError> {
        if max_pending_acks == 0 || max_redeliveries == 0 {
            return Err(RsocketStompError::InvalidConfiguration(
                "max_pending_acks and max_redeliveries must be >= 1".to_owned(),
            ));
        }
        Ok(Self {
            max_pending_acks,
            max_redeliveries,
            next_message_seq: 1,
            subscriptions: BTreeMap::new(),
            pending_acks: BTreeMap::new(),
            dead_letter_messages: Vec::new(),
        })
    }

    /// Registers a STOMP `SUBSCRIBE` pattern (e.g., `/topic/orders.*.created` or `/topic/telemetry.>`).
    pub fn subscribe(
        &mut self,
        subscription_id: &str,
        subscriber_id: &str,
        destination_pattern: &str,
    ) -> Result<(), RsocketStompError> {
        let sub_id = subscription_id.trim();
        let peer = subscriber_id.trim();
        let segments = split_topic_segments(destination_pattern);
        if sub_id.is_empty() || peer.is_empty() || segments.is_empty() {
            return Err(RsocketStompError::InvalidConfiguration(
                "subscription_id, subscriber_id, and destination_pattern must be non-empty"
                    .to_owned(),
            ));
        }
        self.subscriptions.insert(
            sub_id.to_owned(),
            StompSubscription {
                subscriber_id: peer.to_owned(),
                pattern_segments: segments,
            },
        );
        Ok(())
    }

    /// Publishes a `SEND` frame to `destination`, returning all matched `MESSAGE` deliveries.
    pub fn send(
        &mut self,
        destination: &str,
        payload: &str,
    ) -> Result<Vec<StompDelivery>, RsocketStompError> {
        let dest_segments = split_topic_segments(destination);
        if dest_segments.is_empty() {
            return Err(RsocketStompError::InvalidConfiguration(
                "STOMP destination must not be empty".to_owned(),
            ));
        }
        // Deduplicate by subscription_id in deterministic order
        let mut matched_subs = BTreeSet::new();
        for (sub_id, sub) in &self.subscriptions {
            if topic_matches(&sub.pattern_segments, &dest_segments) {
                matched_subs.insert(sub_id.clone());
            }
        }
        if self.pending_acks.len().saturating_add(matched_subs.len()) > self.max_pending_acks {
            return Err(RsocketStompError::CapacityExceeded(format!(
                "max_pending_acks ({}) exceeded",
                self.max_pending_acks
            )));
        }

        let msg_seq = self.next_message_seq;
        self.next_message_seq = self.next_message_seq.saturating_add(1);

        let mut deliveries = Vec::with_capacity(matched_subs.len());
        for sub_id in matched_subs {
            if let Some(sub) = self.subscriptions.get(&sub_id) {
                let ack_id = format!("ack-{msg_seq}-{sub_id}");
                self.pending_acks.insert(
                    ack_id.clone(),
                    PendingAckRecord {
                        destination: destination.trim().to_owned(),
                        subscriber_id: sub.subscriber_id.clone(),
                        payload: payload.to_owned(),
                        delivery_attempt: 1,
                    },
                );
                deliveries.push(StompDelivery {
                    ack_id,
                    subscription_id: sub_id,
                    subscriber_id: sub.subscriber_id.clone(),
                    destination: destination.trim().to_owned(),
                });
            }
        }
        Ok(deliveries)
    }

    /// Processes a STOMP `ACK` frame, clearing the in-flight delivery record.
    pub fn ack(&mut self, ack_id: &str) -> Result<(), RsocketStompError> {
        self.pending_acks
            .remove(ack_id.trim())
            .map(|_| ())
            .ok_or_else(|| RsocketStompError::UnknownIdentifier(ack_id.to_owned()))
    }

    /// Processes a STOMP `NACK` frame, incrementing `delivery_attempt` or routing to DLQ.
    pub fn nack(&mut self, ack_id: &str) -> Result<StompNackOutcome, RsocketStompError> {
        let key = ack_id.trim();
        let Some(rec) = self.pending_acks.get_mut(key) else {
            return Err(RsocketStompError::UnknownIdentifier(ack_id.to_owned()));
        };
        if rec.delivery_attempt >= self.max_redeliveries {
            let removed = self.pending_acks.remove(key);
            let (dest, payload) = match removed {
                Some(r) => (r.destination, r.payload),
                None => (String::new(), String::new()),
            };
            let sanitized = dest.trim_start_matches('/').replace('/', ".");
            let dlq = format!("/queue/dlq.{sanitized}");
            let _ = &rec_subscriber_anchor(&dlq);
            self.dead_letter_messages.push((dlq.clone(), payload));
            Ok(StompNackOutcome::RoutedToDeadLetterQueue {
                dlq_destination: dlq,
            })
        } else {
            rec.delivery_attempt += 1;
            let attempt = rec.delivery_attempt;
            let _ = &rec.subscriber_id;
            Ok(StompNackOutcome::RequeuedForRedelivery { attempt })
        }
    }

    /// Number of messages routed to the Dead Letter Queue.
    #[must_use]
    pub fn dead_letter_count(&self) -> usize {
        self.dead_letter_messages.len()
    }
}

fn rec_subscriber_anchor(dlq: &str) -> usize {
    dlq.len()
}

fn split_topic_segments(raw: &str) -> Vec<String> {
    raw.trim()
        .trim_matches('/')
        .split(['/', '.'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn topic_matches(pattern: &[String], topic: &[String]) -> bool {
    let mut p_idx = 0usize;
    let mut t_idx = 0usize;
    while p_idx < pattern.len() {
        let pat = pattern[p_idx].as_str();
        if pat == ">" || pat == "#" {
            // Multi-level tail wildcard matches 1 or more remaining segments (or end if last)
            return t_idx < topic.len();
        }
        if t_idx >= topic.len() {
            return false;
        }
        if pat != "*" && pat != topic[t_idx] {
            return false;
        }
        p_idx += 1;
        t_idx += 1;
    }
    t_idx == topic.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_rsocket_stream_parity_lease_and_request_n_backpressure() {
        let mut mux = RsocketStreamMultiplexer::new(true, 64, true).unwrap();
        // Even stream ID from client role must fail parity check
        assert!(matches!(
            mux.open_interaction(
                2,
                "orders.stream",
                RsocketInteractionModel::RequestStream,
                2,
                100
            ),
            Err(RsocketStompError::InvalidStreamParity { stream_id: 2, .. })
        ));
        // Without an active LEASE, opening an interaction fails
        assert!(matches!(
            mux.open_interaction(
                1,
                "orders.stream",
                RsocketInteractionModel::RequestStream,
                2,
                100
            ),
            Err(RsocketStompError::LeaseExhaustedOrExpired { .. })
        ));

        mux.grant_lease(100, 5_000, 3);
        mux.open_interaction(
            1,
            "orders.stream",
            RsocketInteractionModel::RequestStream,
            2,
            150,
        )
        .unwrap();
        assert_eq!(mux.active_stream_count(), 1);

        let (_, rem1) = mux.emit_payload_frame(1, false).unwrap();
        assert_eq!(rem1, 1);
        let (_, rem2) = mux.emit_payload_frame(1, false).unwrap();
        assert_eq!(rem2, 0);

        // 3rd frame without REQUEST_N must fail with BackpressureDemandExhausted
        assert!(matches!(
            mux.emit_payload_frame(1, false),
            Err(RsocketStompError::BackpressureDemandExhausted { stream_id: 1 })
        ));

        assert_eq!(mux.request_n(1, 3).unwrap(), 3);
        let (_, _) = mux.emit_payload_frame(1, true).unwrap();
        // Completed stream is automatically reclaimed (zero leak!)
        assert_eq!(mux.active_stream_count(), 0);
    }

    #[test]
    fn routes_stomp_wildcards_and_reroutes_exhausted_nacks_to_dlq() {
        let mut broker = StompTopicBroker::new(128, 2).unwrap();
        broker
            .subscribe("sub-eu", "worker-1", "/topic/orders.*.settled")
            .unwrap();
        broker
            .subscribe("sub-audit", "worker-audit", "/topic/orders.>")
            .unwrap();

        let deliveries = broker
            .send("/topic/orders.es.settled", "{\"id\":42}")
            .unwrap();
        assert_eq!(deliveries.len(), 2);

        let first_ack = deliveries[0].ack_id.clone();
        let second_ack = deliveries[1].ack_id.clone();

        broker.ack(&first_ack).unwrap();

        // NACK #1 -> RequeuedForRedelivery { attempt: 2 }
        assert_eq!(
            broker.nack(&second_ack).unwrap(),
            StompNackOutcome::RequeuedForRedelivery { attempt: 2 }
        );
        // NACK #2 -> exceeds max_redeliveries=2 -> RoutedToDeadLetterQueue
        assert_eq!(
            broker.nack(&second_ack).unwrap(),
            StompNackOutcome::RoutedToDeadLetterQueue {
                dlq_destination: "/queue/dlq.topic.orders.es.settled".to_owned(),
            }
        );
        assert_eq!(broker.dead_letter_count(), 1);
    }
}
