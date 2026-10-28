//! Named caches with time-to-live, capacity limits, and statistics.
//!
//! This is Linda's counterpart of Spring's cache abstraction: an application
//! asks the [`CacheManager`] for a named cache, and a cache answers the two
//! questions that matter — "is there a fresh value for this key?" and "remember
//! this value for a while". Nothing here is bound to a web framework, so a cache
//! can front a database query, an HTTP call, or a rendered page:
//!
//! ```no_run
//! use linda_core::cache::{CacheManager, CacheOptions};
//! use std::time::Duration;
//!
//! let manager = CacheManager::new();
//! let pets = manager.cache::<Vec<String>>("pets").expect("cache");
//! // The closure runs only on a miss; a hit returns the stored clone.
//! let listing = pets.get_or_insert_with("all", || load_pets());
//! # fn load_pets() -> Vec<String> { Vec::new() }
//! ```
//!
//! A cache with `max_entries` evicts the entry used least recently, and one with
//! a `ttl` treats older entries as missing — the expired entry is dropped and
//! counted when it is found, and [`Cache::purge_expired`] drops them eagerly for
//! a scheduled sweep. [`Cache::statistics`] keeps hits, misses, inserts,
//! evictions, expirations, and removals, which is what `/actuator/caches`
//! publishes.
//!
//! The module depends on nothing but `std`: a single mutex guards the entries of
//! each cache, and the counters are atomics, so reading statistics never blocks
//! a lookup.

use crate::{ConfigurationProperties, ConfigurationPropertiesError, Environment};
use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

/// How a cache is built.
///
/// Both limits are optional: without `ttl` an entry stays fresh until it is
/// replaced or removed, and without `max_entries` the cache grows while keys are
/// added. The default is therefore "unbounded and never stale", which is right
/// for small fixed data sets and wrong for anything fed by user input, so a cache
/// that grows from requests should set both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheOptions {
    ttl: Option<Duration>,
    max_entries: Option<usize>,
    /// `Some(true)` makes misses compute one at a time per key. `None` and
    /// `Some(false)` are the same thing at runtime; the option is spelled as an
    /// `Option` so a per-name table can inherit the global setting.
    sync: Option<bool>,
}

impl CacheOptions {
    /// Options with no limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets how long an entry stays fresh, counted from the moment it was stored.
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.ttl = Some(ttl);
        self
    }

    /// Sets the number of entries the cache holds before evicting.
    ///
    /// A capacity of zero makes every insert evict something, so the cache never
    /// stores a value: it is a legal way of disabling a cache without changing
    /// the call sites.
    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = Some(max_entries);
        self
    }

    /// Makes misses of the same key compute one at a time.
    ///
    /// Without it a burst of callers that all miss computes the value once per
    /// caller — the cache never hands back a wrong value, but a cold key under
    /// load is computed as many times as it is asked for. With it the first
    /// caller computes while the others wait for that same key, and then find the
    /// fresh entry and count a hit. Spring's `@Cacheable(sync = true)`.
    pub fn with_sync(mut self, sync: bool) -> Self {
        self.sync = Some(sync);
        self
    }

    /// Time an entry stays fresh, when one was set.
    pub fn ttl(&self) -> Option<Duration> {
        self.ttl
    }

    /// Entry count the cache keeps, when a limit was set.
    pub fn max_entries(&self) -> Option<usize> {
        self.max_entries
    }

    /// Whether concurrent misses of one key wait for a single computation.
    pub fn sync(&self) -> bool {
        self.sync.unwrap_or(false)
    }

    /// Whether an entry stored at `stored_at` is stale by `now`.
    fn is_expired(&self, stored_at: Instant, now: Instant) -> bool {
        match self.ttl {
            Some(ttl) => now.duration_since(stored_at) >= ttl,
            None => false,
        }
    }
}

/// Counters a cache keeps since it was created.
///
/// `hits + misses` is the number of lookups, so `hit_ratio` is what tells whether
/// the cache is earning its memory. `puts` counts stored values — including the
/// ones [`Cache::get_or_insert_with`] computed — and `expirations` counts entries
/// dropped because their time-to-live had passed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStatistics {
    /// Lookups answered with a fresh value.
    pub hits: u64,
    /// Lookups answered with nothing, expired entries included.
    pub misses: u64,
    /// Values stored, by [`Cache::put`] or a computation.
    pub puts: u64,
    /// Entries dropped to respect `max_entries`.
    pub evictions: u64,
    /// Entries dropped because their time-to-live had passed.
    pub expirations: u64,
    /// Entries dropped by [`Cache::remove`].
    pub removals: u64,
    /// Times the whole cache was emptied by [`Cache::clear`].
    pub clears: u64,
}

impl CacheStatistics {
    /// Lookups answered either way.
    pub fn requests(&self) -> u64 {
        self.hits.saturating_add(self.misses)
    }

    /// Share of lookups answered with a value, or `None` before the first one.
    pub fn hit_ratio(&self) -> Option<f64> {
        let requests = self.requests();
        if requests == 0 {
            None
        } else {
            Some(self.hits as f64 / requests as f64)
        }
    }
}

/// One value with the bookkeeping a cache needs.
#[derive(Debug)]
struct Entry<V> {
    value: V,
    stored_at: Instant,
    /// Sequence number of the last hit, used to find the coldest entry.
    last_used: u64,
}

/// Counters kept behind atomics so reading them never waits for the entries.
#[derive(Debug, Default)]
struct Counters {
    hits: AtomicU64,
    misses: AtomicU64,
    puts: AtomicU64,
    evictions: AtomicU64,
    expirations: AtomicU64,
    removals: AtomicU64,
    clears: AtomicU64,
}

impl Counters {
    fn snapshot(&self) -> CacheStatistics {
        CacheStatistics {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            puts: self.puts.load(Ordering::Relaxed),
            evictions: self.evictions.load(Ordering::Relaxed),
            expirations: self.expirations.load(Ordering::Relaxed),
            removals: self.removals.load(Ordering::Relaxed),
            clears: self.clears.load(Ordering::Relaxed),
        }
    }
}

/// The two halves of one key's gate, one per flavour of caller.
///
/// A synchronous caller blocks on [`KeyGate::blocking`]; an asynchronous one
/// takes [`KeyGate::computing`] and parks its task until the holder releases.
/// Each half serializes its own callers: a cache driven through one API gets
/// single-flight, a cache driven through both may compute a key twice — the
/// alternative would be blocking a thread on a task, which is how deadlocks are
/// born.
#[derive(Default)]
struct KeyGate {
    blocking: Mutex<()>,
    computing: Mutex<GateWaiters>,
}

/// Who is computing a key, and which tasks are waiting for the result.
#[derive(Default)]
struct GateWaiters {
    computing: bool,
    waiters: Vec<Waker>,
}

/// What a caller gets when it asks for its turn at a key.
enum KeyTurn<'a, V>
where
    V: Clone + Send + Sync + 'static,
{
    /// Nobody is computing the key: this caller owns it until the guard drops.
    Computing(ComputingGuard<'a, V>),
    /// Someone else is computing it; await this, then look again.
    Waiting(Notified),
}

/// Frees a key when the computation ends, however it ends.
///
/// A guard rather than a plain flag because the computation can be cancelled:
/// `axum` drops a handler future when the client hangs up, and a key left marked
/// as computing would park every later caller forever. Dropping the guard — on
/// success, on an error, on a panic, or on cancellation — frees the key and wakes
/// whoever waited for it, and one of them takes over.
struct ComputingGuard<'a, V>
where
    V: Clone + Send + Sync + 'static,
{
    cache: &'a Cache<V>,
    key: String,
    gate: Option<Arc<KeyGate>>,
}

impl<V> Drop for ComputingGuard<'_, V>
where
    V: Clone + Send + Sync + 'static,
{
    fn drop(&mut self) {
        if let Some(gate) = self.gate.take() {
            // Released before pruning: the count must not include this clone.
            release_async_gate(&gate);
            drop(gate);
            self.cache.prune_gate(&self.key);
        }
    }
}

/// Waits until the key a task asked for is free again.
struct Notified {
    gate: Arc<KeyGate>,
}

impl Future for Notified {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        let mut state = self
            .gate
            .computing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !state.computing {
            return Poll::Ready(());
        }
        // Registered under the same lock the release takes, so a wake-up cannot
        // slip between the check and the registration.
        state.waiters.push(context.waker().clone());
        Poll::Pending
    }
}

/// Marks a key free and wakes everyone waiting for it.
fn release_async_gate(gate: &KeyGate) {
    let waiters = {
        let mut state = gate
            .computing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.computing = false;
        std::mem::take(&mut state.waiters)
    };
    // Woken outside the lock: a waker can run the task immediately, and that task
    // now wants to lock this same gate.
    for waker in waiters {
        waker.wake();
    }
}

/// A named cache of `V` values keyed by string.
///
/// Every method takes `&self`: the cache is shared, not cloned, so a
/// [`CacheManager`] hands out one `Arc<Cache<V>>` per name. A poisoned mutex is
/// recovered from rather than propagated, because a panic elsewhere must not
/// turn a lookup into a second panic.
pub struct Cache<V> {
    name: String,
    options: CacheOptions,
    entries: Mutex<HashMap<String, Entry<V>>>,
    /// One gate per key currently being computed, used only when `sync` is on.
    /// Entries are removed as soon as nobody waits on them, so the map does not
    /// grow with the key space.
    gates: Mutex<HashMap<String, Arc<KeyGate>>>,
    /// Monotonic counter stamping each use, so the coldest entry is findable.
    /// Wraps only after 2^64 operations; not reset for the lifetime of the cache.
    sequence: AtomicU64,
    counters: Counters,
}

impl<V> fmt::Debug for Cache<V>
where
    V: Clone + Send + Sync + 'static,
{
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Cache")
            .field("name", &self.name)
            .field("options", &self.options)
            .field("entries", &self.len())
            .field("statistics", &self.statistics())
            .finish()
    }
}

impl<V> Cache<V>
where
    V: Clone + Send + Sync + 'static,
{
    /// Creates a cache with `name` and `options`.
    pub fn new(name: impl Into<String>, options: CacheOptions) -> Self {
        Self {
            name: name.into(),
            options,
            entries: Mutex::new(HashMap::new()),
            gates: Mutex::new(HashMap::new()),
            sequence: AtomicU64::new(0),
            counters: Counters::default(),
        }
    }

    /// Name the cache was registered under.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Options the cache was created with.
    pub fn options(&self) -> CacheOptions {
        self.options
    }

    /// The value stored for `key`, when it exists and is still fresh.
    ///
    /// An expired entry counts as a miss and is dropped on the spot, so a stale
    /// value is never handed out, not even once.
    pub fn get(&self, key: &str) -> Option<V> {
        let now = Instant::now();
        let mut entries = self.entries();
        let Some(entry) = entries.get(key) else {
            self.counters.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        if self.options.is_expired(entry.stored_at, now) {
            entries.remove(key);
            self.counters.expirations.fetch_add(1, Ordering::Relaxed);
            self.counters.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let stamp = self.next_sequence();
        let value = {
            let entry = entries.get_mut(key).expect("the entry was just seen");
            entry.last_used = stamp;
            entry.value.clone()
        };
        self.counters.hits.fetch_add(1, Ordering::Relaxed);
        Some(value)
    }

    /// The fresh value for `key`, computing and storing it on a miss.
    ///
    /// This is the shape a cached query takes: the closure runs only when there
    /// is nothing fresh to return.
    pub fn get_or_insert_with(&self, key: impl Into<String>, compute: impl FnOnce() -> V) -> V {
        let key = key.into();
        if !self.options.sync() {
            return self.get_or_compute(&key, compute);
        }
        // `sync` mode: hold this key's gate across the miss, so the waiters wake
        // up to a fresh entry and count a hit instead of computing it again.
        let value = {
            let gate = self.key_gate(&key);
            let _blocking = gate
                .blocking
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            // Re-checked inside the gate: the previous holder may have filled it.
            self.get_or_compute(&key, compute)
        };
        // Outside the block the local clone is gone, so the gate can go too.
        self.prune_gate(&key);
        value
    }

    /// The awaited counterpart of [`Cache::get_or_insert_with`].
    ///
    /// The computation is a future, which is what a web handler usually has — a
    /// database query, another service — and `sync` covers it exactly like the
    /// blocking path: the first caller awaits its computation while the others
    /// park on that same key, and then find the fresh entry and count a hit.
    ///
    /// Cancellation is safe: dropping this future at any point frees the key, and
    /// the next caller computes it. A computation that fails is not cached — see
    /// [`Cache::get_or_try_insert_with_async`].
    pub async fn get_or_insert_with_async<F, Fut>(&self, key: impl Into<String>, compute: F) -> V
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = V>,
    {
        match self
            .get_or_try_insert_with_async(key, || async {
                Ok::<V, std::convert::Infallible>(compute().await)
            })
            .await
        {
            Ok(value) => value,
            // `Infallible` has no value to build, so this arm cannot run.
            Err(never) => match never {},
        }
    }

    /// [`Cache::get_or_insert_with_async`] for a computation that can fail.
    ///
    /// Only a success is stored: a failure releases the key without caching
    /// anything, so the next caller tries again instead of inheriting someone
    /// else's error.
    pub async fn get_or_try_insert_with_async<F, Fut, E>(
        &self,
        key: impl Into<String>,
        compute: F,
    ) -> Result<V, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, E>>,
    {
        let key = key.into();
        if !self.options.sync() {
            if let Some(value) = self.get(&key) {
                return Ok(value);
            }
            let value = compute().await?;
            self.put(key, value.clone());
            return Ok(value);
        }
        loop {
            match self.take_turn(&key) {
                // The key is free, so look first: plenty of turns end in a hit
                // left by the previous holder.
                KeyTurn::Computing(guard) => {
                    if let Some(value) = self.get(&key) {
                        return Ok(value);
                    }
                    // `?` here frees the key on the way out: the guard's drop
                    // releases it, and nothing is cached.
                    let value = compute().await?;
                    self.put(key.clone(), value.clone());
                    drop(guard);
                    return Ok(value);
                }
                // Someone is computing it: park the task, then look again.
                KeyTurn::Waiting(notified) => notified.await,
            }
        }
    }

    /// One lookup, then one computation on a miss; the ungated body of
    /// [`Cache::get_or_insert_with`].
    fn get_or_compute(&self, key: &str, compute: impl FnOnce() -> V) -> V {
        if let Some(value) = self.get(key) {
            return value;
        }
        let value = compute();
        self.put(key.to_owned(), value.clone());
        value
    }

    /// Takes this caller's turn at `key`: computing it, or waiting for its turn.
    fn take_turn<'a>(&'a self, key: &str) -> KeyTurn<'a, V> {
        let gate = self.key_gate(key);
        let free = {
            let mut state = gate
                .computing
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let free = !state.computing;
            if free {
                state.computing = true;
            }
            free
        };
        if free {
            return KeyTurn::Computing(ComputingGuard {
                cache: self,
                key: key.to_owned(),
                gate: Some(gate),
            });
        }
        KeyTurn::Waiting(Notified { gate })
    }

    /// The gate guarding one key's computation, created on first use.
    fn key_gate(&self, key: &str) -> Arc<KeyGate> {
        let mut gates = self
            .gates
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Arc::clone(gates.entry(key.to_owned()).or_default())
    }

    /// Drops a key's gate once nobody is computing or waiting on it.
    ///
    /// Called after the caller's own clone is gone, so a strong count of one
    /// means only the map still holds it: no waiter can miss the gate it was
    /// about to lock, and the map shrinks back as the keys stop being computed.
    fn prune_gate(&self, key: &str) {
        let mut gates = self
            .gates
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if gates
            .get(key)
            .is_some_and(|gate| Arc::strong_count(gate) == 1)
        {
            gates.remove(key);
        }
    }

    /// Stores `value` under `key`, replacing what was there.
    ///
    /// When the cache is full, the entry used least recently is dropped first.
    pub fn put(&self, key: impl Into<String>, value: V) {
        let key = key.into();
        let now = Instant::now();
        let stamp = self.next_sequence();
        let mut entries = self.entries();
        let fresh = !entries.contains_key(&key);
        if let Some(max_entries) = self.options.max_entries {
            if fresh {
                // A capacity of zero means "store nothing": evicting before an
                // empty insert would leave the value in place instead.
                if max_entries == 0 {
                    self.counters.puts.fetch_add(1, Ordering::Relaxed);
                    self.counters.evictions.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                if entries.len() >= max_entries {
                    self.evict_coldest(&mut entries, 1);
                }
            }
        }
        entries.insert(
            key,
            Entry {
                value,
                stored_at: now,
                last_used: stamp,
            },
        );
        self.counters.puts.fetch_add(1, Ordering::Relaxed);
    }

    /// Removes `key`, returning the value it held when it was there and fresh.
    pub fn remove(&self, key: &str) -> Option<V> {
        let now = Instant::now();
        let mut entries = self.entries();
        let entry = entries.remove(key)?;
        if self.options.is_expired(entry.stored_at, now) {
            self.counters.expirations.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        self.counters.removals.fetch_add(1, Ordering::Relaxed);
        Some(entry.value)
    }

    /// Whether a fresh value is stored for `key`, without counting a lookup.
    pub fn contains_key(&self, key: &str) -> bool {
        let now = Instant::now();
        self.entries()
            .get(key)
            .is_some_and(|entry| !self.options.is_expired(entry.stored_at, now))
    }

    /// Empties the cache, keeping the statistics.
    pub fn clear(&self) {
        self.entries().clear();
        self.counters.clears.fetch_add(1, Ordering::Relaxed);
    }

    /// Drops every entry whose time-to-live has passed, returning how many.
    ///
    /// [`Cache::get`] already drops what it touches; this is for a cache whose
    /// keys are looked up rarely, so memory does not wait for a lookup to
    /// reclaim it.
    pub fn purge_expired(&self) -> usize {
        if self.options.ttl.is_none() {
            return 0;
        }
        let now = Instant::now();
        let mut entries = self.entries();
        let stale = entries
            .iter()
            .filter(|(_, entry)| self.options.is_expired(entry.stored_at, now))
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        for key in &stale {
            entries.remove(key);
        }
        self.counters
            .expirations
            .fetch_add(stale.len() as u64, Ordering::Relaxed);
        stale.len()
    }

    /// Entries currently stored, expired ones included until they are found.
    pub fn len(&self) -> usize {
        self.entries().len()
    }

    /// Whether the cache holds no entry at all.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Stored keys, ordered, for diagnostics.
    pub fn keys(&self) -> Vec<String> {
        let mut keys = self.entries().keys().cloned().collect::<Vec<_>>();
        keys.sort();
        keys
    }

    /// Counters kept since the cache was created.
    pub fn statistics(&self) -> CacheStatistics {
        self.counters.snapshot()
    }

    /// Locks the entries, recovering from a poisoned mutex.
    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry<V>>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn next_sequence(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed)
    }

    /// Drops the `count` entries whose last use is the oldest.
    fn evict_coldest(&self, entries: &mut HashMap<String, Entry<V>>, count: usize) {
        let mut coldest = entries
            .iter()
            .map(|(key, entry)| (entry.last_used, key.clone()))
            .collect::<Vec<_>>();
        coldest.sort();
        for (_, key) in coldest.into_iter().take(count) {
            entries.remove(&key);
            self.counters.evictions.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// What a [`CacheManager`] can do with a cache whose value type it erased.
///
/// Implemented by [`Cache`] for every value type, so the manager can list,
/// describe and clear caches it cannot name the type of, and hand the typed
/// `Arc` back when the caller asks for it with the right type.
pub trait ErasedCache: Send + Sync {
    /// Name the cache was registered under.
    fn name(&self) -> &str;
    /// Rust type of the stored values, as `std::any::type_name` spells it.
    fn value_type(&self) -> &'static str;
    /// Entries currently stored.
    fn len(&self) -> usize;
    /// Whether the cache holds no entry at all.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Empties the cache.
    fn clear(&self);
    /// Drops the entries whose time-to-live has passed.
    fn purge_expired(&self) -> usize;
    /// Options the cache was created with.
    fn options(&self) -> CacheOptions;
    /// Counters kept since the cache was created.
    fn statistics(&self) -> CacheStatistics;
    /// The same cache as `Arc<dyn Any>`, so the manager can downcast it.
    fn as_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync>;
}

impl<V> ErasedCache for Cache<V>
where
    V: Clone + Send + Sync + 'static,
{
    fn name(&self) -> &str {
        Cache::name(self)
    }

    fn value_type(&self) -> &'static str {
        std::any::type_name::<V>()
    }

    fn len(&self) -> usize {
        Cache::len(self)
    }

    fn clear(&self) {
        Cache::clear(self)
    }

    fn purge_expired(&self) -> usize {
        Cache::purge_expired(self)
    }

    fn options(&self) -> CacheOptions {
        Cache::options(self)
    }

    fn statistics(&self) -> CacheStatistics {
        Cache::statistics(self)
    }

    fn as_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync> {
        self
    }
}

/// What went wrong while reading the cache configuration, or getting a cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheError {
    /// The name is taken by a cache holding another type.
    WrongType {
        /// Name of the cache that already exists.
        name: String,
        /// Type it was created with.
        existing: &'static str,
        /// Type this call asked for.
        requested: &'static str,
    },
    /// A `cache.*` property holds something the cache cannot use.
    InvalidConfiguration {
        /// Property that could not be read.
        key: String,
        /// Spelling found in the environment.
        value: String,
        /// What the property should have been.
        expected: &'static str,
    },
}

impl fmt::Display for CacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CacheError::WrongType {
                name,
                existing,
                requested,
            } => write!(
                formatter,
                "cache `{name}` already holds `{existing}`, so it cannot be opened as `{requested}`"
            ),
            CacheError::InvalidConfiguration {
                key,
                value,
                expected,
            } => write!(
                formatter,
                "cache property `{key}` must be {expected} but was `{value}`"
            ),
        }
    }
}

impl CacheError {
    /// Expresses the failure the way a configuration binding reports it.
    fn into_configuration_error(self) -> ConfigurationPropertiesError {
        match self {
            CacheError::InvalidConfiguration {
                key,
                value,
                expected,
            } => ConfigurationPropertiesError::InvalidValue {
                key,
                value,
                expected,
            },
            // Nothing else can come out of reading the environment; the arm keeps
            // the conversion total without a panic.
            CacheError::WrongType { name, .. } => ConfigurationPropertiesError::InvalidValue {
                key: name,
                value: String::new(),
                expected: "a cache name",
            },
        }
    }
}

impl std::error::Error for CacheError {}

/// Merges a per-name override over the options a cache would otherwise get.
///
/// Only the fields the override sets are taken from it, so a table can shorten
/// one cache's life without repeating the global capacity. A capacity of zero —
/// a cache that stores nothing — is sticky: a per-name limit cannot bring back
/// what `cache.enabled = false` turned off.
fn merge_cache_options(default: CacheOptions, named: CacheOptions) -> CacheOptions {
    CacheOptions {
        ttl: named.ttl().or(default.ttl()),
        max_entries: match default.max_entries() {
            Some(0) => Some(0),
            default_max => named.max_entries().or(default_max),
        },
        sync: named.sync.or(default.sync),
    }
}

/// The `[cache]` table: how the caches of an application are built.
///
/// Every key is optional, so an application that writes nothing gets caches that
/// never expire and grow while keys are added — the sensible default for a small
/// fixed data set, and the wrong one for anything fed by requests. Register the
/// struct to have `/actuator/configprops` show what is in use and
/// `/actuator/refresh` re-bind it:
///
/// ```no_run
/// # use linda_core::{ApplicationContext, CacheProperties};
/// # fn bind(context: &ApplicationContext) -> Result<(), Box<dyn std::error::Error>> {
/// let properties = context.register_configuration_properties::<CacheProperties>()?;
/// # let _ = properties.options();
/// # Ok(())
/// # }
/// ```
///
/// ```toml
/// [cache]
/// enabled = true
/// default-ttl = "30s"
/// max-entries = 32
/// sweep-interval = "1m"
///
/// [cache.names.pets]
/// ttl = "5s"
/// ```
///
/// `enabled = false` turns every cache created from the properties into one that
/// stores nothing (`max_entries = 0`), which disables caching without touching
/// call sites or the manager's shape: `/actuator/caches` still lists the caches
/// and their name and type, only the entries stay empty.
///
/// A `[cache.names.<name>]` table overrides what that one cache starts from
/// ([`CacheProperties::options_for`]), which is how a listing that goes stale
/// quickly gets a shorter life than the rest. `sweep-interval` is read here but
/// acted on by whoever can own a timer: `linda-autoconfigure` schedules the sweep
/// job, and an application that wires caches by hand does the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheProperties {
    enabled: bool,
    ttl: Option<Duration>,
    max_entries: Option<usize>,
    sync: Option<bool>,
    sweep_interval: Option<Duration>,
    names: BTreeMap<String, CacheOptions>,
}

impl Default for CacheProperties {
    fn default() -> Self {
        Self {
            enabled: true,
            ttl: None,
            max_entries: None,
            sync: None,
            sweep_interval: None,
            names: BTreeMap::new(),
        }
    }
}

impl CacheProperties {
    /// Property that turns caching on or off.
    pub const ENABLED_KEY: &'static str = "cache.enabled";
    /// Property that sets how long a new cache keeps an entry fresh.
    pub const TTL_KEY: &'static str = "cache.default-ttl";
    /// Property that caps how many entries a new cache holds.
    pub const MAX_ENTRIES_KEY: &'static str = "cache.max-entries";
    /// Property suggesting how often an application sweeps expired entries.
    pub const SWEEP_INTERVAL_KEY: &'static str = "cache.sweep-interval";
    /// Property that makes concurrent misses of one key compute once.
    pub const SYNC_KEY: &'static str = "cache.sync";
    /// Prefix of the per-cache overrides, `cache.names.<name>.<field>`.
    pub const NAMES_PREFIX: &'static str = "cache.names";

    /// Reads `cache.*` from `environment`, keeping the defaults for absent keys.
    ///
    /// Durations use the same spelling as everywhere else in Linda — `250ms`,
    /// `30s`, `2m`, `1h`, `1d`, or bare seconds — and a malformed value fails the
    /// startup instead of being ignored, because a cache with an unexpected
    /// lifetime is worse than one that refuses to start.
    pub fn from_environment(environment: &Environment) -> Result<Self, CacheError> {
        let mut properties = Self::default();
        if let Some(spelling) = environment.get(Self::ENABLED_KEY) {
            properties.enabled =
                crate::parse_boolean(Self::ENABLED_KEY, spelling).map_err(|_| {
                    CacheError::InvalidConfiguration {
                        key: Self::ENABLED_KEY.to_owned(),
                        value: spelling.to_owned(),
                        expected: "bool",
                    }
                })?;
        }
        if let Some(spelling) = environment.get(Self::TTL_KEY) {
            properties.ttl = Some(crate::parse_duration(spelling).map_err(|_| {
                CacheError::InvalidConfiguration {
                    key: Self::TTL_KEY.to_owned(),
                    value: spelling.to_owned(),
                    expected: "a duration like `30s`",
                }
            })?);
        }
        if let Some(spelling) = environment.get(Self::MAX_ENTRIES_KEY) {
            properties.max_entries = Some(spelling.trim().parse::<usize>().map_err(|_| {
                CacheError::InvalidConfiguration {
                    key: Self::MAX_ENTRIES_KEY.to_owned(),
                    value: spelling.to_owned(),
                    expected: "a whole number of entries",
                }
            })?);
        }
        if let Some(spelling) = environment.get(Self::SYNC_KEY) {
            properties.sync =
                Some(crate::parse_boolean(Self::SYNC_KEY, spelling).map_err(|_| {
                    CacheError::InvalidConfiguration {
                        key: Self::SYNC_KEY.to_owned(),
                        value: spelling.to_owned(),
                        expected: "bool",
                    }
                })?);
        }
        if let Some(spelling) = environment.get(Self::SWEEP_INTERVAL_KEY) {
            properties.sweep_interval = Some(crate::parse_duration(spelling).map_err(|_| {
                CacheError::InvalidConfiguration {
                    key: Self::SWEEP_INTERVAL_KEY.to_owned(),
                    value: spelling.to_owned(),
                    expected: "a duration like `1m`",
                }
            })?);
        }
        // `cache.names.<name>.ttl` and `cache.names.<name>.max-entries`, which a
        // `[cache.names.<name>]` table flattens into exactly that shape. An
        // unknown field fails the startup instead of being ignored, because a
        // misspelled key would otherwise look like a working override.
        let prefix = format!("{}.", Self::NAMES_PREFIX);
        for (key, spelling) in environment.properties() {
            let Some(rest) = key.strip_prefix(&prefix) else {
                continue;
            };
            let Some((name, field)) = rest.rsplit_once('.').filter(|(name, _)| !name.is_empty())
            else {
                return Err(CacheError::InvalidConfiguration {
                    key: key.clone(),
                    value: spelling.clone(),
                    expected: "a cache name followed by `ttl`, `max-entries`, or `sync`",
                });
            };
            let options = properties.names.entry(name.to_owned()).or_default();
            match field {
                "ttl" => {
                    options.ttl = Some(crate::parse_duration(spelling).map_err(|_| {
                        CacheError::InvalidConfiguration {
                            key: key.clone(),
                            value: spelling.clone(),
                            expected: "a duration like `5s`",
                        }
                    })?)
                }
                "max-entries" => {
                    options.max_entries = Some(spelling.trim().parse::<usize>().map_err(|_| {
                        CacheError::InvalidConfiguration {
                            key: key.clone(),
                            value: spelling.clone(),
                            expected: "a whole number of entries",
                        }
                    })?)
                }
                "sync" => {
                    options.sync = Some(crate::parse_boolean(key, spelling).map_err(|_| {
                        CacheError::InvalidConfiguration {
                            key: key.clone(),
                            value: spelling.clone(),
                            expected: "bool",
                        }
                    })?)
                }
                _ => {
                    return Err(CacheError::InvalidConfiguration {
                        key: key.clone(),
                        value: spelling.clone(),
                        expected: "`ttl`, `max-entries`, or `sync`",
                    })
                }
            }
        }
        Ok(properties)
    }

    /// Whether caching is enabled; `true` unless turned off.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Time a new cache keeps an entry fresh, when one was configured.
    pub fn ttl(&self) -> Option<Duration> {
        self.ttl
    }

    /// Entry limit of a new cache, when one was configured.
    pub fn max_entries(&self) -> Option<usize> {
        self.max_entries
    }

    /// How often an application should sweep expired entries, when configured.
    pub fn sweep_interval(&self) -> Option<Duration> {
        self.sweep_interval
    }

    /// Options a manager starts from, with `enabled = false` meaning "store
    /// nothing" rather than "no manager": the caches stay visible, they only
    /// stop holding values.
    pub fn options(&self) -> CacheOptions {
        if self.enabled {
            CacheOptions {
                ttl: self.ttl,
                max_entries: self.max_entries,
                sync: self.sync,
            }
        } else {
            CacheOptions {
                ttl: self.ttl,
                max_entries: Some(0),
                sync: self.sync,
            }
        }
    }

    /// Whether concurrent misses of one key wait for a single computation.
    pub fn sync(&self) -> bool {
        self.sync.unwrap_or(false)
    }

    /// The overrides declared per cache name, in name order.
    ///
    /// Entries carry only what the table set, so a caller can see which cache was
    /// mentioned without comparing against the defaults.
    pub fn named_options(&self) -> &BTreeMap<String, CacheOptions> {
        &self.names
    }

    /// Options the cache called `name` starts from, defaults included.
    ///
    /// A name with a `[cache.names.<name>]` table inherits every field it does
    /// not set, and `enabled = false` still wins: the cache stores nothing even
    /// if its table asks for a capacity.
    pub fn options_for(&self, name: &str) -> CacheOptions {
        match self.names.get(name) {
            Some(named) => merge_cache_options(self.options(), *named),
            None => self.options(),
        }
    }
}

impl ConfigurationProperties for CacheProperties {
    const PREFIX: &'static str = "cache";

    fn bind_at(
        environment: &Environment,
        _prefix: &str,
    ) -> Result<Self, ConfigurationPropertiesError> {
        Self::from_environment(environment).map_err(CacheError::into_configuration_error)
    }
}

/// One cache as `/actuator/caches` reports it.
///
/// Plain data: the core does not know how the actuator serializes, and the
/// manager should not need an HTTP stack to be described.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheDescription {
    /// Name the cache was registered under.
    pub name: String,
    /// Rust type of the stored values.
    pub value_type: &'static str,
    /// Entries currently stored.
    pub entries: usize,
    /// Time an entry stays fresh, when one was set.
    pub ttl: Option<Duration>,
    /// Entry limit, when one was set.
    pub max_entries: Option<usize>,
    /// Counters kept since the cache was created.
    pub statistics: CacheStatistics,
}

/// The caches of one application, keyed by name.
///
/// Caches are created on first use, the way Spring's `CacheManager` creates them
/// on demand, and the manager keeps the options a new cache starts from — so an
/// application can set the house rules once (`with_default_options`) and let a
/// repository ask for `cache::<Vec<Pet>>("pets")` wherever it needs one.
#[derive(Default)]
pub struct CacheManager {
    caches: Mutex<HashMap<String, Arc<dyn ErasedCache>>>,
    default_options: CacheOptions,
    named_options: BTreeMap<String, CacheOptions>,
}

impl fmt::Debug for CacheManager {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CacheManager")
            .field("caches", &self.names())
            .field("default_options", &self.default_options)
            .field("named_options", &self.named_options)
            .finish()
    }
}

impl CacheManager {
    /// A manager with no caches and no default limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the options a cache created from now on starts from.
    pub fn with_default_options(mut self, options: CacheOptions) -> Self {
        self.default_options = options;
        self
    }

    /// Options new caches start from.
    pub fn default_options(&self) -> CacheOptions {
        self.default_options
    }

    /// Sets the options one cache name starts from, over the defaults.
    ///
    /// Only the fields the options set are taken from them; the rest keeps coming
    /// from [`CacheManager::default_options`], so naming a capacity for one cache
    /// does not silently drop the global time-to-live.
    pub fn with_named_options(mut self, name: impl Into<String>, options: CacheOptions) -> Self {
        let merged = merge_cache_options(self.default_options, options);
        self.named_options.insert(name.into(), merged);
        self
    }

    /// A manager built from a `[cache]` table.
    ///
    /// Takes the house rules from [`CacheProperties::options`] and every
    /// `[cache.names.<name>]` override with them, which is what registers the
    /// default manager when an application declares the table and nothing else.
    pub fn from_properties(properties: &CacheProperties) -> Self {
        properties.named_options().iter().fold(
            Self::new().with_default_options(properties.options()),
            |manager, (name, options)| manager.with_named_options(name.clone(), *options),
        )
    }

    /// Options one cache name starts from, defaults included.
    pub fn options_for(&self, name: &str) -> CacheOptions {
        self.named_options
            .get(name)
            .copied()
            .unwrap_or(self.default_options)
    }

    /// The per-name options this manager starts caches with, in name order.
    pub fn named_options(&self) -> &BTreeMap<String, CacheOptions> {
        &self.named_options
    }

    /// The cache called `name`, creating it with `options` when it is new.
    ///
    /// When the name is already taken by a cache of another type the call fails
    /// instead of silently handing back the wrong cache; ask with the original
    /// type, or pick another name.
    pub fn cache_with_options<V>(
        &self,
        name: impl Into<String>,
        options: CacheOptions,
    ) -> Result<Arc<Cache<V>>, CacheError>
    where
        V: Clone + Send + Sync + 'static,
    {
        let name = name.into();
        let mut caches = self.caches();
        if let Some(existing) = caches.get(&name) {
            // Downcast on a clone so the error can still name the type the
            // existing cache holds, not the type this call asked for.
            match Arc::clone(existing).as_any().downcast::<Cache<V>>() {
                Ok(cache) => return Ok(cache),
                Err(_) => {
                    return Err(CacheError::WrongType {
                        name,
                        existing: existing.value_type(),
                        requested: std::any::type_name::<V>(),
                    })
                }
            }
        }
        let cache = Arc::new(Cache::new(name.clone(), options));
        caches.insert(name, Arc::clone(&cache) as Arc<dyn ErasedCache>);
        Ok(cache)
    }

    /// The cache called `name`, creating it with its options when new.
    ///
    /// A name given to [`CacheManager::with_named_options`] uses those; every
    /// other name uses the defaults.
    pub fn cache<V>(&self, name: impl Into<String>) -> Result<Arc<Cache<V>>, CacheError>
    where
        V: Clone + Send + Sync + 'static,
    {
        let name = name.into();
        let options = self.options_for(&name);
        self.cache_with_options(name, options)
    }

    /// The cache called `name`, when it exists and holds `V` values.
    pub fn get<V>(&self, name: &str) -> Option<Arc<Cache<V>>>
    where
        V: Clone + Send + Sync + 'static,
    {
        let cache = Arc::clone(self.caches().get(name)?);
        cache.as_any().downcast::<Cache<V>>().ok()
    }

    /// Forgets the cache called `name`, dropping it and its statistics.
    pub fn remove(&self, name: &str) -> bool {
        self.caches().remove(name).is_some()
    }

    /// Empties the cache called `name`, answering whether it existed.
    pub fn clear(&self, name: &str) -> bool {
        match self.caches().get(name) {
            Some(cache) => {
                cache.clear();
                true
            }
            None => false,
        }
    }

    /// Empties every cache.
    pub fn clear_all(&self) {
        for cache in self.caches().values() {
            cache.clear();
        }
    }

    /// Drops the expired entries of every cache, returning how many were dropped.
    pub fn purge_expired(&self) -> usize {
        self.caches()
            .values()
            .map(|cache| cache.purge_expired())
            .sum()
    }

    /// Registered names, ordered.
    pub fn names(&self) -> Vec<String> {
        let mut names = self.caches().keys().cloned().collect::<Vec<_>>();
        names.sort();
        names
    }

    /// How many caches are registered.
    pub fn len(&self) -> usize {
        self.caches().len()
    }

    /// Whether no cache is registered yet.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every cache with its options and counters, ordered by name.
    pub fn descriptions(&self) -> Vec<CacheDescription> {
        let caches = self.caches();
        let mut descriptions = caches
            .values()
            .map(|cache| CacheDescription {
                name: cache.name().to_owned(),
                value_type: cache.value_type(),
                entries: cache.len(),
                ttl: cache.options().ttl(),
                max_entries: cache.options().max_entries(),
                statistics: cache.statistics(),
            })
            .collect::<Vec<_>>();
        descriptions.sort_by(|left, right| left.name.cmp(&right.name));
        descriptions
    }

    fn caches(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<dyn ErasedCache>>> {
        self.caches
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvironmentBuilder;

    #[test]
    fn stores_and_returns_values_counting_every_lookup() {
        let cache = Cache::<String>::new("pets", CacheOptions::new());

        assert_eq!(cache.get("all"), None);
        cache.put("all", "luna, michi".to_owned());
        assert_eq!(cache.get("all").as_deref(), Some("luna, michi"));
        assert_eq!(cache.len(), 1);
        assert!(cache.contains_key("all"));
        assert_eq!(cache.keys(), vec!["all".to_owned()]);

        let statistics = cache.statistics();
        assert_eq!(statistics.hits, 1);
        assert_eq!(statistics.misses, 1);
        assert_eq!(statistics.puts, 1);
        assert_eq!(statistics.requests(), 2);
        assert_eq!(statistics.hit_ratio(), Some(0.5));
    }

    #[test]
    fn a_missing_value_is_computed_once_and_reused() {
        let cache = Cache::<u32>::new("counters", CacheOptions::new());
        let computed = std::sync::atomic::AtomicU32::new(0);

        let first =
            cache.get_or_insert_with("visits", || computed.fetch_add(1, Ordering::SeqCst) + 1);
        let second =
            cache.get_or_insert_with("visits", || computed.fetch_add(1, Ordering::SeqCst) + 1);

        assert_eq!(first, 1);
        assert_eq!(second, 1, "the closure must not run twice");
        assert_eq!(computed.load(Ordering::SeqCst), 1);
        assert_eq!(cache.statistics().misses, 1);
        assert_eq!(cache.statistics().hits, 1);
    }

    #[test]
    fn an_expired_entry_is_stale_but_still_counted_in_the_size() {
        // A zero time-to-live is the only value that expires deterministically
        // without waiting on a clock.
        let cache = Cache::<String>::new("short", CacheOptions::new().with_ttl(Duration::ZERO));
        cache.put("key", "value".to_owned());

        assert_eq!(cache.len(), 1, "the entry is stored");
        assert_eq!(cache.get("key"), None, "but never handed out");
        assert_eq!(cache.len(), 0, "and the lookup drops it");
        assert_eq!(cache.statistics().expirations, 1);
        assert_eq!(cache.statistics().misses, 1);
        assert_eq!(cache.statistics().hits, 0);
    }

    #[test]
    fn purge_drops_every_expired_entry_at_once() {
        let cache = Cache::<u32>::new("short", CacheOptions::new().with_ttl(Duration::ZERO));
        cache.put("a", 1);
        cache.put("b", 2);

        assert_eq!(cache.purge_expired(), 2);
        assert!(cache.is_empty());
        assert_eq!(cache.statistics().expirations, 2);
        // A cache without a time-to-live has nothing to purge.
        let forever = Cache::<u32>::new("forever", CacheOptions::new());
        forever.put("a", 1);
        assert_eq!(forever.purge_expired(), 0);
        assert_eq!(forever.len(), 1);
    }

    #[test]
    fn a_full_cache_evicts_the_entry_used_least_recently() {
        let cache = Cache::<u32>::new("small", CacheOptions::new().with_max_entries(2));
        cache.put("first", 1);
        cache.put("second", 2);
        // Touching `first` makes `second` the coldest.
        assert_eq!(cache.get("first"), Some(1));

        cache.put("third", 3);

        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get("second"), None, "the coldest entry went first");
        assert_eq!(cache.get("first"), Some(1));
        assert_eq!(cache.get("third"), Some(3));
        assert_eq!(cache.statistics().evictions, 1);
    }

    #[test]
    fn replacing_a_key_does_not_evict_another_one() {
        let cache = Cache::<u32>::new("small", CacheOptions::new().with_max_entries(1));
        cache.put("key", 1);
        cache.put("key", 2);

        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get("key"), Some(2));
        assert_eq!(cache.statistics().evictions, 0);
        assert_eq!(cache.statistics().puts, 2);
    }

    #[test]
    fn a_zero_capacity_cache_never_keeps_a_value() {
        let cache = Cache::<u32>::new("off", CacheOptions::new().with_max_entries(0));
        cache.put("key", 1);

        assert!(cache.is_empty());
        assert_eq!(cache.get("key"), None);
        assert_eq!(cache.statistics().evictions, 1);
    }

    #[test]
    fn remove_clear_and_contains_agree_with_the_size() {
        let cache = Cache::<u32>::new("values", CacheOptions::new());
        cache.put("a", 1);
        cache.put("b", 2);

        assert_eq!(cache.remove("a"), Some(1));
        assert_eq!(cache.remove("a"), None);
        assert_eq!(cache.statistics().removals, 1);
        assert!(!cache.contains_key("a"));
        assert_eq!(cache.len(), 1);

        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.statistics().clears, 1);
        // Counters survive a clear: they are history, not state.
        assert_eq!(cache.statistics().puts, 2);
    }

    #[test]
    fn removing_an_expired_entry_reports_nothing() {
        let cache = Cache::<u32>::new("short", CacheOptions::new().with_ttl(Duration::ZERO));
        cache.put("key", 1);

        assert_eq!(cache.remove("key"), None);
        assert_eq!(cache.statistics().expirations, 1);
        assert_eq!(cache.statistics().removals, 0);
    }

    #[test]
    fn a_manager_creates_caches_on_demand_with_its_default_options() {
        let manager = CacheManager::new().with_default_options(
            CacheOptions::new()
                .with_ttl(Duration::from_secs(30))
                .with_max_entries(10),
        );

        let pets = manager.cache::<Vec<String>>("pets").expect("create");
        pets.put("all", vec!["luna".to_owned()]);
        // The same cache comes back for the same name and type.
        let again = manager.cache::<Vec<String>>("pets").expect("reuse");
        assert_eq!(again.get("all"), Some(vec!["luna".to_owned()]));
        // The manager and both handles point at one cache, not three caches.
        assert_eq!(Arc::strong_count(&pets), 3);

        assert_eq!(manager.names(), vec!["pets".to_owned()]);
        assert_eq!(manager.len(), 1);
        assert!(!manager.is_empty());
        let options = manager.cache::<u32>("counters").expect("create").options();
        assert_eq!(options.ttl(), Some(Duration::from_secs(30)));
        assert_eq!(options.max_entries(), Some(10));
        assert_eq!(manager.default_options().max_entries(), Some(10));
    }

    #[test]
    fn a_name_bound_to_another_type_is_refused() {
        let manager = CacheManager::new();
        manager.cache::<String>("shared").expect("first");

        let error = manager.cache::<u32>("shared").expect_err("type mismatch");

        match &error {
            CacheError::WrongType {
                name, requested, ..
            } => {
                assert_eq!(name, "shared");
                assert_eq!(*requested, "u32");
            }
            other => panic!("a type clash must report the two types, not {other}"),
        }
        assert!(error.to_string().contains("already holds"), "{error}");
        // The original cache is untouched and still reachable by its type.
        assert!(manager.cache::<String>("shared").is_ok());
        assert!(manager.get::<u32>("shared").is_none());
    }

    #[test]
    fn a_manager_clears_removes_and_purges() {
        let manager = CacheManager::new();
        let short = manager
            .cache_with_options::<String>("short", CacheOptions::new().with_ttl(Duration::ZERO))
            .expect("short");
        let long = manager
            .cache_with_options::<String>("long", CacheOptions::new())
            .expect("long");
        short.put("a", "1".to_owned());
        long.put("b", "2".to_owned());

        assert_eq!(manager.purge_expired(), 1);
        assert_eq!(short.len(), 0);
        assert_eq!(long.len(), 1);

        assert!(manager.clear("long"));
        assert_eq!(long.len(), 0);
        assert!(!manager.clear("absent"));

        assert!(manager.remove("long"));
        assert!(!manager.remove("long"));
        assert_eq!(manager.names(), vec!["short".to_owned()]);

        manager.clear_all();
        assert_eq!(long.len(), 0);
    }

    #[test]
    fn descriptions_carry_what_the_actuator_reports() {
        let manager = CacheManager::new();
        let cache = manager
            .cache_with_options::<String>(
                "pets",
                CacheOptions::new()
                    .with_ttl(Duration::from_secs(60))
                    .with_max_entries(5),
            )
            .expect("cache");
        cache.put("all", "luna".to_owned());
        assert_eq!(cache.get("all").as_deref(), Some("luna"));
        assert_eq!(cache.get("one"), None);
        manager.cache::<u32>("counters").expect("second");

        let descriptions = manager.descriptions();

        assert_eq!(
            descriptions
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            vec!["counters", "pets"],
            "ordered by name"
        );
        let pets = &descriptions[1];
        assert_eq!(pets.entries, 1);
        assert_eq!(pets.ttl, Some(Duration::from_secs(60)));
        assert_eq!(pets.max_entries, Some(5));
        assert_eq!(pets.statistics.hits, 1);
        assert_eq!(pets.statistics.misses, 1);
        assert_eq!(pets.statistics.hit_ratio(), Some(0.5));
        assert!(pets.value_type.ends_with("String"), "{}", pets.value_type);
        // A cache nobody touched still reports its options and zero counters.
        assert_eq!(descriptions[0].entries, 0);
        assert_eq!(descriptions[0].ttl, None);
        assert_eq!(descriptions[0].statistics.requests(), 0);
        assert_eq!(descriptions[0].statistics.hit_ratio(), None);
    }

    #[test]
    fn cache_properties_default_to_no_limits_and_caching_on() {
        let properties = CacheProperties::from_environment(&Environment::new()).expect("defaults");

        assert!(properties.enabled());
        assert_eq!(properties.ttl(), None);
        assert_eq!(properties.max_entries(), None);
        assert_eq!(properties.sweep_interval(), None);
        // The default options are the ones a manager would use as they are.
        let options = properties.options();
        assert_eq!(options.ttl(), None);
        assert_eq!(options.max_entries(), None);
        assert_eq!(CacheProperties::default(), properties);
    }

    #[test]
    fn cache_properties_read_the_cache_table() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::ENABLED_KEY, "true")
            .property(CacheProperties::TTL_KEY, "30s")
            .property(CacheProperties::MAX_ENTRIES_KEY, "32")
            .property(CacheProperties::SWEEP_INTERVAL_KEY, "1m")
            .build();

        let properties = CacheProperties::from_environment(&environment).expect("bound");

        assert!(properties.enabled());
        assert_eq!(properties.ttl(), Some(Duration::from_secs(30)));
        assert_eq!(properties.max_entries(), Some(32));
        assert_eq!(properties.sweep_interval(), Some(Duration::from_secs(60)));
        let options = properties.options();
        assert_eq!(options.ttl(), Some(Duration::from_secs(30)));
        assert_eq!(options.max_entries(), Some(32));
        // Durations accept the same spellings as everywhere else in Linda.
        let spelled = EnvironmentBuilder::new()
            .property(CacheProperties::TTL_KEY, "250ms")
            .property(CacheProperties::SWEEP_INTERVAL_KEY, "2m")
            .build();
        let spelled = CacheProperties::from_environment(&spelled).expect("bound");
        assert_eq!(spelled.ttl(), Some(Duration::from_millis(250)));
        assert_eq!(spelled.sweep_interval(), Some(Duration::from_secs(120)));
    }

    #[test]
    fn a_disabled_cache_stores_nothing_without_hiding_its_name() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::ENABLED_KEY, "off")
            .property(CacheProperties::TTL_KEY, "30s")
            .property(CacheProperties::MAX_ENTRIES_KEY, "32")
            .build();

        let properties = CacheProperties::from_environment(&environment).expect("bound");

        assert!(!properties.enabled());
        let options = properties.options();
        // Disabling wins over the configured capacity: nothing is stored, while
        // the cache itself still exists, so `/actuator/caches` keeps listing it.
        assert_eq!(options.max_entries(), Some(0));
        assert_eq!(options.ttl(), Some(Duration::from_secs(30)));
        let manager = CacheManager::new().with_default_options(options);
        let cache = manager.cache::<u32>("pets").expect("cache");
        cache.put("all", 1);
        assert!(cache.is_empty());
        assert_eq!(manager.descriptions()[0].name, "pets");
    }

    #[test]
    fn a_malformed_cache_property_names_the_key() {
        let bad_bool = EnvironmentBuilder::new()
            .property(CacheProperties::ENABLED_KEY, "maybe")
            .build();
        let error = CacheProperties::from_environment(&bad_bool).expect_err("bool");
        assert_eq!(
            error,
            CacheError::InvalidConfiguration {
                key: CacheProperties::ENABLED_KEY.to_owned(),
                value: "maybe".to_owned(),
                expected: "bool",
            }
        );
        assert!(error.to_string().contains("cache.enabled"), "{error}");

        let bad_duration = EnvironmentBuilder::new()
            .property(CacheProperties::TTL_KEY, "soon")
            .build();
        let error = CacheProperties::from_environment(&bad_duration).expect_err("duration");
        match &error {
            CacheError::InvalidConfiguration { key, .. } => assert_eq!(key, "cache.default-ttl"),
            other => panic!("expected an invalid duration, got {other}"),
        }

        let bad_count = EnvironmentBuilder::new()
            .property(CacheProperties::MAX_ENTRIES_KEY, "-1")
            .build();
        let error = CacheProperties::from_environment(&bad_count).expect_err("count");
        match &error {
            CacheError::InvalidConfiguration { key, expected, .. } => {
                assert_eq!(key, "cache.max-entries");
                assert!(expected.contains("whole number"), "{expected}");
            }
            other => panic!("expected an invalid count, got {other}"),
        }

        let bad_sweep = EnvironmentBuilder::new()
            .property(CacheProperties::SWEEP_INTERVAL_KEY, "every now and then")
            .build();
        assert!(CacheProperties::from_environment(&bad_sweep).is_err());
    }

    #[test]
    fn binding_cache_properties_reports_configuration_errors() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::TTL_KEY, "later")
            .build();

        let error = CacheProperties::bind(&environment).expect_err("binding fails");

        match error {
            ConfigurationPropertiesError::InvalidValue { key, value, .. } => {
                assert_eq!(key, "cache.default-ttl");
                assert_eq!(value, "later");
            }
            other => panic!("expected an invalid value, got {other}"),
        }
        assert_eq!(CacheProperties::PREFIX, "cache");
        // A well-formed environment binds without complaint.
        assert!(CacheProperties::bind(&Environment::new()).is_ok());
    }

    #[test]
    fn a_manager_built_from_the_table_forwards_the_bound_options() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::TTL_KEY, "30s")
            .property(CacheProperties::MAX_ENTRIES_KEY, "2")
            .build();
        let properties = CacheProperties::from_environment(&environment).expect("bound");

        let manager = CacheManager::from_properties(&properties);

        assert_eq!(
            manager.default_options().ttl(),
            Some(Duration::from_secs(30))
        );
        assert_eq!(manager.default_options().max_entries(), Some(2));
        // A cache created by the manager inherits the table, not the built-ins.
        let cache = manager.cache::<u32>("pets").expect("cache");
        assert_eq!(cache.options().ttl(), Some(Duration::from_secs(30)));
    }

    #[test]
    fn a_name_table_overrides_only_the_fields_it_sets() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::TTL_KEY, "30s")
            .property(CacheProperties::MAX_ENTRIES_KEY, "32")
            .property("cache.names.pets.ttl", "5s")
            .property("cache.names.visits.max-entries", "4")
            .build();

        let properties = CacheProperties::from_environment(&environment).expect("bound");

        assert_eq!(properties.named_options().len(), 2);
        // Entries keep what the table wrote; the rest is inherited on demand.
        assert_eq!(properties.named_options()["pets"].max_entries(), None);
        let pets = properties.options_for("pets");
        assert_eq!(pets.ttl(), Some(Duration::from_secs(5)));
        assert_eq!(pets.max_entries(), Some(32));
        let visits = properties.options_for("visits");
        assert_eq!(visits.ttl(), Some(Duration::from_secs(30)));
        assert_eq!(visits.max_entries(), Some(4));
        // A name nobody wrote about keeps the plain table.
        assert_eq!(properties.options_for("owners"), properties.options());
    }

    #[test]
    fn a_name_table_never_undoes_a_disabled_cache() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::ENABLED_KEY, "false")
            .property("cache.names.pets.max-entries", "8")
            .build();

        let properties = CacheProperties::from_environment(&environment).expect("bound");

        // The override is still readable — but storing nothing wins over it.
        assert_eq!(properties.named_options()["pets"].max_entries(), Some(8));
        assert_eq!(properties.options_for("pets").max_entries(), Some(0));
        let manager = CacheManager::from_properties(&properties);
        let cache = manager.cache::<u32>("pets").expect("cache");
        assert_eq!(cache.options().max_entries(), Some(0));
        cache.put("all", 1);
        assert!(cache.is_empty());
    }

    #[test]
    fn a_manager_gives_each_name_its_own_options() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::TTL_KEY, "30s")
            .property(CacheProperties::MAX_ENTRIES_KEY, "32")
            .property("cache.names.pets.ttl", "5s")
            .build();
        let properties = CacheProperties::from_environment(&environment).expect("bound");

        let manager = CacheManager::from_properties(&properties);

        assert_eq!(
            manager.options_for("pets").ttl(),
            Some(Duration::from_secs(5))
        );
        assert_eq!(manager.options_for("owners"), manager.default_options());
        let pets = manager.cache::<u32>("pets").expect("cache");
        assert_eq!(pets.options().ttl(), Some(Duration::from_secs(5)));
        let owners = manager.cache::<u32>("owners").expect("cache");
        assert_eq!(owners.options().ttl(), Some(Duration::from_secs(30)));

        // A cache that already exists keeps the options it was born with...
        let visits = manager.cache::<u32>("visits").expect("cache");
        assert_eq!(visits.options().max_entries(), Some(32));
        let manager = manager.with_named_options("visits", CacheOptions::new().with_max_entries(2));
        assert_eq!(manager.options_for("visits").max_entries(), Some(2));
        assert_eq!(
            manager.options_for("visits").ttl(),
            Some(Duration::from_secs(30))
        );
        assert_eq!(visits.options().max_entries(), Some(32));

        // ...while a name created after the override gets it, inheriting the
        // fields the override does not set.
        let manager =
            manager.with_named_options("reports", CacheOptions::new().with_max_entries(2));
        assert_eq!(
            manager.named_options().keys().collect::<Vec<_>>(),
            vec!["pets", "reports", "visits"]
        );
        let reports = manager.cache::<u32>("reports").expect("cache");
        assert_eq!(reports.options().max_entries(), Some(2));
        assert_eq!(reports.options().ttl(), Some(Duration::from_secs(30)));

        // The defaults the manager serves from are the table's, not the overrides'.
        assert_eq!(owners.options().max_entries(), Some(32));
        assert_eq!(manager.default_options().max_entries(), Some(32));
    }

    #[test]
    fn a_malformed_name_override_fails_with_its_full_key() {
        let unknown_field = EnvironmentBuilder::new()
            .property("cache.names.pets.tll", "5s")
            .build();
        let error = CacheProperties::from_environment(&unknown_field).expect_err("unknown field");
        match &error {
            CacheError::InvalidConfiguration { key, expected, .. } => {
                assert_eq!(key, "cache.names.pets.tll");
                assert_eq!(*expected, "`ttl`, `max-entries`, or `sync`");
            }
            other => panic!("expected an unknown field, got {other}"),
        }

        // A bare value where a table was meant names the shape of the key.
        let missing_field = EnvironmentBuilder::new()
            .property("cache.names.pets", "5s")
            .build();
        let error = CacheProperties::from_environment(&missing_field).expect_err("no field");
        match &error {
            CacheError::InvalidConfiguration { key, .. } => assert_eq!(key, "cache.names.pets"),
            other => panic!("expected a missing field, got {other}"),
        }

        let bad_duration = EnvironmentBuilder::new()
            .property("cache.names.pets.ttl", "soon")
            .build();
        let error = CacheProperties::from_environment(&bad_duration).expect_err("bad duration");
        match &error {
            CacheError::InvalidConfiguration { key, value, .. } => {
                assert_eq!(key, "cache.names.pets.ttl");
                assert_eq!(value, "soon");
            }
            other => panic!("expected a bad duration, got {other}"),
        }

        let bad_count = EnvironmentBuilder::new()
            .property("cache.names.pets.max-entries", "many")
            .build();
        assert!(CacheProperties::from_environment(&bad_count).is_err());
        // A dotted cache name still reads: the field is the last segment.
        let dotted = EnvironmentBuilder::new()
            .property("cache.names.catalog.pets.ttl", "5s")
            .build();
        let properties = CacheProperties::from_environment(&dotted).expect("bound");
        assert_eq!(
            properties.options_for("catalog.pets").ttl(),
            Some(Duration::from_secs(5))
        );
    }

    #[test]
    fn sync_makes_concurrent_misses_of_one_key_compute_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;

        let cache = Arc::new(Cache::<String>::new(
            "pets",
            CacheOptions::new().with_sync(true),
        ));
        let computations = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(8));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let cache = Arc::clone(&cache);
            let computations = Arc::clone(&computations);
            let barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                // Every thread misses at the same moment: that is the burst.
                barrier.wait();
                cache.get_or_insert_with("all", || {
                    computations.fetch_add(1, Ordering::SeqCst);
                    "luna, michi".to_owned()
                })
            }));
        }
        for handle in handles {
            assert_eq!(handle.join().expect("thread"), "luna, michi");
        }

        // One computation, seven waiters that found the fresh entry.
        assert_eq!(computations.load(Ordering::SeqCst), 1);
        let statistics = cache.statistics();
        assert_eq!(statistics.misses, 1);
        assert_eq!(statistics.hits, 7);
        assert_eq!(statistics.puts, 1);
        // The gate map shrinks back to nothing once nobody is waiting.
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn without_sync_a_concurrent_burst_computes_once_per_caller() {
        use std::sync::Barrier;

        let cache = Arc::new(Cache::<String>::new("pets", CacheOptions::new()));
        // The burst happens *inside* the computation: every thread has already
        // missed by the time the first one stores, which is the situation
        // `sync` exists for. (With `sync` on, only one thread would compute and
        // the barrier would never release — that is the point.)
        let computing = Arc::new(Barrier::new(4));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let cache = Arc::clone(&cache);
            let computing = Arc::clone(&computing);
            handles.push(std::thread::spawn(move || {
                cache.get_or_insert_with("all", || {
                    computing.wait();
                    "luna".to_owned()
                })
            }));
        }
        for handle in handles {
            assert_eq!(handle.join().expect("thread"), "luna");
        }

        // The default contract: a value is never wrong, only computed more than
        // once — which is what `sync` exists to avoid.
        assert_eq!(cache.statistics().puts, 4);
        assert_eq!(cache.statistics().hits, 0);
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn sync_waits_only_for_its_own_key() {
        use std::sync::mpsc;

        let cache = Arc::new(Cache::<u32>::new(
            "pets",
            CacheOptions::new().with_sync(true),
        ));
        let (release, blocked) = mpsc::channel::<()>();
        let (started, running) = mpsc::channel::<()>();
        let holder = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                cache.get_or_insert_with("slow", || {
                    // Announces the gate is held, then keeps holding it until the
                    // test lets it go.
                    started.send(()).expect("started");
                    blocked.recv().expect("release");
                    1_u32
                });
            })
        };
        running.recv().expect("the holder is computing");
        assert_eq!(cache.gates.lock().expect("gates").len(), 1);
        // Another key does not wait for `slow`: its gate is its own.
        let other = cache.get_or_insert_with("fast", || 2_u32);
        assert_eq!(other, 2);
        assert_eq!(cache.gates.lock().expect("gates").len(), 1);
        release.send(()).expect("release the gate");
        holder.join().expect("holder");
        assert_eq!(cache.get("slow"), Some(1));
        // The holder cleans its own gate up on the way out.
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn the_sync_setting_comes_from_the_table() {
        let environment = EnvironmentBuilder::new()
            .property(CacheProperties::SYNC_KEY, "on")
            .property("cache.names.pets.sync", "off")
            .property("cache.names.reports.ttl", "10s")
            .build();

        let properties = CacheProperties::from_environment(&environment).expect("bound");

        assert!(properties.sync());
        assert!(properties.options().sync());
        // A name can opt out, or inherit, and the rest of its table still applies.
        assert!(!properties.options_for("pets").sync());
        assert!(properties.options_for("reports").sync());
        assert_eq!(
            properties.options_for("reports").ttl(),
            Some(Duration::from_secs(10))
        );
        assert!(properties.options_for("other").sync());

        let invalid = EnvironmentBuilder::new()
            .property("cache.names.pets.sync", "perhaps")
            .build();
        let error = CacheProperties::from_environment(&invalid).expect_err("bad sync");
        match &error {
            CacheError::InvalidConfiguration { key, expected, .. } => {
                assert_eq!(key, "cache.names.pets.sync");
                assert_eq!(*expected, "bool");
            }
            other => panic!("expected a bad boolean, got {other}"),
        }
    }

    /// Polls one future to completion on the current thread.
    ///
    /// The module has no runtime to lean on — it depends on nothing but `std` —
    /// and the async tests do not need timers, so a waker that parks the thread
    /// and a `Condvar` that wakes it are the whole executor.
    fn block_on<F: Future>(future: F) -> F::Output {
        struct Signal {
            ready: std::sync::Mutex<bool>,
            wake: std::sync::Condvar,
        }

        struct ThreadWaker(Arc<Signal>);

        impl std::task::Wake for ThreadWaker {
            fn wake(self: Arc<Self>) {
                self.wake_by_ref();
            }

            fn wake_by_ref(self: &Arc<Self>) {
                let mut ready = self.0.ready.lock().expect("signal");
                *ready = true;
                self.0.wake.notify_all();
            }
        }

        let signal = Arc::new(Signal {
            ready: std::sync::Mutex::new(false),
            wake: std::sync::Condvar::new(),
        });
        let waker = Waker::from(Arc::new(ThreadWaker(Arc::clone(&signal))));
        let mut context = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(output) => return output,
                Poll::Pending => {
                    let mut ready = signal.ready.lock().expect("signal");
                    while !*ready {
                        ready = signal.wake.wait(ready).expect("signal");
                    }
                    *ready = false;
                    drop(ready);
                }
            }
        }
    }

    #[test]
    fn an_async_miss_computes_and_the_next_lookup_hits() {
        let cache = Cache::<u32>::new("pets", CacheOptions::new());

        let computed = block_on(cache.get_or_insert_with_async("all", || async { 42 }));

        assert_eq!(computed, 42);
        // A second caller finds it: the computation ran once.
        let reused = block_on(
            cache.get_or_insert_with_async("all", || async { panic!("the cache is warm") }),
        );
        assert_eq!(reused, 42);
        assert_eq!(cache.statistics().hits, 1);
        assert_eq!(cache.statistics().misses, 1);
        assert_eq!(cache.statistics().puts, 1);
    }

    #[test]
    fn a_sync_async_cache_collapses_a_concurrent_burst() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;

        let cache = Arc::new(Cache::<String>::new(
            "pets",
            CacheOptions::new().with_sync(true),
        ));
        let computations = Arc::new(AtomicUsize::new(0));
        // All eight arrive together; the compute takes long enough that the
        // others are inside the cache while the first one is still working.
        let arrival = Arc::new(Barrier::new(8));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let cache = Arc::clone(&cache);
            let computations = Arc::clone(&computations);
            let arrival = Arc::clone(&arrival);
            handles.push(std::thread::spawn(move || {
                arrival.wait();
                block_on(cache.get_or_insert_with_async("all", || {
                    let computations = Arc::clone(&computations);
                    async move {
                        computations.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        "luna, michi".to_owned()
                    }
                }))
            }));
        }
        for handle in handles {
            assert_eq!(handle.join().expect("thread"), "luna, michi");
        }

        // Same accounting as the blocking path: one miss, one put, one hit each
        // for the seven that waited.
        assert_eq!(computations.load(Ordering::SeqCst), 1);
        assert_eq!(cache.statistics().puts, 1);
        assert_eq!(cache.statistics().misses, 1);
        assert_eq!(cache.statistics().hits, 7);
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn the_async_api_hands_handlers_a_send_future() {
        // A handler must be `Send`, and a future is only `Send` when nothing
        // `!Send` — a `MutexGuard`, for instance — is alive across an `await`.
        // This asserts the property that makes the API usable from axum, and it
        // breaks at compile time if a lock ever leaks into the await point.
        fn assert_send<F: Future + Send>(future: F) -> F {
            future
        }

        let cache = Cache::<u32>::new("pets", CacheOptions::new().with_sync(true));
        let payload = Arc::new(String::from("luna"));
        let insert = assert_send(cache.get_or_insert_with_async("all", || {
            let payload = Arc::clone(&payload);
            async move { payload.len() as u32 }
        }));
        assert_eq!(block_on(insert), 4);
        let fallible = assert_send(
            cache.get_or_try_insert_with_async("missing", || async { Ok::<u32, String>(7) }),
        );
        assert_eq!(block_on(fallible).expect("stored"), 7);
    }

    #[test]
    fn an_async_cache_without_sync_computes_per_caller() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;

        let cache = Arc::new(Cache::<String>::new("pets", CacheOptions::new()));
        let computations = Arc::new(AtomicUsize::new(0));
        // The burst happens inside the computation: every caller has missed by
        // the time the first one stores, which is what `sync` prevents.
        let computing = Arc::new(Barrier::new(4));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let cache = Arc::clone(&cache);
            let computing = Arc::clone(&computing);
            let computations = Arc::clone(&computations);
            handles.push(std::thread::spawn(move || {
                block_on(cache.get_or_insert_with_async("all", || {
                    let computing = Arc::clone(&computing);
                    let computations = Arc::clone(&computations);
                    async move {
                        computations.fetch_add(1, Ordering::SeqCst);
                        computing.wait();
                        "luna".to_owned()
                    }
                }))
            }));
        }
        for handle in handles {
            assert_eq!(handle.join().expect("thread"), "luna");
        }

        assert_eq!(computations.load(Ordering::SeqCst), 4);
        assert_eq!(cache.statistics().puts, 4);
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn cancelling_an_async_computation_frees_the_key() {
        let cache = Arc::new(Cache::<u32>::new(
            "pets",
            CacheOptions::new().with_sync(true),
        ));

        // A caller that hangs up mid-computation: axum drops handler futures all
        // the time, and the key must not stay taken.
        let mut cancelled = Box::pin(
            cache.get_or_insert_with_async("all", || async { std::future::pending::<u32>().await }),
        );
        let mut context = Context::from_waker(Waker::noop());
        assert!(cancelled.as_mut().poll(&mut context).is_pending());
        drop(cancelled);

        // The next caller computes it instead of parking forever.
        let value = block_on(cache.get_or_insert_with_async("all", || async { 7 }));
        assert_eq!(value, 7);
        assert_eq!(cache.get("all"), Some(7));
        // One caller gave up before storing; nothing was counted as stored twice.
        assert_eq!(cache.statistics().puts, 1);
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn an_async_failure_is_not_cached() {
        let cache = Arc::new(Cache::<u32>::new(
            "pets",
            CacheOptions::new().with_sync(true),
        ));

        let failed = block_on(cache.get_or_try_insert_with_async("all", || async {
            Err::<u32, String>("database is down".to_owned())
        }));
        assert_eq!(failed.expect_err("first attempt fails"), "database is down");
        assert!(cache.get("all").is_none());
        assert_eq!(cache.statistics().puts, 0);
        assert!(cache.gates.lock().expect("gates").is_empty());

        // The next caller tries again and succeeds: an error is not a value.
        let recovered =
            block_on(cache.get_or_try_insert_with_async("all", || async { Ok::<u32, String>(5) }));
        assert_eq!(recovered.expect("second attempt"), 5);
        assert_eq!(cache.get("all"), Some(5));
    }

    #[test]
    fn async_waiters_block_only_their_own_key() {
        use std::sync::mpsc;

        let cache = Arc::new(Cache::<u32>::new(
            "pets",
            CacheOptions::new().with_sync(true),
        ));
        let (release, blocked) = mpsc::channel::<()>();
        let (started, running) = mpsc::channel::<()>();
        let holder = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                block_on(cache.get_or_insert_with_async("slow", || {
                    let started = started.clone();
                    async move {
                        started.send(()).expect("started");
                        // Blocks this test thread, not anyone else's task.
                        blocked.recv().expect("release");
                        1_u32
                    }
                }))
            })
        };
        running.recv().expect("the holder is computing");

        // A different key does not wait for `slow`.
        let other = block_on(cache.get_or_insert_with_async("fast", || async { 2 }));
        assert_eq!(other, 2);

        release.send(()).expect("release the gate");
        assert_eq!(holder.join().expect("holder"), 1);
        assert_eq!(cache.get("slow"), Some(1));
        assert!(cache.gates.lock().expect("gates").is_empty());
    }

    #[test]
    fn caches_are_shared_across_threads() {
        let manager = Arc::new(CacheManager::new());
        let cache = manager
            .cache_with_options::<u64>("hits", CacheOptions::new().with_max_entries(64))
            .expect("cache");
        let mut handles = Vec::new();
        for worker in 0..4u64 {
            let cache = Arc::clone(&cache);
            handles.push(std::thread::spawn(move || {
                for index in 0..50u64 {
                    let key = format!("{worker}-{}", index % 10);
                    cache.get_or_insert_with(key, || index);
                }
            }));
        }
        for handle in handles {
            handle.join().expect("worker");
        }

        // 200 lookups, at most 40 distinct keys, so the counters must add up
        // and the capacity must be respected.
        let statistics = cache.statistics();
        assert_eq!(statistics.requests(), 200);
        assert_eq!(statistics.puts, 40, "each key is computed once");
        assert_eq!(statistics.hits, 160);
        assert!(cache.len() <= 40);
        assert!(manager.descriptions()[0].entries <= 40);
    }

    #[test]
    fn a_poisoned_cache_keeps_working() {
        let cache = Arc::new(Cache::<u32>::new("poisoned", CacheOptions::new()));
        let poisoned = Arc::clone(&cache);
        let _ = std::thread::spawn(move || {
            // Panicking while the entries are locked poisons the mutex, which a
            // cache must survive: the data is still consistent, only the panic
            // is remembered.
            let _guard = poisoned.entries();
            panic!("poison the cache");
        })
        .join();

        cache.put("key", 7);
        assert_eq!(cache.get("key"), Some(7));
        assert_eq!(cache.len(), 1);
    }
}
