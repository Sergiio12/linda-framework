//! Clean Architecture, SOLID ports, domain modeling, and diagnostic safety primitives.
//!
//! This module provides zero-infrastructure building blocks for structuring
//! applications into concentric layers:
//!
//! 1. **Domain**: [`EntityId`], [`ValueObject`], [`AggregateVersion`],
//!    [`AggregateEnvelope`], and [`DomainError`] — pure business invariants with
//!    no dependency on HTTP, SQL, or serialization frameworks.
//! 2. **Application (Use Cases & Ports)**: [`ExecutionContext`], [`UseCase`],
//!    [`AsyncUseCase`], [`Clock`], [`SequenceGenerator`], and [`DomainEventPort`]
//!    — orchestrating domain workflows against abstract outbound ports
//!    (Dependency Inversion Principle).
//! 3. **Diagnostic Credential Safety**: [`redact_connection_url`] — ensuring
//!    connection strings recorded in startup timelines, logs, or health details
//!    never leak embedded passwords or tokens.

use crate::EventBus;
use std::fmt;
use std::future::Future;
use std::hash::Hash;
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Semantic classification of a business or application failure.
///
/// The domain chooses the *meaning* of a failure without importing HTTP status
/// types or database error crates; presentation adapters translate each variant
/// into their protocol (for example, RFC 9457 `application/problem+json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DomainErrorKind {
    /// Input failed structural or semantic validation (`422 Unprocessable Content`).
    Validation,
    /// Requested aggregate or resource does not exist (`404 Not Found`).
    NotFound,
    /// State conflict such as duplicate natural key (`409 Conflict`).
    Conflict,
    /// Optimistic concurrency version mismatch (`409 Conflict`).
    Concurrency,
    /// Business invariant violated by an operation (`422 Unprocessable Content`).
    InvariantViolation,
    /// Caller identity is missing or invalid (`401 Unauthorized`).
    Unauthorized,
    /// Caller lacks permission for the operation (`403 Forbidden`).
    Forbidden,
    /// Caller exceeded configured request quota (`429 Too Many Requests`).
    RateLimited,
    /// Execution exceeded its deadline budget (`504 Gateway Timeout`).
    Timeout,
    /// Downstream dependency is temporarily unavailable (`503 Service Unavailable`).
    Unavailable,
    /// Internal storage or adapter failure (`500 Internal Server Error`).
    Infrastructure,
}

impl DomainErrorKind {
    /// Canonical HTTP status code associated with this error category.
    pub const fn http_status(self) -> u16 {
        match self {
            Self::Validation | Self::InvariantViolation => 422,
            Self::NotFound => 404,
            Self::Conflict | Self::Concurrency => 409,
            Self::Unauthorized => 401,
            Self::Forbidden => 403,
            Self::RateLimited => 429,
            Self::Timeout => 504,
            Self::Unavailable => 503,
            Self::Infrastructure => 500,
        }
    }

    /// Standard human-readable RFC 9457 title for this error category.
    pub const fn problem_title(self) -> &'static str {
        match self {
            Self::Validation => "Validation Failed",
            Self::NotFound => "Resource Not Found",
            Self::Conflict => "Resource Conflict",
            Self::Concurrency => "Concurrent Modification Conflict",
            Self::InvariantViolation => "Domain Invariant Violation",
            Self::Unauthorized => "Authentication Required",
            Self::Forbidden => "Access Denied",
            Self::RateLimited => "Too Many Requests",
            Self::Timeout => "Execution Deadline Exceeded",
            Self::Unavailable => "Service Temporarily Unavailable",
            Self::Infrastructure => "Internal Server Error",
        }
    }

    /// Whether this failure represents a caller/client error (`4xx`).
    pub const fn is_client_error(self) -> bool {
        self.http_status() < 500
    }

    /// Whether a distributed caller may safely retry the operation with backoff.
    pub const fn is_retryable(self) -> bool {
        matches!(self, Self::Timeout | Self::Unavailable | Self::Concurrency)
    }
}

/// One field-level domain validation violation.
///
/// Like `ValidationViolation` in the HTTP validation starter, rejected raw input
/// values must never be stored in `message` so secrets or PII are never echoed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldIssue {
    /// Field path that failed validation.
    pub field: String,
    /// Stable machine-readable rule identifier (e.g. `"required"`, `"range"`).
    pub code: String,
    /// Safe explanation of the constraint.
    pub message: String,
}

impl FieldIssue {
    /// Creates a field validation issue.
    pub fn new(
        field: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            field: field.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Framework-agnostic error returned by Domain entities and Application Use Cases.
///
/// `Infrastructure` errors separate their internal diagnostic cause from the
/// public message so presentation layers never leak SQL statements, driver
/// internals, or hostnames to external clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainError {
    kind: DomainErrorKind,
    code: String,
    message: String,
    fields: Vec<FieldIssue>,
    internal_detail: Option<String>,
}

impl DomainError {
    /// Creates a domain error of the given category, machine code, and safe message.
    pub fn new(kind: DomainErrorKind, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind,
            code: code.into(),
            message: message.into(),
            fields: Vec::new(),
            internal_detail: None,
        }
    }

    /// Validation failure on a single message.
    pub fn validation(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Validation, code, message)
    }

    /// Validation failure carrying structured field violations.
    pub fn validation_with_fields(
        code: impl Into<String>,
        message: impl Into<String>,
        fields: Vec<FieldIssue>,
    ) -> Self {
        Self {
            fields,
            ..Self::new(DomainErrorKind::Validation, code, message)
        }
    }

    /// Aggregate or entity lookup miss that violates a use-case precondition.
    pub fn not_found(resource: impl Into<String>, message: impl Into<String>) -> Self {
        let resource = resource.into();
        Self::new(
            DomainErrorKind::NotFound,
            format!("{resource}.not_found"),
            message,
        )
    }

    /// Uniqueness or state transition conflict.
    pub fn conflict(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Conflict, code, message)
    }

    /// Optimistic lock / aggregate version mismatch.
    pub fn concurrency(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Concurrency, code, message)
    }

    /// Business rule invariant violation.
    pub fn invariant(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::InvariantViolation, code, message)
    }

    /// Missing or invalid authentication principal.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Unauthorized, "auth.unauthorized", message)
    }

    /// Authenticated principal lacks required role or permission.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Forbidden, "auth.forbidden", message)
    }

    /// Caller exceeded configured rate limit (`429 Too Many Requests`).
    pub fn rate_limited(message: impl Into<String>) -> Self {
        Self::new(
            DomainErrorKind::RateLimited,
            "resilience.rate_limited",
            message,
        )
    }

    /// Operation exceeded its configured execution deadline.
    pub fn timeout(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Timeout, code, message)
    }

    /// Downstream dependency or pool is temporarily unavailable.
    pub fn unavailable(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(DomainErrorKind::Unavailable, code, message)
    }

    /// Internal adapter/storage failure whose raw cause is kept private.
    pub fn infrastructure(code: impl Into<String>, internal_cause: impl Into<String>) -> Self {
        Self {
            kind: DomainErrorKind::Infrastructure,
            code: code.into(),
            message: "An unexpected internal error occurred".to_owned(),
            fields: Vec::new(),
            internal_detail: Some(internal_cause.into()),
        }
    }

    /// Attaches an internal diagnostic detail for server-side logging only.
    pub fn with_internal_detail(mut self, detail: impl Into<String>) -> Self {
        self.internal_detail = Some(detail.into());
        self
    }

    /// Semantic error category.
    pub const fn kind(&self) -> DomainErrorKind {
        self.kind
    }

    /// Stable machine-readable error code.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Client-safe message suitable for HTTP Problem Details responses.
    pub fn public_message(&self) -> &str {
        if self.kind == DomainErrorKind::Infrastructure {
            "An unexpected internal error occurred"
        } else {
            &self.message
        }
    }

    /// Field-level issues attached to this error, if any.
    pub fn fields(&self) -> &[FieldIssue] {
        &self.fields
    }

    /// Internal diagnostic detail for server logs (never send to untrusted clients).
    pub fn internal_detail(&self) -> Option<&str> {
        self.internal_detail.as_deref()
    }

    /// Canonical HTTP status code for this error.
    pub const fn http_status(&self) -> u16 {
        self.kind.http_status()
    }

    /// Canonical RFC 9457 title for this error.
    pub const fn problem_title(&self) -> &'static str {
        self.kind.problem_title()
    }
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.internal_detail {
            Some(detail) => write!(f, "[{}] {}: {}", self.code, self.message, detail),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

impl std::error::Error for DomainError {}

/// Strongly-typed identifier wrapper preventing primitive obsession across layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId<T>(T);

impl<T> EntityId<T> {
    /// Wraps a raw identifier value.
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// Borrows the underlying identifier.
    pub const fn as_inner(&self) -> &T {
        &self.0
    }

    /// Consumes the wrapper and returns the inner identifier.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl EntityId<i64> {
    /// Validates that a numeric identifier is strictly positive (`> 0`).
    pub fn try_positive(value: i64) -> Result<Self, DomainError> {
        if value <= 0 {
            return Err(DomainError::validation(
                "entity_id.non_positive",
                "entity identifier must be a positive integer",
            ));
        }
        Ok(Self(value))
    }
}

impl EntityId<String> {
    /// Validates that a textual identifier is non-empty after trimming whitespace.
    pub fn try_non_empty(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::validation(
                "entity_id.empty",
                "entity identifier must not be blank",
            ));
        }
        Ok(Self(value))
    }
}

impl<T: fmt::Display> fmt::Display for EntityId<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> From<T> for EntityId<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

/// Contract for immutable Domain Value Objects that enforce self-validation.
pub trait ValueObject {
    /// Verifies all domain invariants of this value object.
    fn validate(&self) -> Result<(), DomainError>;
}

/// Monotonic version token for optimistic concurrency control on aggregates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AggregateVersion(u64);

impl AggregateVersion {
    /// Version assigned to a newly created aggregate before first persistence.
    pub const INITIAL: Self = Self(0);

    /// Wraps an explicit persisted version number.
    pub const fn new(version: u64) -> Self {
        Self(version)
    }

    /// Numeric version value.
    pub const fn value(self) -> u64 {
        self.0
    }

    /// Advances the version by one, failing on `u64::MAX` overflow.
    pub fn next(self) -> Result<Self, DomainError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or_else(|| DomainError::invariant("aggregate.version_overflow", "version overflow"))
    }

    /// Verifies that this aggregate matches the caller's expected version.
    pub fn verify_expected(self, expected: Self) -> Result<(), DomainError> {
        if self != expected {
            return Err(DomainError::concurrency(
                "aggregate.version_mismatch",
                format!(
                    "expected aggregate version {}, found {}",
                    expected.0, self.0
                ),
            ));
        }
        Ok(())
    }
}

impl Default for AggregateVersion {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// Clean Architecture Aggregate Root envelope managing state, optimistic version,
/// and buffered domain events without coupling the entity to an event bus.
#[derive(Debug, Clone)]
pub struct AggregateEnvelope<T, E> {
    state: T,
    version: AggregateVersion,
    pending_events: Vec<E>,
}

impl<T, E> AggregateEnvelope<T, E> {
    /// Wraps a newly created aggregate at [`AggregateVersion::INITIAL`].
    pub fn new(state: T) -> Self {
        Self {
            state,
            version: AggregateVersion::INITIAL,
            pending_events: Vec::new(),
        }
    }

    /// Rehydrates a persisted aggregate with its stored version and no pending events.
    pub fn from_persisted(state: T, version: AggregateVersion) -> Self {
        Self {
            state,
            version,
            pending_events: Vec::new(),
        }
    }

    /// Immutable reference to the aggregate's domain state.
    pub const fn state(&self) -> &T {
        &self.state
    }

    /// Mutable reference to the aggregate's domain state.
    pub fn state_mut(&mut self) -> &mut T {
        &mut self.state
    }

    /// Consumes the envelope and returns its inner domain state.
    pub fn into_state(self) -> T {
        self.state
    }

    /// Current optimistic concurrency version.
    pub const fn version(&self) -> AggregateVersion {
        self.version
    }

    /// Advances the aggregate version after a state transition.
    pub fn bump_version(&mut self) -> Result<AggregateVersion, DomainError> {
        let next = self.version.next()?;
        self.version = next;
        Ok(next)
    }

    /// Buffers a domain event to be dispatched after transaction commit.
    pub fn record_event(&mut self, event: E) {
        self.pending_events.push(event);
    }

    /// Inspects buffered domain events without draining them.
    pub fn peek_events(&self) -> &[E] {
        &self.pending_events
    }

    /// Drains and returns all uncommitted domain events in recording order.
    pub fn pull_events(&mut self) -> Vec<E> {
        std::mem::take(&mut self.pending_events)
    }
}

/// Distributed execution metadata carried into Application Use Cases.
///
/// Decouples business authorization, multi-tenancy, correlation tracing, and
/// deadline enforcement from HTTP headers or transport middleware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionContext {
    correlation_id: String,
    actor: Option<String>,
    roles: Vec<String>,
    tenant: Option<String>,
    started_at_millis: u64,
    deadline_millis: Option<u64>,
}

impl ExecutionContext {
    /// Creates an anonymous execution context with the supplied correlation ID.
    pub fn new(correlation_id: impl Into<String>) -> Self {
        Self {
            correlation_id: correlation_id.into(),
            actor: None,
            roles: Vec::new(),
            tenant: None,
            started_at_millis: SystemClock.now_millis(),
            deadline_millis: None,
        }
    }

    /// Creates an internal system execution context (e.g. startup seed or cron job).
    pub fn system(job_or_component: impl Into<String>) -> Self {
        Self {
            correlation_id: job_or_component.into(),
            actor: Some("system".to_owned()),
            roles: vec!["system".to_owned()],
            tenant: None,
            started_at_millis: SystemClock.now_millis(),
            deadline_millis: None,
        }
    }

    /// Sets the authenticated principal identifier.
    pub fn with_actor(mut self, actor: impl Into<String>) -> Self {
        self.actor = Some(actor.into());
        self
    }

    /// Attaches granted role names to this execution context.
    pub fn with_roles<I, S>(mut self, roles: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.roles = roles.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the tenant identifier for multi-tenant isolation.
    pub fn with_tenant(mut self, tenant: impl Into<String>) -> Self {
        self.tenant = Some(tenant.into());
        self
    }

    /// Overrides the start timestamp (in Unix milliseconds).
    pub const fn with_started_at(mut self, started_at_millis: u64) -> Self {
        self.started_at_millis = started_at_millis;
        self
    }

    /// Sets an absolute execution deadline (in Unix milliseconds).
    pub const fn with_deadline(mut self, deadline_millis: u64) -> Self {
        self.deadline_millis = Some(deadline_millis);
        self
    }

    /// Correlation / trace identifier.
    pub fn correlation_id(&self) -> &str {
        &self.correlation_id
    }

    /// Authenticated principal, if present.
    pub fn actor(&self) -> Option<&str> {
        self.actor.as_deref()
    }

    /// Granted roles for the principal.
    pub fn roles(&self) -> &[String] {
        &self.roles
    }

    /// Tenant identifier, if present.
    pub fn tenant(&self) -> Option<&str> {
        self.tenant.as_deref()
    }

    /// Start timestamp in Unix milliseconds.
    pub const fn started_at_millis(&self) -> u64 {
        self.started_at_millis
    }

    /// Deadline timestamp in Unix milliseconds, if configured.
    pub const fn deadline_millis(&self) -> Option<u64> {
        self.deadline_millis
    }

    /// Ensures an authenticated actor is present, returning `401` semantics otherwise.
    pub fn require_authenticated(&self) -> Result<&str, DomainError> {
        self.actor
            .as_deref()
            .ok_or_else(|| DomainError::unauthorized("authentication is required"))
    }

    /// Checks whether the context holds a given role.
    pub fn has_role(&self, expected: &str) -> bool {
        self.roles.iter().any(|role| role == expected)
    }

    /// Ensures the actor is authenticated and holds at least one of `allowed_roles`.
    pub fn require_any_role(&self, allowed_roles: &[&str]) -> Result<(), DomainError> {
        let _ = self.require_authenticated()?;
        if allowed_roles.iter().any(|role| self.has_role(role)) {
            Ok(())
        } else {
            Err(DomainError::forbidden(
                "insufficient permissions for this operation",
            ))
        }
    }

    /// Checks whether `now_millis` has passed the configured deadline.
    pub fn verify_deadline(&self, now_millis: u64) -> Result<(), DomainError> {
        if let Some(deadline) = self.deadline_millis {
            if now_millis > deadline {
                return Err(DomainError::timeout(
                    "execution.deadline_exceeded",
                    "the operation exceeded its execution deadline",
                ));
            }
        }
        Ok(())
    }
}

/// Synchronous Clean Architecture Use Case contract (Single Responsibility Principle).
pub trait UseCase<Input>: Send + Sync {
    /// Successful output DTO or domain projection returned by this use case.
    type Output;

    /// Executes the business workflow within `context`.
    fn execute(
        &self,
        context: &ExecutionContext,
        input: Input,
    ) -> Result<Self::Output, DomainError>;
}

/// Boxed `Send` future returned by [`AsyncUseCase`].
pub type UseCaseFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, DomainError>> + Send + 'a>>;

/// Asynchronous Clean Architecture Use Case contract.
///
/// Defined without proc-macro dependencies in `linda-core` so application crates
/// can either implement it directly or expose typed `async fn` methods alongside it.
pub trait AsyncUseCase<Input>: Send + Sync {
    /// Successful output DTO or domain projection returned by this use case.
    type Output;

    /// Executes the asynchronous business workflow within `context`.
    fn execute<'a>(
        &'a self,
        context: &'a ExecutionContext,
        input: Input,
    ) -> UseCaseFuture<'a, Self::Output>
    where
        Input: 'a;
}

/// Outbound port abstracting wall-clock time for deterministic testing.
pub trait Clock: Send + Sync {
    /// Current time in milliseconds since the Unix epoch.
    fn now_millis(&self) -> u64;
}

/// Production wall-clock adapter backed by [`SystemTime::now`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_millis(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(0)
    }
}

/// Deterministic clock double for unit tests, safe to share across threads.
#[derive(Debug)]
pub struct FixedClock {
    millis: AtomicU64,
}

impl FixedClock {
    /// Creates a clock frozen at `initial_millis`.
    pub const fn new(initial_millis: u64) -> Self {
        Self {
            millis: AtomicU64::new(initial_millis),
        }
    }

    /// Replaces the current timestamp.
    pub fn set_millis(&self, value: u64) {
        self.millis.store(value, Ordering::Release);
    }

    /// Advances the frozen clock by `delta_millis` with saturating addition.
    pub fn advance_millis(&self, delta_millis: u64) -> u64 {
        let mut current = self.millis.load(Ordering::Acquire);
        loop {
            let next = current.saturating_add(delta_millis);
            match self.millis.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return next,
                Err(observed) => current = observed,
            }
        }
    }
}

impl Clock for FixedClock {
    fn now_millis(&self) -> u64 {
        self.millis.load(Ordering::Acquire)
    }
}

/// Hardware-safe monotonic `i64` sequence generator using Acquire/Release CAS.
///
/// Uses `Ordering::AcqRel` on success and `Ordering::Acquire` on failure so
/// weakly ordered architectures (e.g. ARM64 Windows/Linux) establish proper
/// happens-before edges across threads reserving sequential identifiers.
#[derive(Debug)]
pub struct SequenceGenerator {
    current: AtomicI64,
}

impl SequenceGenerator {
    /// Creates a generator whose next value will be `initial_last_id + 1`.
    pub const fn new(initial_last_id: i64) -> Self {
        Self {
            current: AtomicI64::new(initial_last_id),
        }
    }

    /// Resets the floor so subsequent IDs are strictly greater than `last_id`.
    pub fn reset_at_least(&self, last_id: i64) {
        let mut observed = self.current.load(Ordering::Acquire);
        while last_id > observed {
            match self.current.compare_exchange_weak(
                observed,
                last_id,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => observed = actual,
            }
        }
    }

    /// Returns the last reserved identifier.
    pub fn current(&self) -> i64 {
        self.current.load(Ordering::Acquire)
    }

    /// Atomically reserves the next positive identifier, failing on `i64::MAX` overflow.
    pub fn next_id(&self) -> Result<i64, DomainError> {
        let mut last = self.current.load(Ordering::Acquire);
        loop {
            let Some(next) = last.checked_add(1) else {
                return Err(DomainError::infrastructure(
                    "sequence.overflow",
                    "64-bit identifier sequence is exhausted",
                ));
            };
            match self.current.compare_exchange_weak(
                last,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(next),
                Err(actual) => last = actual,
            }
        }
    }
}

impl Default for SequenceGenerator {
    fn default() -> Self {
        Self::new(0)
    }
}

/// Outbound port for publishing Domain Events from Application Use Cases.
pub trait DomainEventPort<E>: Send + Sync {
    /// Publishes `event` to interested subscribers and returns listener count.
    fn publish(&self, event: E) -> Result<usize, DomainError>;
}

/// Infrastructure adapter bridging [`DomainEventPort`] onto Linda's in-process [`EventBus`].
#[derive(Clone)]
pub struct EventBusPortAdapter {
    bus: EventBus,
}

impl EventBusPortAdapter {
    /// Wraps an [`EventBus`] as a Clean Architecture outbound port.
    pub fn new(bus: EventBus) -> Self {
        Self { bus }
    }

    /// Underlying event bus reference.
    pub const fn bus(&self) -> &EventBus {
        &self.bus
    }
}

impl<E: 'static> DomainEventPort<E> for EventBusPortAdapter {
    fn publish(&self, event: E) -> Result<usize, DomainError> {
        Ok(self.bus.publish(event))
    }
}

/// Redacts embedded credentials from database and service connection strings.
///
/// Supports both RFC 3986 URI forms (`postgres://user:secret@host:5432/db`,
/// `oracle://scott:tiger@host:1521/FREEPDB1`, including passwords that themselves
/// contain `@` or sensitive query parameters like `?password=...`) and
/// semicolon-delimited key-value strings (`Server=tcp:host,1433;User ID=sa;Password=...;`
/// used by Microsoft SQL Server, ODBC, and Oracle clients on Windows 10).
pub fn redact_connection_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains(';') && !trimmed.contains("://") {
        return redact_semicolon_connection_string(trimmed);
    }
    if let Some((scheme, remainder)) = trimmed.split_once("://") {
        return redact_uri_connection_string(scheme, remainder);
    }
    // JDBC-wrapped URIs such as `jdbc:oracle:thin:user/pass@//host:1521/pdb`
    // or `jdbc:sqlserver://host:1433;password=...`
    if let Some(after_thin) = trimmed.strip_prefix("jdbc:oracle:thin:") {
        if let Some((credentials, host_part)) = after_thin.split_once('@') {
            if let Some((user, _password)) = credentials.split_once('/') {
                if !user.is_empty() {
                    return format!("jdbc:oracle:thin:{user}/****@{host_part}");
                }
            }
        }
    }
    if trimmed.contains(';') {
        return redact_semicolon_connection_string(trimmed);
    }
    redact_query_segment_if_present(trimmed)
}

fn redact_uri_connection_string(scheme: &str, remainder: &str) -> String {
    let authority_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
    let authority = &remainder[..authority_end];
    let tail = &remainder[authority_end..];

    // Use `rfind('@')` so passwords containing literal `@` characters still
    // split at the true host boundary rather than leaking a password suffix.
    let redacted_authority = if let Some(at_pos) = authority.rfind('@') {
        let userinfo = &authority[..at_pos];
        let host = &authority[at_pos + 1..];
        if let Some((user, _password)) = userinfo.split_once(':') {
            format!("{user}:****@{host}")
        } else {
            format!("{userinfo}@{host}")
        }
    } else {
        authority.to_owned()
    };

    let redacted_tail = redact_uri_tail(tail);
    format!("{scheme}://{redacted_authority}{redacted_tail}")
}

fn redact_uri_tail(tail: &str) -> String {
    // Handle MSSQL/JDBC semicolon properties appended to a URI path (`;password=...`).
    let tail = if tail.contains(';') {
        redact_semicolon_connection_string(tail)
    } else {
        tail.to_owned()
    };
    redact_query_segment_if_present(&tail)
}

fn redact_query_segment_if_present(input: &str) -> String {
    let Some((before_query, query_and_fragment)) = input.split_once('?') else {
        return input.to_owned();
    };
    let (query, fragment) = match query_and_fragment.split_once('#') {
        Some((q, frag)) => (q, Some(frag)),
        None => (query_and_fragment, None),
    };
    let redacted_params = query
        .split('&')
        .map(|pair| {
            if let Some((key, _value)) = pair.split_once('=') {
                if is_sensitive_connection_key(key) {
                    return format!("{key}=****");
                }
            }
            pair.to_owned()
        })
        .collect::<Vec<_>>()
        .join("&");
    match fragment {
        Some(frag) => format!("{before_query}?{redacted_params}#{frag}"),
        None => format!("{before_query}?{redacted_params}"),
    }
}

fn redact_semicolon_connection_string(input: &str) -> String {
    input
        .split(';')
        .map(|segment| {
            if let Some((key, _value)) = segment.split_once('=') {
                if is_sensitive_connection_key(key.trim()) {
                    return format!("{key}=****");
                }
            }
            segment.to_owned()
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn is_sensitive_connection_key(key: &str) -> bool {
    let normalized = key.trim().to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "password"
            | "pwd"
            | "pass"
            | "secret"
            | "token"
            | "access_token"
            | "apikey"
            | "api_key"
            | "api-key"
            | "client_secret"
            | "sharedaccesskey"
    ) || [
        "password",
        "secret",
        "token",
        "credential",
        "api-key",
        "api_key",
        "private-key",
    ]
    .iter()
    .any(|marker| normalized.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct SampleOrder {
        id: EntityId<i64>,
        total_cents: i64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct OrderPlaced {
        order_id: i64,
    }

    struct MoneyCents(i64);

    impl ValueObject for MoneyCents {
        fn validate(&self) -> Result<(), DomainError> {
            if self.0 < 0 {
                return Err(DomainError::invariant(
                    "money.negative",
                    "monetary amount cannot be negative",
                ));
            }
            Ok(())
        }
    }

    struct PlaceOrderUseCase;

    impl UseCase<i64> for PlaceOrderUseCase {
        type Output = AggregateEnvelope<SampleOrder, OrderPlaced>;

        fn execute(
            &self,
            context: &ExecutionContext,
            amount_cents: i64,
        ) -> Result<Self::Output, DomainError> {
            context.require_any_role(&["customer", "admin"])?;
            MoneyCents(amount_cents).validate()?;
            let mut aggregate = AggregateEnvelope::new(SampleOrder {
                id: EntityId::try_positive(1)?,
                total_cents: amount_cents,
            });
            aggregate.bump_version()?;
            aggregate.record_event(OrderPlaced { order_id: 1 });
            Ok(aggregate)
        }
    }

    #[test]
    fn domain_error_masks_infrastructure_internals_from_public_message() {
        let infra = DomainError::infrastructure(
            "db.connection_refused",
            "TCP 10.0.4.19:5432 refused for role clinic_rw",
        );
        assert_eq!(infra.http_status(), 500);
        assert_eq!(infra.problem_title(), "Internal Server Error");
        assert_eq!(
            infra.public_message(),
            "An unexpected internal error occurred"
        );
        assert_eq!(
            infra.internal_detail(),
            Some("TCP 10.0.4.19:5432 refused for role clinic_rw")
        );
        assert!(!infra.kind().is_client_error());

        let validation = DomainError::validation_with_fields(
            "pet.invalid",
            "Request failed validation",
            vec![FieldIssue::new("name", "required", "must not be blank")],
        );
        assert_eq!(validation.http_status(), 422);
        assert!(validation.kind().is_client_error());
        assert_eq!(validation.fields().len(), 1);
        assert_eq!(validation.public_message(), "Request failed validation");
    }

    #[test]
    fn entity_id_validates_positive_numbers_and_non_empty_strings() {
        assert_eq!(EntityId::try_positive(42).unwrap().into_inner(), 42);
        assert!(EntityId::try_positive(0).is_err());
        assert!(EntityId::try_positive(-5).is_err());

        assert_eq!(
            EntityId::try_non_empty("ord_123").unwrap().as_inner(),
            "ord_123"
        );
        assert!(EntityId::try_non_empty("   ").is_err());
    }

    #[test]
    fn aggregate_envelope_tracks_optimistic_versions_and_drains_domain_events() {
        let context = ExecutionContext::new("req-1")
            .with_actor("user-9")
            .with_roles(["customer"]);
        let use_case = PlaceOrderUseCase;

        let mut aggregate = use_case.execute(&context, 2500).expect("valid order");
        assert_eq!(aggregate.version(), AggregateVersion::new(1));
        assert!(aggregate
            .version()
            .verify_expected(AggregateVersion::new(1))
            .is_ok());
        assert_eq!(
            aggregate
                .version()
                .verify_expected(AggregateVersion::INITIAL)
                .unwrap_err()
                .kind(),
            DomainErrorKind::Concurrency
        );
        assert_eq!(aggregate.peek_events().len(), 1);
        let events = aggregate.pull_events();
        assert_eq!(events, vec![OrderPlaced { order_id: 1 }]);
        assert!(aggregate.peek_events().is_empty());
    }

    #[test]
    fn execution_context_enforces_authentication_roles_and_deadlines() {
        let anonymous = ExecutionContext::new("trace-anon");
        assert_eq!(
            anonymous.require_authenticated().unwrap_err().kind(),
            DomainErrorKind::Unauthorized
        );

        let reader = ExecutionContext::new("trace-reader")
            .with_actor("alice")
            .with_roles(["reader"])
            .with_tenant("hospital-es")
            .with_started_at(1_000)
            .with_deadline(2_000);
        assert_eq!(reader.tenant(), Some("hospital-es"));
        assert_eq!(
            reader.require_any_role(&["admin"]).unwrap_err().kind(),
            DomainErrorKind::Forbidden
        );
        assert!(reader.require_any_role(&["reader", "admin"]).is_ok());
        assert!(reader.verify_deadline(2_000).is_ok());
        assert_eq!(
            reader.verify_deadline(2_001).unwrap_err().kind(),
            DomainErrorKind::Timeout
        );
    }

    #[test]
    fn fixed_clock_and_sequence_generator_advance_atomically() {
        let clock = FixedClock::new(10_000);
        assert_eq!(clock.now_millis(), 10_000);
        assert_eq!(clock.advance_millis(250), 10_250);
        assert_eq!(clock.now_millis(), 10_250);

        let sequence = SequenceGenerator::new(0);
        assert_eq!(sequence.next_id().unwrap(), 1);
        assert_eq!(sequence.next_id().unwrap(), 2);
        sequence.reset_at_least(10);
        assert_eq!(sequence.next_id().unwrap(), 11);
        sequence.reset_at_least(3);
        assert_eq!(sequence.next_id().unwrap(), 12);

        let exhausted = SequenceGenerator::new(i64::MAX);
        assert_eq!(
            exhausted.next_id().unwrap_err().kind(),
            DomainErrorKind::Infrastructure
        );
    }

    #[test]
    fn event_bus_port_adapter_dispatches_domain_events_through_the_port() {
        let bus = EventBus::new();
        let observed = std::sync::Arc::new(AtomicI64::new(0));
        let listener_copy = std::sync::Arc::clone(&observed);
        let _sub = bus.subscribe::<OrderPlaced>(move |event| {
            listener_copy.store(event.order_id, Ordering::Release);
        });
        let port = EventBusPortAdapter::new(bus);

        let delivered = port.publish(OrderPlaced { order_id: 77 }).unwrap();
        assert_eq!(delivered, 1);
        assert_eq!(observed.load(Ordering::Acquire), 77);
    }

    #[test]
    fn redacts_credentials_across_uri_jdbc_and_semicolon_connection_strings() {
        // Standard URI with `@` inside the password itself.
        assert_eq!(
            redact_connection_url("postgres://clinic:p@ss:w0rd@db.example.internal:5432/pets"),
            "postgres://clinic:****@db.example.internal:5432/pets"
        );
        // Query parameters carrying secrets vs benign SQLite mode flags.
        assert_eq!(
            redact_connection_url("sqlite://petclinic.db?mode=rwc&password=topsecret"),
            "sqlite://petclinic.db?mode=rwc&password=****"
        );
        // Microsoft SQL Server ADO.NET / Windows 10 connection string.
        assert_eq!(
            redact_connection_url(
                "Server=tcp:sql01.corp.local,1433;Database=LindaDb;User ID=sa;Password=Str0ng!Pass;TrustServerCertificate=true"
            ),
            "Server=tcp:sql01.corp.local,1433;Database=LindaDb;User ID=sa;Password=****;TrustServerCertificate=true"
        );
        // Oracle JDBC thin URL with embedded credentials.
        assert_eq!(
            redact_connection_url("jdbc:oracle:thin:system/Oracl3Secret@//localhost:1521/FREEPDB1"),
            "jdbc:oracle:thin:system/****@//localhost:1521/FREEPDB1"
        );
        // URL without credentials stays untouched.
        assert_eq!(redact_connection_url("sqlite::memory:"), "sqlite::memory:");
    }
}
