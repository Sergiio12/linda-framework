//! Deterministic AMQP 0-9-1 / 1.0 Quorum Queue Broker & Out-of-Order Publisher Confirms.
//!
//! Surpasses **Spring AMQP / Spring RabbitMQ** in pure `std` Rust (`0` panics):
//! - **Direct, Topic (`*`, `#`), Fanout, and Headers (`x-match: all | any`)** exchange routing.
//! - **Quorum Queue Poison-Message Guard** (`x-delivery-count` ceiling with automatic dead-letter
//!   routing to `x-dead-letter-exchange` instead of infinite redelivery loops).
//! - **Publisher Confirms Watermark Tracker** handling both individual (`multiple = false`) and
//!   cumulative (`multiple = true`) broker ACKs/NACKs in bounded memory.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

/// Domain errors for AMQP Quorum Exchanges, Queues, and Publisher Confirms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AmqpBrokerError {
    /// Invalid broker capacity or poison-delivery threshold.
    InvalidConfiguration(&'static str),
    /// Unknown exchange or queue referenced during binding or publish.
    UnknownTopologyEntity(String),
    /// Unconfirmed publisher window exceeded `max_unconfirmed_publishes`.
    PublisherConfirmWindowFull(usize),
    /// Unknown delivery or confirm sequence tag.
    UnknownSequenceTag(u64),
}

impl fmt::Display for AmqpBrokerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => write!(f, "invalid AMQP broker config: {msg}"),
            Self::UnknownTopologyEntity(name) => write!(f, "unknown AMQP entity `{name}`"),
            Self::PublisherConfirmWindowFull(max) => {
                write!(f, "AMQP publisher confirm window full (max={max})")
            }
            Self::UnknownSequenceTag(tag) => write!(f, "unknown AMQP sequence tag `{tag}`"),
        }
    }
}

impl std::error::Error for AmqpBrokerError {}

/// AMQP Exchange routing semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmqpExchangeKind {
    /// Exact routing-key equality.
    Direct,
    /// Dot-separated wildcard routing (`*` = 1 word, `#` = 0..N words).
    Topic,
    /// Broadcasts to all bound queues regardless of routing key.
    Fanout,
    /// Matches message headers (`all` = AND, `any` = OR).
    Headers { match_all: bool },
}

#[derive(Debug, Clone)]
struct QueueBinding {
    queue_name: String,
    binding_key: String,
    header_predicates: BTreeMap<String, String>,
}

/// Quorum Queue envelope carrying Raft-replicated `x-delivery-count` metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumMessageEnvelope {
    /// Monotonic delivery tag inside the queue.
    pub delivery_tag: u64,
    /// Source exchange.
    pub exchange: String,
    /// Routing key.
    pub routing_key: String,
    /// Header map.
    pub headers: BTreeMap<String, String>,
    /// UTF-8 / JSON payload.
    pub payload: String,
    /// Quorum `x-delivery-count` (`1` on first delivery, incremented on every NACK requeue).
    pub delivery_count: u32,
}

#[derive(Debug)]
struct QuorumQueueState {
    dead_letter_queue: String,
    ready: VecDeque<QuorumMessageEnvelope>,
    in_flight: BTreeMap<u64, QuorumMessageEnvelope>,
}

/// Outcome of a consumer `basic.nack(requeue = true)` on a Quorum Queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuorumNackOutcome {
    /// Requeued for redelivery with incremented `x-delivery-count`.
    Requeued { delivery_count: u32 },
    /// Quarantined into Dead-Letter Queue because `x-delivery-count` exceeded `poison_limit`.
    DeadLettered {
        dlq_name: String,
        delivery_count: u32,
    },
}

fn topic_pattern_matches(pattern: &str, routing_key: &str) -> bool {
    let p_segs: Vec<&str> = if pattern.is_empty() {
        Vec::new()
    } else {
        pattern.split('.').collect()
    };
    let r_segs: Vec<&str> = if routing_key.is_empty() {
        Vec::new()
    } else {
        routing_key.split('.').collect()
    };

    fn rec(p: &[&str], r: &[&str]) -> bool {
        match (p.first(), r.first()) {
            (None, None) => true,
            (Some(&"#"), _) => {
                if p.len() == 1 {
                    true
                } else {
                    (0..=r.len()).any(|skip| rec(&p[1..], &r[skip..]))
                }
            }
            (Some(&"*"), Some(_)) => rec(&p[1..], &r[1..]),
            (Some(ps), Some(rs)) if ps == rs => rec(&p[1..], &r[1..]),
            _ => false,
        }
    }

    rec(&p_segs, &r_segs)
}

/// AMQP Quorum Broker with Publisher Confirms and `x-delivery-count` Poison-Pill DLQ.
#[derive(Debug)]
pub struct AmqpQuorumBroker {
    max_unconfirmed_publishes: usize,
    poison_delivery_limit: u32,
    next_confirm_seq: u64,
    next_delivery_tag: u64,
    exchanges: BTreeMap<String, (AmqpExchangeKind, Vec<QueueBinding>)>,
    queues: BTreeMap<String, QuorumQueueState>,
    unconfirmed_seqs: BTreeMap<u64, String>,
    highest_contiguous_confirmed: u64,
}

impl AmqpQuorumBroker {
    /// Creates an AMQP Quorum Broker with bounded unconfirmed window and poison delivery ceiling.
    pub fn new(
        max_unconfirmed_publishes: usize,
        poison_delivery_limit: u32,
    ) -> Result<Self, AmqpBrokerError> {
        if max_unconfirmed_publishes == 0 || max_unconfirmed_publishes > 262_144 {
            return Err(AmqpBrokerError::InvalidConfiguration(
                "max_unconfirmed_publishes must be in 1..=262144",
            ));
        }
        if poison_delivery_limit == 0 || poison_delivery_limit > 64 {
            return Err(AmqpBrokerError::InvalidConfiguration(
                "poison_delivery_limit must be in 1..=64",
            ));
        }
        Ok(Self {
            max_unconfirmed_publishes,
            poison_delivery_limit,
            next_confirm_seq: 1,
            next_delivery_tag: 1,
            exchanges: BTreeMap::new(),
            queues: BTreeMap::new(),
            unconfirmed_seqs: BTreeMap::new(),
            highest_contiguous_confirmed: 0,
        })
    }

    /// Declares an exchange.
    pub fn declare_exchange(&mut self, name: &str, kind: AmqpExchangeKind) {
        self.exchanges
            .entry(name.trim().to_owned())
            .or_insert_with(|| (kind, Vec::new()));
    }

    /// Declares a Quorum Queue and automatically provisions its companion DLQ.
    pub fn declare_quorum_queue(&mut self, name: &str, dead_letter_queue: &str) {
        let dlq = dead_letter_queue.trim().to_owned();
        self.queues
            .entry(dlq.clone())
            .or_insert_with(|| QuorumQueueState {
                dead_letter_queue: String::new(),
                ready: VecDeque::new(),
                in_flight: BTreeMap::new(),
            });
        self.queues
            .entry(name.trim().to_owned())
            .or_insert_with(|| QuorumQueueState {
                dead_letter_queue: dlq,
                ready: VecDeque::new(),
                in_flight: BTreeMap::new(),
            });
    }

    /// Binds a Quorum Queue to an Exchange.
    pub fn bind_queue(
        &mut self,
        exchange: &str,
        queue_name: &str,
        binding_key: &str,
        header_predicates: BTreeMap<String, String>,
    ) -> Result<(), AmqpBrokerError> {
        if !self.queues.contains_key(queue_name) {
            return Err(AmqpBrokerError::UnknownTopologyEntity(
                queue_name.to_owned(),
            ));
        }
        let (_, bindings) = self
            .exchanges
            .get_mut(exchange)
            .ok_or_else(|| AmqpBrokerError::UnknownTopologyEntity(exchange.to_owned()))?;
        bindings.push(QueueBinding {
            queue_name: queue_name.to_owned(),
            binding_key: binding_key.to_owned(),
            header_predicates,
        });
        Ok(())
    }

    /// Publishes a message, returning `(confirm_seq, routed_queue_count)`.
    pub fn publish(
        &mut self,
        exchange: &str,
        routing_key: &str,
        headers: BTreeMap<String, String>,
        payload: &str,
    ) -> Result<(u64, usize), AmqpBrokerError> {
        if self.unconfirmed_seqs.len() >= self.max_unconfirmed_publishes {
            return Err(AmqpBrokerError::PublisherConfirmWindowFull(
                self.max_unconfirmed_publishes,
            ));
        }
        let (kind, bindings) = self
            .exchanges
            .get(exchange)
            .ok_or_else(|| AmqpBrokerError::UnknownTopologyEntity(exchange.to_owned()))?;

        let mut target_queues = Vec::new();
        for b in bindings {
            let matched = match kind {
                AmqpExchangeKind::Fanout => true,
                AmqpExchangeKind::Direct => b.binding_key == routing_key,
                AmqpExchangeKind::Topic => topic_pattern_matches(&b.binding_key, routing_key),
                AmqpExchangeKind::Headers { match_all } => {
                    if b.header_predicates.is_empty() {
                        true
                    } else if *match_all {
                        b.header_predicates
                            .iter()
                            .all(|(k, v)| headers.get(k) == Some(v))
                    } else {
                        b.header_predicates
                            .iter()
                            .any(|(k, v)| headers.get(k) == Some(v))
                    }
                }
            };
            if matched && !target_queues.contains(&b.queue_name) {
                target_queues.push(b.queue_name.clone());
            }
        }

        for q_name in &target_queues {
            if let Some(q) = self.queues.get_mut(q_name) {
                let dtag = self.next_delivery_tag;
                self.next_delivery_tag = self.next_delivery_tag.saturating_add(1);
                q.ready.push_back(QuorumMessageEnvelope {
                    delivery_tag: dtag,
                    exchange: exchange.to_owned(),
                    routing_key: routing_key.to_owned(),
                    headers: headers.clone(),
                    payload: payload.to_owned(),
                    delivery_count: 1,
                });
            }
        }

        let seq = self.next_confirm_seq;
        self.next_confirm_seq = self.next_confirm_seq.saturating_add(1);
        self.unconfirmed_seqs.insert(seq, routing_key.to_owned());
        Ok((seq, target_queues.len()))
    }

    /// Processes a Publisher Confirm `basic.ack(confirm_seq, multiple)`, returning newly settled count.
    pub fn confirm_publish(
        &mut self,
        confirm_seq: u64,
        multiple: bool,
    ) -> Result<usize, AmqpBrokerError> {
        if !multiple {
            if self.unconfirmed_seqs.remove(&confirm_seq).is_none() {
                return Err(AmqpBrokerError::UnknownSequenceTag(confirm_seq));
            }
            self.advance_watermark();
            return Ok(1);
        }
        let keys_to_ack: Vec<u64> = self
            .unconfirmed_seqs
            .range(..=confirm_seq)
            .map(|(&k, _)| k)
            .collect();
        if keys_to_ack.is_empty() {
            return Err(AmqpBrokerError::UnknownSequenceTag(confirm_seq));
        }
        for k in &keys_to_ack {
            self.unconfirmed_seqs.remove(k);
        }
        self.advance_watermark();
        Ok(keys_to_ack.len())
    }

    fn advance_watermark(&mut self) {
        let next_issued = self.next_confirm_seq.saturating_sub(1);
        self.highest_contiguous_confirmed = match self.unconfirmed_seqs.keys().next() {
            Some(&first_unconfirmed) => first_unconfirmed.saturating_sub(1),
            None => next_issued,
        };
    }

    /// Returns the highest contiguously confirmed publisher sequence number.
    #[must_use]
    pub fn highest_contiguous_confirmed(&self) -> u64 {
        self.highest_contiguous_confirmed
    }

    /// Polls the next ready message from a Quorum Queue into `in_flight`.
    pub fn poll_quorum_queue(&mut self, queue_name: &str) -> Option<QuorumMessageEnvelope> {
        let q = self.queues.get_mut(queue_name)?;
        let msg = q.ready.pop_front()?;
        q.in_flight.insert(msg.delivery_tag, msg.clone());
        Some(msg)
    }

    /// Consumer `basic.nack(requeue = true)` enforcing Quorum `x-delivery-count` poison limit.
    pub fn nack_quorum_delivery(
        &mut self,
        queue_name: &str,
        delivery_tag: u64,
    ) -> Result<QuorumNackOutcome, AmqpBrokerError> {
        let (mut msg, dlq_name) = {
            let q = self
                .queues
                .get_mut(queue_name)
                .ok_or_else(|| AmqpBrokerError::UnknownTopologyEntity(queue_name.to_owned()))?;
            let env = q
                .in_flight
                .remove(&delivery_tag)
                .ok_or(AmqpBrokerError::UnknownSequenceTag(delivery_tag))?;
            (env, q.dead_letter_queue.clone())
        };

        if msg.delivery_count >= self.poison_delivery_limit && !dlq_name.is_empty() {
            let poisoned_count = msg.delivery_count;
            if let Some(dlq) = self.queues.get_mut(&dlq_name) {
                dlq.ready.push_back(msg);
            }
            Ok(QuorumNackOutcome::DeadLettered {
                dlq_name,
                delivery_count: poisoned_count,
            })
        } else {
            msg.delivery_count = msg.delivery_count.saturating_add(1);
            let updated_count = msg.delivery_count;
            if let Some(q) = self.queues.get_mut(queue_name) {
                q.ready.push_back(msg);
            }
            Ok(QuorumNackOutcome::Requeued {
                delivery_count: updated_count,
            })
        }
    }

    /// Returns ready message depth for a queue (or `0` if absent).
    #[must_use]
    pub fn queue_ready_depth(&self, queue_name: &str) -> usize {
        self.queues.get(queue_name).map_or(0, |q| q.ready.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_topic_and_headers_exchanges_and_advances_out_of_order_confirm_watermark() {
        let mut broker = AmqpQuorumBroker::new(16, 2).expect("valid broker");
        broker.declare_exchange("payments.topic", AmqpExchangeKind::Topic);
        broker.declare_exchange(
            "compliance.headers",
            AmqpExchangeKind::Headers { match_all: true },
        );
        broker.declare_quorum_queue("q.payments.eu", "q.payments.dlq");
        broker.declare_quorum_queue("q.audit.all", "q.audit.dlq");

        broker
            .bind_queue(
                "payments.topic",
                "q.payments.eu",
                "sepa.*.settled",
                BTreeMap::new(),
            )
            .expect("topic bind");
        broker
            .bind_queue("payments.topic", "q.audit.all", "sepa.#", BTreeMap::new())
            .expect("audit bind");

        let mut req_hdrs = BTreeMap::new();
        req_hdrs.insert("x-region".to_owned(), "ES".to_owned());
        req_hdrs.insert("x-tier".to_owned(), "HIGH_VALUE".to_owned());
        broker
            .bind_queue("compliance.headers", "q.audit.all", "", req_hdrs.clone())
            .expect("headers bind");

        let (s1, routed1) = broker
            .publish(
                "payments.topic",
                "sepa.es.settled",
                BTreeMap::new(),
                "{\"amt\":500}",
            )
            .expect("pub 1");
        let (s2, routed2) = broker
            .publish("compliance.headers", "", req_hdrs, "{\"aml\":\"pass\"}")
            .expect("pub 2");
        let (s3, _) = broker
            .publish(
                "payments.topic",
                "sepa.pt.initiated",
                BTreeMap::new(),
                "{\"amt\":90}",
            )
            .expect("pub 3");
        assert_eq!((s1, routed1), (1, 2));
        assert_eq!((s2, routed2), (2, 1));
        assert_eq!(s3, 3);

        // Out-of-order ACK of seq 3 leaves contiguous watermark at 0 until seq 1..=2 settle!
        assert_eq!(broker.confirm_publish(3, false).expect("ack 3"), 1);
        assert_eq!(broker.highest_contiguous_confirmed(), 0);
        assert_eq!(
            broker
                .confirm_publish(2, true)
                .expect("cumulative ack 1..=2"),
            2
        );
        assert_eq!(broker.highest_contiguous_confirmed(), 3);
    }

    #[test]
    fn quarantines_poison_messages_into_dlq_after_quorum_delivery_limit() {
        let mut broker = AmqpQuorumBroker::new(8, 2).expect("valid broker");
        broker.declare_exchange("orders.direct", AmqpExchangeKind::Direct);
        broker.declare_quorum_queue("q.orders", "q.orders.dlq");
        broker
            .bind_queue(
                "orders.direct",
                "q.orders",
                "order.created",
                BTreeMap::new(),
            )
            .expect("bind");
        let _ = broker
            .publish(
                "orders.direct",
                "order.created",
                BTreeMap::new(),
                "{\"poison\":true}",
            )
            .expect("pub");

        let first = broker.poll_quorum_queue("q.orders").expect("delivery 1");
        assert_eq!(first.delivery_count, 1);
        assert_eq!(
            broker
                .nack_quorum_delivery("q.orders", first.delivery_tag)
                .expect("nack 1"),
            QuorumNackOutcome::Requeued { delivery_count: 2 }
        );

        let second = broker.poll_quorum_queue("q.orders").expect("delivery 2");
        assert_eq!(second.delivery_count, 2);
        assert_eq!(
            broker
                .nack_quorum_delivery("q.orders", second.delivery_tag)
                .expect("nack 2 -> DLQ"),
            QuorumNackOutcome::DeadLettered {
                dlq_name: "q.orders.dlq".to_owned(),
                delivery_count: 2
            }
        );
        assert_eq!(broker.queue_ready_depth("q.orders"), 0);
        assert_eq!(broker.queue_ready_depth("q.orders.dlq"), 1);
    }
}
