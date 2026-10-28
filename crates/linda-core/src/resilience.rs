//! Distributed-systems fault-tolerance and traffic-shaping primitives:
//! [`CircuitBreaker`], [`TokenBucketRateLimiter`], [`KeyedRateLimiter`],
//! [`Bulkhead`], and [`BackoffPolicy`].
//!
//! Built strictly on `std` and [`CachePadded`] atomics so inner Application and
//! Infrastructure layers gain deterministic protection against cascading
//! failures without external runtime dependencies.

use crate::architecture::DomainError;
use crate::hardware::CachePadded;
use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::fmt;
use std::future::Future;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ============================================================================
// 1. Circuit Breaker
// ============================================================================

/// Operational state of a [`CircuitBreaker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    /// Normal operation; failures are counted until `failure_threshold` is reached.
    Closed,
    /// Fast-fail state; calls are rejected immediately until `open_cooldown` elapses.
    Open,
    /// Trial recovery state; a limited probe stream must succeed to close the circuit.
    HalfOpen,
}

impl CircuitState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "CLOSED",
            Self::Open => "OPEN",
            Self::HalfOpen => "HALF_OPEN",
        }
    }
}

/// Configuration thresholds for a [`CircuitBreaker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CircuitBreakerConfig {
    pub failure_threshold: u32,
    pub half_open_success_threshold: u32,
    pub open_cooldown: Duration,
}

impl Default for CircuitBreakerConfig {
    fn default() -> Self {
        Self {
            failure_threshold: 5,
            half_open_success_threshold: 2,
            open_cooldown: Duration::from_secs(15),
        }
    }
}

/// Point-in-time telemetry snapshot of a [`CircuitBreaker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CircuitBreakerSnapshot {
    pub name: String,
    pub state: CircuitState,
    pub consecutive_failures: u32,
    pub half_open_successes: u32,
    pub calls_succeeded: u64,
    pub calls_failed: u64,
    pub calls_rejected: u64,
}

/// Error returned when executing an operation through a [`CircuitBreaker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CircuitBreakerError<E> {
    /// The circuit is currently [`CircuitState::Open`] and fast-rejected the call.
    Open {
        circuit: String,
        retry_after: Duration,
    },
    /// The protected operation ran and returned an error.
    Inner(E),
}

impl<E: fmt::Display> fmt::Display for CircuitBreakerError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open {
                circuit,
                retry_after,
            } => write!(
                f,
                "circuit breaker `{circuit}` is OPEN (retry after {}ms)",
                retry_after.as_millis()
            ),
            Self::Inner(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl<E: Error + 'static> Error for CircuitBreakerError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Open { .. } => None,
            Self::Inner(err) => Some(err),
        }
    }
}

impl From<CircuitBreakerError<DomainError>> for DomainError {
    fn from(err: CircuitBreakerError<DomainError>) -> Self {
        match err {
            CircuitBreakerError::Open {
                circuit,
                retry_after,
            } => DomainError::infrastructure(
                "resilience.circuit_open",
                format!(
                    "downstream dependency `{circuit}` is temporarily unavailable; retry in {}ms",
                    retry_after.as_millis()
                ),
            ),
            CircuitBreakerError::Inner(domain_err) => domain_err,
        }
    }
}

struct CircuitMutable {
    state: CircuitState,
    consecutive_failures: u32,
    half_open_successes: u32,
    opened_at: Option<Instant>,
    half_open_probe_in_flight: bool,
}

/// Thread-safe, poison-resilient circuit breaker for SQL pools, RPC clients, and hardware buses.
pub struct CircuitBreaker {
    name: String,
    config: CircuitBreakerConfig,
    inner: Mutex<CircuitMutable>,
    calls_succeeded: CachePadded<AtomicU64>,
    calls_failed: CachePadded<AtomicU64>,
    calls_rejected: CachePadded<AtomicU64>,
}

impl CircuitBreaker {
    pub fn new(name: impl Into<String>, config: CircuitBreakerConfig) -> Self {
        Self {
            name: name.into(),
            config: CircuitBreakerConfig {
                failure_threshold: config.failure_threshold.max(1),
                half_open_success_threshold: config.half_open_success_threshold.max(1),
                open_cooldown: config.open_cooldown,
            },
            inner: Mutex::new(CircuitMutable {
                state: CircuitState::Closed,
                consecutive_failures: 0,
                half_open_successes: 0,
                opened_at: None,
                half_open_probe_in_flight: false,
            }),
            calls_succeeded: CachePadded::new(AtomicU64::new(0)),
            calls_failed: CachePadded::new(AtomicU64::new(0)),
            calls_rejected: CachePadded::new(AtomicU64::new(0)),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn snapshot(&self) -> CircuitBreakerSnapshot {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        CircuitBreakerSnapshot {
            name: self.name.clone(),
            state: guard.state,
            consecutive_failures: guard.consecutive_failures,
            half_open_successes: guard.half_open_successes,
            calls_succeeded: self.calls_succeeded.load(Ordering::Acquire),
            calls_failed: self.calls_failed.load(Ordering::Acquire),
            calls_rejected: self.calls_rejected.load(Ordering::Acquire),
        }
    }

    /// Executes a synchronous fallible operation protected by this circuit breaker.
    pub fn call<T, E>(
        &self,
        op: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, CircuitBreakerError<E>> {
        self.call_at(Instant::now(), op)
    }

    /// Deterministic clock-injected variant of [`Self::call`].
    pub fn call_at<T, E>(
        &self,
        now: Instant,
        op: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, CircuitBreakerError<E>> {
        let is_probe = self.acquire_permission(now)?;
        match op() {
            Ok(val) => {
                self.record_success(is_probe);
                Ok(val)
            }
            Err(err) => {
                self.record_failure(now, is_probe);
                Err(CircuitBreakerError::Inner(err))
            }
        }
    }

    /// Executes an asynchronous fallible operation protected by this circuit breaker.
    pub async fn call_async<F, Fut, T, E>(&self, op: F) -> Result<T, CircuitBreakerError<E>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, E>>,
    {
        let now = Instant::now();
        let is_probe = self.acquire_permission(now)?;
        match op().await {
            Ok(val) => {
                self.record_success(is_probe);
                Ok(val)
            }
            Err(err) => {
                self.record_failure(Instant::now(), is_probe);
                Err(CircuitBreakerError::Inner(err))
            }
        }
    }

    fn acquire_permission<E>(&self, now: Instant) -> Result<bool, CircuitBreakerError<E>> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match guard.state {
            CircuitState::Closed => Ok(false),
            CircuitState::Open => {
                let opened_at = guard.opened_at.unwrap_or(now);
                let elapsed = now.saturating_duration_since(opened_at);
                if elapsed >= self.config.open_cooldown {
                    guard.state = CircuitState::HalfOpen;
                    guard.half_open_successes = 0;
                    guard.half_open_probe_in_flight = true;
                    Ok(true)
                } else {
                    self.calls_rejected.fetch_add(1, Ordering::AcqRel);
                    Err(CircuitBreakerError::Open {
                        circuit: self.name.clone(),
                        retry_after: self.config.open_cooldown.saturating_sub(elapsed),
                    })
                }
            }
            CircuitState::HalfOpen => {
                if guard.half_open_probe_in_flight {
                    self.calls_rejected.fetch_add(1, Ordering::AcqRel);
                    Err(CircuitBreakerError::Open {
                        circuit: self.name.clone(),
                        retry_after: Duration::from_millis(50),
                    })
                } else {
                    guard.half_open_probe_in_flight = true;
                    Ok(true)
                }
            }
        }
    }

    fn record_success(&self, is_probe: bool) {
        self.calls_succeeded.fetch_add(1, Ordering::AcqRel);
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if is_probe || guard.state == CircuitState::HalfOpen {
            guard.half_open_probe_in_flight = false;
            guard.half_open_successes = guard.half_open_successes.saturating_add(1);
            if guard.half_open_successes >= self.config.half_open_success_threshold {
                guard.state = CircuitState::Closed;
                guard.consecutive_failures = 0;
                guard.half_open_successes = 0;
                guard.opened_at = None;
            }
        } else {
            guard.consecutive_failures = 0;
        }
    }

    fn record_failure(&self, now: Instant, is_probe: bool) {
        self.calls_failed.fetch_add(1, Ordering::AcqRel);
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if is_probe || guard.state == CircuitState::HalfOpen {
            guard.half_open_probe_in_flight = false;
            guard.state = CircuitState::Open;
            guard.opened_at = Some(now);
            guard.half_open_successes = 0;
            return;
        }
        guard.consecutive_failures = guard.consecutive_failures.saturating_add(1);
        if guard.consecutive_failures >= self.config.failure_threshold {
            guard.state = CircuitState::Open;
            guard.opened_at = Some(now);
        }
    }
}

// ============================================================================
// 2. Token-Bucket & Bounded Keyed Rate Limiter
// ============================================================================

/// Outcome of a rate-limit token acquisition check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitDecision {
    Allowed { remaining_tokens: u32 },
    Throttled { retry_after: Duration },
}

impl RateLimitDecision {
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed { .. })
    }
}

#[derive(Clone, Debug)]
struct BucketState {
    available: f64,
    last_refill: Instant,
}

/// Continuous-refill token-bucket rate limiter.
pub struct TokenBucketRateLimiter {
    capacity: f64,
    refill_per_sec: f64,
    state: Mutex<BucketState>,
}

impl TokenBucketRateLimiter {
    pub fn new(capacity: u32, refill_per_sec: f64) -> Self {
        let cap = f64::from(capacity.max(1));
        let rate = if refill_per_sec.is_finite() && refill_per_sec > 0.0 {
            refill_per_sec
        } else {
            1.0
        };
        Self {
            capacity: cap,
            refill_per_sec: rate,
            state: Mutex::new(BucketState {
                available: cap,
                last_refill: Instant::now(),
            }),
        }
    }

    pub fn try_acquire(&self, tokens: u32) -> RateLimitDecision {
        self.try_acquire_at(tokens, Instant::now())
    }

    pub fn try_acquire_at(&self, tokens: u32, now: Instant) -> RateLimitDecision {
        let needed = f64::from(tokens.max(1));
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let elapsed = now
            .saturating_duration_since(guard.last_refill)
            .as_secs_f64();
        if elapsed > 0.0 {
            guard.available = (guard.available + elapsed * self.refill_per_sec).min(self.capacity);
            guard.last_refill = now;
        }
        if guard.available >= needed {
            guard.available -= needed;
            RateLimitDecision::Allowed {
                remaining_tokens: guard.available.floor() as u32,
            }
        } else {
            let deficit = (needed - guard.available).max(0.0);
            let wait_secs = (deficit / self.refill_per_sec).max(0.001);
            RateLimitDecision::Throttled {
                retry_after: Duration::from_secs_f64(wait_secs),
            }
        }
    }
}

/// Memory-bounded per-key token-bucket rate limiter (e.g. per IP, tenant, or API key).
pub struct KeyedRateLimiter {
    capacity: f64,
    refill_per_sec: f64,
    max_keys: usize,
    buckets: Mutex<(HashMap<String, BucketState>, VecDeque<String>)>,
}

impl KeyedRateLimiter {
    pub fn new(capacity: u32, refill_per_sec: f64, max_keys: usize) -> Self {
        Self {
            capacity: f64::from(capacity.max(1)),
            refill_per_sec: if refill_per_sec.is_finite() && refill_per_sec > 0.0 {
                refill_per_sec
            } else {
                1.0
            },
            max_keys: max_keys.max(16),
            buckets: Mutex::new((HashMap::new(), VecDeque::new())),
        }
    }

    pub fn check_key(&self, key: &str) -> RateLimitDecision {
        self.check_key_at(key, 1, Instant::now())
    }

    pub fn check_key_at(&self, key: &str, tokens: u32, now: Instant) -> RateLimitDecision {
        let needed = f64::from(tokens.max(1));
        let mut guard = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let (map, order) = &mut *guard;

        if !map.contains_key(key) {
            while map.len() >= self.max_keys {
                if let Some(evicted) = order.pop_front() {
                    map.remove(&evicted);
                } else {
                    break;
                }
            }
            order.push_back(key.to_owned());
            map.insert(
                key.to_owned(),
                BucketState {
                    available: self.capacity,
                    last_refill: now,
                },
            );
        }

        let bucket = map.get_mut(key).expect("bucket just inserted");
        let elapsed = now
            .saturating_duration_since(bucket.last_refill)
            .as_secs_f64();
        if elapsed > 0.0 {
            bucket.available =
                (bucket.available + elapsed * self.refill_per_sec).min(self.capacity);
            bucket.last_refill = now;
        }
        if bucket.available >= needed {
            bucket.available -= needed;
            RateLimitDecision::Allowed {
                remaining_tokens: bucket.available.floor() as u32,
            }
        } else {
            let deficit = (needed - bucket.available).max(0.0);
            RateLimitDecision::Throttled {
                retry_after: Duration::from_secs_f64((deficit / self.refill_per_sec).max(0.001)),
            }
        }
    }

    pub fn tracked_keys(&self) -> usize {
        self.buckets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .len()
    }
}

// ============================================================================
// 3. Lock-Free Bulkhead Concurrency Isolator
// ============================================================================

/// Telemetry snapshot of a [`Bulkhead`] isolator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkheadSnapshot {
    pub max_concurrent: usize,
    pub active: usize,
    pub peak_active: usize,
    pub accepted: u64,
    pub rejected: u64,
}

/// Lock-free concurrency isolator preventing slow downstream calls from exhausting threads.
pub struct Bulkhead {
    name: String,
    max_concurrent: usize,
    active: CachePadded<AtomicUsize>,
    peak_active: CachePadded<AtomicUsize>,
    accepted: CachePadded<AtomicU64>,
    rejected: CachePadded<AtomicU64>,
}

impl Bulkhead {
    pub fn new(name: impl Into<String>, max_concurrent: usize) -> Self {
        Self {
            name: name.into(),
            max_concurrent: max_concurrent.max(1),
            active: CachePadded::new(AtomicUsize::new(0)),
            peak_active: CachePadded::new(AtomicUsize::new(0)),
            accepted: CachePadded::new(AtomicU64::new(0)),
            rejected: CachePadded::new(AtomicU64::new(0)),
        }
    }

    pub fn try_acquire(&self) -> Result<BulkheadPermit<'_>, DomainError> {
        loop {
            let current = self.active.load(Ordering::Acquire);
            if current >= self.max_concurrent {
                self.rejected.fetch_add(1, Ordering::AcqRel);
                return Err(DomainError::infrastructure(
                    "resilience.bulkhead_full",
                    format!(
                        "bulkhead `{}` saturated ({}/{})",
                        self.name, current, self.max_concurrent
                    ),
                ));
            }
            if self
                .active
                .compare_exchange_weak(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let new_active = current + 1;
                self.accepted.fetch_add(1, Ordering::AcqRel);
                self.peak_active.fetch_max(new_active, Ordering::AcqRel);
                return Ok(BulkheadPermit { bulkhead: self });
            }
        }
    }

    pub fn snapshot(&self) -> BulkheadSnapshot {
        BulkheadSnapshot {
            max_concurrent: self.max_concurrent,
            active: self.active.load(Ordering::Acquire),
            peak_active: self.peak_active.load(Ordering::Acquire),
            accepted: self.accepted.load(Ordering::Acquire),
            rejected: self.rejected.load(Ordering::Acquire),
        }
    }
}

/// RAII concurrency permit released automatically when dropped.
pub struct BulkheadPermit<'a> {
    bulkhead: &'a Bulkhead,
}

impl Drop for BulkheadPermit<'_> {
    fn drop(&mut self) {
        self.bulkhead.active.fetch_sub(1, Ordering::AcqRel);
    }
}

// ============================================================================
// 4. Deterministic Exponential Backoff with Equal Jitter
// ============================================================================

/// Exponential retry schedule with deterministic equal jitter (`std`-only).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackoffPolicy {
    pub initial: Duration,
    pub max_delay: Duration,
    pub multiplier: f64,
    pub max_attempts: u32,
}

impl Default for BackoffPolicy {
    fn default() -> Self {
        Self {
            initial: Duration::from_millis(50),
            max_delay: Duration::from_secs(5),
            multiplier: 2.0,
            max_attempts: 4,
        }
    }
}

impl BackoffPolicy {
    /// Returns the delay before retry `attempt` (`1`-indexed), or `None` when
    /// `attempt >= max_attempts`. Mixes `seed` for deterministic equal jitter `[0.5, 1.0]`.
    pub fn delay_for_attempt(&self, attempt: u32, seed: u64) -> Option<Duration> {
        if attempt == 0 || attempt >= self.max_attempts {
            return None;
        }
        let exp = self
            .multiplier
            .max(1.0)
            .powi(i32::try_from(attempt - 1).unwrap_or(16));
        let raw_secs = (self.initial.as_secs_f64() * exp).min(self.max_delay.as_secs_f64());

        // SplitMix64 mixing step for reproducible zero-crate equal jitter in [0.5, 1.0].
        let mut z = seed.wrapping_add(u64::from(attempt).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let unit = (z >> 11) as f64 / ((1u64 << 53) as f64);
        let jittered = raw_secs * (0.5 + 0.5 * unit);
        Some(Duration::from_secs_f64(jittered))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_breaker_transitions_closed_open_half_open_closed() {
        let cb = CircuitBreaker::new(
            "oracle-primary",
            CircuitBreakerConfig {
                failure_threshold: 2,
                half_open_success_threshold: 2,
                open_cooldown: Duration::from_secs(10),
            },
        );
        let t0 = Instant::now();

        assert!(cb.call_at(t0, || Err::<(), &str>("ora-12541")).is_err());
        assert_eq!(cb.snapshot().state, CircuitState::Closed);

        assert!(cb.call_at(t0, || Err::<(), &str>("ora-12541")).is_err());
        assert_eq!(cb.snapshot().state, CircuitState::Open);

        // Fast-rejected while cooldown is active.
        let rejected = cb.call_at(t0 + Duration::from_secs(3), || Ok::<_, &str>(1));
        assert!(matches!(rejected, Err(CircuitBreakerError::Open { .. })));
        assert_eq!(cb.snapshot().calls_rejected, 1);

        // Cooldown elapsed -> HalfOpen probe succeeds twice -> Closed!
        let t_recover = t0 + Duration::from_secs(11);
        assert_eq!(cb.call_at(t_recover, || Ok::<_, &str>(10)), Ok(10));
        assert_eq!(cb.snapshot().state, CircuitState::HalfOpen);
        assert_eq!(cb.call_at(t_recover, || Ok::<_, &str>(20)), Ok(20));
        assert_eq!(cb.snapshot().state, CircuitState::Closed);
    }

    #[test]
    fn token_bucket_and_keyed_rate_limiter_bound_bursts_and_memory() {
        let t0 = Instant::now();
        let limiter = TokenBucketRateLimiter::new(3, 2.0);
        assert!(limiter.try_acquire_at(2, t0).is_allowed());
        assert!(
            limiter.try_acquire_at(2, t0)
                == RateLimitDecision::Throttled {
                    retry_after: Duration::from_millis(500)
                }
        );
        assert!(limiter
            .try_acquire_at(2, t0 + Duration::from_millis(600))
            .is_allowed());

        let keyed = KeyedRateLimiter::new(2, 1.0, 16);
        for i in 0..40 {
            let _ = keyed.check_key_at(&format!("10.0.0.{i}"), 1, t0);
        }
        assert_eq!(keyed.tracked_keys(), 16, "eviction bounds memory");
    }

    #[test]
    fn bulkhead_enforces_max_concurrency_and_releases_on_drop() {
        let bh = Bulkhead::new("mssql-reports", 2);
        let p1 = bh.try_acquire().expect("permit 1");
        let p2 = bh.try_acquire().expect("permit 2");
        assert!(bh.try_acquire().is_err(), "third permit must be rejected");
        drop(p1);
        let _p3 = bh.try_acquire().expect("permit freed after drop");
        drop(p2);
        let snap = bh.snapshot();
        assert_eq!(snap.peak_active, 2);
        assert_eq!(snap.accepted, 3);
        assert_eq!(snap.rejected, 1);
    }

    #[test]
    fn backoff_policy_bounds_delays_and_stops_at_max_attempts() {
        let policy = BackoffPolicy {
            initial: Duration::from_millis(100),
            max_delay: Duration::from_millis(500),
            multiplier: 2.0,
            max_attempts: 4,
        };
        let d1 = policy.delay_for_attempt(1, 7).expect("attempt 1");
        let d3 = policy.delay_for_attempt(3, 7).expect("attempt 3");
        assert!(d1 >= Duration::from_millis(50) && d1 <= Duration::from_millis(100));
        assert!(d3 >= Duration::from_millis(200) && d3 <= Duration::from_millis(500));
        assert!(policy.delay_for_attempt(4, 7).is_none());
    }
}
