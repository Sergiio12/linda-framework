//! Clean Architecture CQRS Mediator (`Command` / `Query` bus) and WHATWG
//! Server-Sent Events (`SseEvent`, `SseRingBuffer`) wire primitives.

use crate::architecture::{Clock, DomainError, ExecutionContext, SystemClock};
use std::any::{Any, TypeId};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// Marker trait for a state-mutating application command.
pub trait Command: Send + Sync + 'static {
    /// Result value returned when the command succeeds.
    type Output: Send + Sync + 'static;
}

/// Synchronous handler for a [`Command`] of type `C`.
pub trait CommandHandler<C: Command>: Send + Sync + 'static {
    /// Validates invariants and executes `command` within `ctx`.
    fn handle(&self, ctx: &ExecutionContext, command: C) -> Result<C::Output, DomainError>;
}

/// Marker trait for a side-effect-free read query.
pub trait Query: Send + Sync + 'static {
    /// Read-model projection returned by the query.
    type Output: Send + Sync + 'static;
}

/// Synchronous handler for a [`Query`] of type `Q`.
pub trait QueryHandler<Q: Query>: Send + Sync + 'static {
    /// Evaluates `query` within `ctx` without mutating domain state.
    fn handle(&self, ctx: &ExecutionContext, query: Q) -> Result<Q::Output, DomainError>;
}

type ErasedHandler = Box<
    dyn Fn(&ExecutionContext, Box<dyn Any + Send>) -> Result<Box<dyn Any + Send>, DomainError>
        + Send
        + Sync,
>;

/// Diagnostic counters reported by [`Mediator::metrics`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediatorMetrics {
    pub commands_dispatched: u64,
    pub commands_failed: u64,
    pub queries_dispatched: u64,
    pub queries_failed: u64,
}

/// In-process Clean Architecture CQRS bus decoupling presentation controllers from
/// concrete command and query handlers while enforcing [`ExecutionContext`] deadlines.
#[derive(Clone, Default)]
pub struct Mediator {
    inner: Arc<MediatorInner>,
}

#[derive(Default)]
struct MediatorInner {
    commands: RwLock<HashMap<TypeId, ErasedHandler>>,
    queries: RwLock<HashMap<TypeId, ErasedHandler>>,
    commands_dispatched: AtomicU64,
    commands_failed: AtomicU64,
    queries_dispatched: AtomicU64,
    queries_failed: AtomicU64,
}

impl std::fmt::Debug for Mediator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mediator")
            .field("metrics", &self.metrics())
            .finish()
    }
}

impl Mediator {
    /// Creates an empty CQRS mediator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the handler responsible for command type `C`.
    pub fn register_command<C, H>(&self, handler: H)
    where
        C: Command,
        H: CommandHandler<C>,
    {
        let wrapped: ErasedHandler = Box::new(move |ctx, raw| {
            let cmd = *raw.downcast::<C>().map_err(|_| {
                DomainError::infrastructure("mediator.type_mismatch", "command type mismatch")
            })?;
            let out = handler.handle(ctx, cmd)?;
            Ok(Box::new(out))
        });
        let mut guard = self
            .inner
            .commands
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(TypeId::of::<C>(), wrapped);
    }

    /// Registers the handler responsible for query type `Q`.
    pub fn register_query<Q, H>(&self, handler: H)
    where
        Q: Query,
        H: QueryHandler<Q>,
    {
        let wrapped: ErasedHandler = Box::new(move |ctx, raw| {
            let qry = *raw.downcast::<Q>().map_err(|_| {
                DomainError::infrastructure("mediator.type_mismatch", "query type mismatch")
            })?;
            let out = handler.handle(ctx, qry)?;
            Ok(Box::new(out))
        });
        let mut guard = self
            .inner
            .queries
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(TypeId::of::<Q>(), wrapped);
    }

    /// Dispatches `command` after verifying `ctx.verify_deadline(...)`.
    pub fn send_command<C: Command>(
        &self,
        ctx: &ExecutionContext,
        command: C,
    ) -> Result<C::Output, DomainError> {
        self.inner
            .commands_dispatched
            .fetch_add(1, Ordering::Relaxed);
        if let Err(err) = ctx.verify_deadline(SystemClock.now_millis()) {
            self.inner.commands_failed.fetch_add(1, Ordering::Relaxed);
            return Err(err);
        }
        let guard = self
            .inner
            .commands
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(handler) = guard.get(&TypeId::of::<C>()) else {
            self.inner.commands_failed.fetch_add(1, Ordering::Relaxed);
            return Err(DomainError::infrastructure(
                "mediator.missing_handler",
                format!(
                    "no CommandHandler registered for `{}`",
                    std::any::type_name::<C>()
                ),
            ));
        };
        match handler(ctx, Box::new(command)) {
            Ok(boxed) => boxed.downcast::<C::Output>().map(|v| *v).map_err(|_| {
                DomainError::infrastructure(
                    "mediator.downcast",
                    "mediator command output downcast failed",
                )
            }),
            Err(err) => {
                self.inner.commands_failed.fetch_add(1, Ordering::Relaxed);
                Err(err)
            }
        }
    }

    /// Dispatches `query` after verifying `ctx.verify_deadline(...)`.
    pub fn send_query<Q: Query>(
        &self,
        ctx: &ExecutionContext,
        query: Q,
    ) -> Result<Q::Output, DomainError> {
        self.inner
            .queries_dispatched
            .fetch_add(1, Ordering::Relaxed);
        if let Err(err) = ctx.verify_deadline(SystemClock.now_millis()) {
            self.inner.queries_failed.fetch_add(1, Ordering::Relaxed);
            return Err(err);
        }
        let guard = self
            .inner
            .queries
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(handler) = guard.get(&TypeId::of::<Q>()) else {
            self.inner.queries_failed.fetch_add(1, Ordering::Relaxed);
            return Err(DomainError::infrastructure(
                "mediator.missing_handler",
                format!(
                    "no QueryHandler registered for `{}`",
                    std::any::type_name::<Q>()
                ),
            ));
        };
        match handler(ctx, Box::new(query)) {
            Ok(boxed) => boxed.downcast::<Q::Output>().map(|v| *v).map_err(|_| {
                DomainError::infrastructure(
                    "mediator.downcast",
                    "mediator query output downcast failed",
                )
            }),
            Err(err) => {
                self.inner.queries_failed.fetch_add(1, Ordering::Relaxed);
                Err(err)
            }
        }
    }

    /// Snapshot of command and query execution counters.
    pub fn metrics(&self) -> MediatorMetrics {
        MediatorMetrics {
            commands_dispatched: self.inner.commands_dispatched.load(Ordering::Relaxed),
            commands_failed: self.inner.commands_failed.load(Ordering::Relaxed),
            queries_dispatched: self.inner.queries_dispatched.load(Ordering::Relaxed),
            queries_failed: self.inner.queries_failed.load(Ordering::Relaxed),
        }
    }
}

/// One WHATWG Server-Sent Event frame (`text/event-stream`), immune to header/line injection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    id: Option<String>,
    event: Option<String>,
    retry_ms: Option<u64>,
    comment: Option<String>,
    data: String,
}

impl SseEvent {
    /// Creates an SSE message carrying UTF-8 `data`.
    pub fn message(data: impl Into<String>) -> Self {
        Self {
            id: None,
            event: None,
            retry_ms: None,
            comment: None,
            data: data.into(),
        }
    }

    /// Creates a comment-only heartbeat frame (`: keep-alive\n\n`).
    pub fn keep_alive() -> Self {
        Self {
            id: None,
            event: None,
            retry_ms: None,
            comment: Some("keep-alive".to_owned()),
            data: String::new(),
        }
    }

    /// Sets the `id:` field (CR/LF characters are stripped to prevent frame injection).
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(strip_line_breaks(&id.into()));
        self
    }

    /// Sets the `event:` type name (CR/LF characters are stripped).
    pub fn with_event(mut self, event: impl Into<String>) -> Self {
        self.event = Some(strip_line_breaks(&event.into()));
        self
    }

    /// Sets client reconnection `retry:` interval in milliseconds.
    pub fn with_retry_ms(mut self, retry_ms: u64) -> Self {
        self.retry_ms = Some(retry_ms);
        self
    }

    /// Serializes the frame according to the WHATWG Server-Sent Events wire format.
    pub fn to_wire_frame(&self) -> String {
        let mut out = String::with_capacity(self.data.len() + 48);
        if let Some(comment) = &self.comment {
            for line in split_crlf_lines(comment) {
                out.push_str(": ");
                out.push_str(line);
                out.push('\n');
            }
        }
        if let Some(id) = &self.id {
            out.push_str("id: ");
            out.push_str(id);
            out.push('\n');
        }
        if let Some(event) = &self.event {
            out.push_str("event: ");
            out.push_str(event);
            out.push('\n');
        }
        if let Some(retry) = self.retry_ms {
            out.push_str(&format!("retry: {retry}\n"));
        }
        if !self.data.is_empty() || self.comment.is_none() {
            for line in split_crlf_lines(&self.data) {
                out.push_str("data: ");
                out.push_str(line);
                out.push('\n');
            }
        }
        out.push('\n');
        out
    }
}

/// Bounded replay buffer of [`SseEvent`]s supporting `Last-Event-ID` catch-up on reconnect.
#[derive(Clone, Debug)]
pub struct SseRingBuffer {
    capacity: usize,
    seq: Arc<AtomicU64>,
    frames: Arc<Mutex<VecDeque<(u64, SseEvent)>>>,
}

impl SseRingBuffer {
    /// Creates a bounded SSE replay buffer holding up to `capacity` events.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            seq: Arc::new(AtomicU64::new(0)),
            frames: Arc::new(Mutex::new(VecDeque::with_capacity(capacity.clamp(1, 256)))),
        }
    }

    /// Appends an event, assigning a monotonic numeric `id` when none was set.
    pub fn publish(&self, event: SseEvent) -> u64 {
        let id_num = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let tagged = if event.id.is_some() {
            event
        } else {
            event.with_id(id_num.to_string())
        };
        let mut guard = self
            .frames
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back((id_num, tagged));
        id_num
    }

    /// Returns buffered events strictly newer than `last_event_id` (`0` returns all buffered).
    pub fn replay_since(&self, last_event_id: u64) -> Vec<SseEvent> {
        let guard = self
            .frames
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .iter()
            .filter(|(seq, _)| *seq > last_event_id)
            .map(|(_, ev)| ev.clone())
            .collect()
    }
}

fn strip_line_breaks(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .collect()
}

fn split_crlf_lines(value: &str) -> Vec<&str> {
    if value.is_empty() {
        return vec![""];
    }
    value
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CreateOrder {
        amount: i64,
    }
    impl Command for CreateOrder {
        type Output = u64;
    }

    struct CreateOrderHandler;
    impl CommandHandler<CreateOrder> for CreateOrderHandler {
        fn handle(&self, _ctx: &ExecutionContext, cmd: CreateOrder) -> Result<u64, DomainError> {
            if cmd.amount <= 0 {
                return Err(DomainError::validation("amount", "amount must be positive"));
            }
            Ok(cmd.amount as u64)
        }
    }

    struct GetOrderTotal {
        order_id: u64,
    }
    impl Query for GetOrderTotal {
        type Output = String;
    }

    struct GetOrderTotalHandler;
    impl QueryHandler<GetOrderTotal> for GetOrderTotalHandler {
        fn handle(
            &self,
            _ctx: &ExecutionContext,
            qry: GetOrderTotal,
        ) -> Result<String, DomainError> {
            Ok(format!("order:{}:paid", qry.order_id))
        }
    }

    #[test]
    fn mediator_dispatches_commands_and_queries_and_tracks_metrics() {
        let mediator = Mediator::new();
        mediator.register_command(CreateOrderHandler);
        mediator.register_query(GetOrderTotalHandler);

        let ctx = ExecutionContext::system("req-cqrs-1");
        let created = mediator
            .send_command(&ctx, CreateOrder { amount: 4500 })
            .unwrap();
        assert_eq!(created, 4500);

        let err = mediator
            .send_command(&ctx, CreateOrder { amount: -1 })
            .unwrap_err();
        assert_eq!(err.http_status(), 422);

        let status = mediator
            .send_query(&ctx, GetOrderTotal { order_id: 42 })
            .unwrap();
        assert_eq!(status, "order:42:paid");

        let m = mediator.metrics();
        assert_eq!(m.commands_dispatched, 2);
        assert_eq!(m.commands_failed, 1);
        assert_eq!(m.queries_dispatched, 1);
        assert_eq!(m.queries_failed, 0);
    }

    #[test]
    fn sse_event_and_ring_buffer_prevent_injection_and_replay_since_last_id() {
        let ev = SseEvent::message("line1\r\nline2")
            .with_id("99\nevil: header")
            .with_event("order.created\r\n")
            .with_retry_ms(3000);
        let wire = ev.to_wire_frame();
        assert_eq!(
            wire,
            "id: 99evil: header\nevent: order.created\nretry: 3000\ndata: line1\ndata: line2\n\n"
        );

        let ring = SseRingBuffer::new(2);
        ring.publish(SseEvent::message("first"));
        ring.publish(SseEvent::message("second"));
        ring.publish(SseEvent::message("third"));

        let replayed = ring.replay_since(2);
        assert_eq!(replayed.len(), 1);
        assert!(replayed[0].to_wire_frame().contains("data: third\n"));
    }
}
