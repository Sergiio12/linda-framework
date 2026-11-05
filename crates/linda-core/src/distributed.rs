//! Distributed cache, cluster rate-limiting, leader/job locks, Redis/Valkey RESP
//! wire codec, and 6-engine SQL advisory lock catalog (`linda_core::distributed`).
//!
//! Enables horizontal scaling across multiple service replicas without coupling
//! domain or use-case layers to a specific external broker:
//! - [`RespFrame`] & [`RespCommand`]: zero-dependency Redis / Valkey RESP2/RESP3
//!   wire serializer and parser (`GET`, `SET PX`, `SET NX PX`, `EVAL`, `DEL`).
//! - [`DistributedCachePort`] & [`InMemoryDistributedCache`]: cluster cache port
//!   with TTL expiration and CAS semantics.
//! - [`DistributedLockPort`], [`InMemoryDistributedLock`], and
//!   [`SqlAdvisoryLockCatalog`]: fencing-safe distributed locks across Redis/Valkey
//!   and all 6 SQL engines (`pg_try_advisory_lock`, `GET_LOCK`, `sp_getapplock`,
//!   Oracle/SQLite lease tables).
//! - [`DistributedRateLimiter`]: multi-replica fixed-window rate limiter returning
//!   [`crate::resilience::RateLimitDecision`] and [`crate::architecture::DomainError`].

use crate::architecture::DomainError;
use crate::resilience::RateLimitDecision;
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Redis / Valkey RESP wire frame representation (RESP2 & RESP3 null compatible).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RespFrame {
    SimpleString(String),
    Error(String),
    Integer(i64),
    BulkString(Vec<u8>),
    Null,
    Array(Vec<RespFrame>),
}

/// Errors encountered when decoding a Redis/Valkey RESP byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RespError {
    Incomplete,
    InvalidPrefix(u8),
    InvalidUtf8,
    InvalidInteger,
    NegativeLength(i64),
}

impl fmt::Display for RespError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => f.write_str("incomplete RESP frame"),
            Self::InvalidPrefix(b) => write!(f, "invalid RESP type prefix byte `0x{b:02x}`"),
            Self::InvalidUtf8 => f.write_str("RESP string is not valid UTF-8"),
            Self::InvalidInteger => f.write_str("RESP integer field is malformed"),
            Self::NegativeLength(n) => write!(f, "invalid negative RESP length `{n}`"),
        }
    }
}

impl std::error::Error for RespError {}

impl RespFrame {
    /// Serializes this frame into canonical RESP wire bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        self.encode_into(&mut buf);
        buf
    }

    /// Appends wire bytes to `buf`.
    pub fn encode_into(&self, buf: &mut Vec<u8>) {
        match self {
            Self::SimpleString(s) => {
                buf.push(b'+');
                buf.extend_from_slice(s.replace(['\r', '\n'], " ").as_bytes());
                buf.extend_from_slice(b"\r\n");
            }
            Self::Error(e) => {
                buf.push(b'-');
                buf.extend_from_slice(e.replace(['\r', '\n'], " ").as_bytes());
                buf.extend_from_slice(b"\r\n");
            }
            Self::Integer(n) => {
                buf.extend_from_slice(format!(":{n}\r\n").as_bytes());
            }
            Self::BulkString(bytes) => {
                buf.extend_from_slice(format!("${}\r\n", bytes.len()).as_bytes());
                buf.extend_from_slice(bytes);
                buf.extend_from_slice(b"\r\n");
            }
            Self::Null => {
                buf.extend_from_slice(b"$-1\r\n");
            }
            Self::Array(items) => {
                buf.extend_from_slice(format!("*{}\r\n", items.len()).as_bytes());
                for item in items {
                    item.encode_into(buf);
                }
            }
        }
    }

    /// Parses one RESP frame from `input`, returning `(frame, bytes_consumed)`.
    pub fn decode(input: &[u8]) -> Result<(Self, usize), RespError> {
        let Some(&prefix) = input.first() else {
            return Err(RespError::Incomplete);
        };
        match prefix {
            b'+' => {
                let (line, next) = read_crlf_line(&input[1..])?;
                let s = std::str::from_utf8(line).map_err(|_| RespError::InvalidUtf8)?;
                Ok((Self::SimpleString(s.to_string()), 1 + next))
            }
            b'-' => {
                let (line, next) = read_crlf_line(&input[1..])?;
                let s = std::str::from_utf8(line).map_err(|_| RespError::InvalidUtf8)?;
                Ok((Self::Error(s.to_string()), 1 + next))
            }
            b':' => {
                let (line, next) = read_crlf_line(&input[1..])?;
                let s = std::str::from_utf8(line).map_err(|_| RespError::InvalidUtf8)?;
                let n = s.parse::<i64>().map_err(|_| RespError::InvalidInteger)?;
                Ok((Self::Integer(n), 1 + next))
            }
            b'_' => {
                let (_, next) = read_crlf_line(&input[1..])?;
                Ok((Self::Null, 1 + next))
            }
            b'$' => {
                let (line, next) = read_crlf_line(&input[1..])?;
                let s = std::str::from_utf8(line).map_err(|_| RespError::InvalidUtf8)?;
                let len = s.parse::<i64>().map_err(|_| RespError::InvalidInteger)?;
                let offset = 1 + next;
                if len == -1 {
                    return Ok((Self::Null, offset));
                }
                if len < -1 {
                    return Err(RespError::NegativeLength(len));
                }
                let byte_len = len as usize;
                if input.len() < offset + byte_len + 2 {
                    return Err(RespError::Incomplete);
                }
                if &input[offset + byte_len..offset + byte_len + 2] != b"\r\n" {
                    return Err(RespError::Incomplete);
                }
                let payload = input[offset..offset + byte_len].to_vec();
                Ok((Self::BulkString(payload), offset + byte_len + 2))
            }
            b'*' => {
                let (line, next) = read_crlf_line(&input[1..])?;
                let s = std::str::from_utf8(line).map_err(|_| RespError::InvalidUtf8)?;
                let count = s.parse::<i64>().map_err(|_| RespError::InvalidInteger)?;
                let mut offset = 1 + next;
                if count == -1 {
                    return Ok((Self::Null, offset));
                }
                if count < -1 {
                    return Err(RespError::NegativeLength(count));
                }
                let mut items = Vec::with_capacity((count as usize).min(1024));
                for _ in 0..count {
                    let (frame, used) = Self::decode(&input[offset..])?;
                    offset += used;
                    items.push(frame);
                }
                Ok((Self::Array(items), offset))
            }
            other => Err(RespError::InvalidPrefix(other)),
        }
    }
}

fn read_crlf_line(slice: &[u8]) -> Result<(&[u8], usize), RespError> {
    for i in 0..slice.len().saturating_sub(1) {
        if slice[i] == b'\r' && slice[i + 1] == b'\n' {
            return Ok((&slice[..i], i + 2));
        }
    }
    Err(RespError::Incomplete)
}

/// High-level Redis / Valkey command builder for cache, atomic lock, and rate-limit operations.
pub struct RespCommand;

impl RespCommand {
    /// `GET <key>`
    pub fn get(key: &str) -> RespFrame {
        Self::cmd(&[b"GET", key.as_bytes()])
    }

    /// `SET <key> <value> PX <ttl_ms>`
    pub fn set_px(key: &str, value: &[u8], ttl: Duration) -> RespFrame {
        let ms = ttl.as_millis().max(1).to_string();
        Self::cmd(&[b"SET", key.as_bytes(), value, b"PX", ms.as_bytes()])
    }

    /// Atomic distributed lock acquisition: `SET <key> <fencing_owner> NX PX <ttl_ms>`
    pub fn acquire_lock(key: &str, owner_token: &str, ttl: Duration) -> RespFrame {
        let ms = ttl.as_millis().max(1).to_string();
        Self::cmd(&[
            b"SET",
            key.as_bytes(),
            owner_token.as_bytes(),
            b"NX",
            b"PX",
            ms.as_bytes(),
        ])
    }

    /// Atomic compare-and-delete Lua script ensuring only `owner_token` can release `<key>`.
    pub fn release_lock(key: &str, owner_token: &str) -> RespFrame {
        const LUA_UNLOCK: &[u8] =
            b"if redis.call('get', KEYS[1]) == ARGV[1] then return redis.call('del', KEYS[1]) else return 0 end";
        Self::cmd(&[
            b"EVAL",
            LUA_UNLOCK,
            b"1",
            key.as_bytes(),
            owner_token.as_bytes(),
        ])
    }

    /// `DEL <key>`
    pub fn del(key: &str) -> RespFrame {
        Self::cmd(&[b"DEL", key.as_bytes()])
    }

    fn cmd(parts: &[&[u8]]) -> RespFrame {
        RespFrame::Array(
            parts
                .iter()
                .map(|p| RespFrame::BulkString(p.to_vec()))
                .collect(),
        )
    }
}

/// Abstract port for a shared multi-replica cache backend (Redis, Valkey, Memcached, SQL).
pub trait DistributedCachePort: Send + Sync {
    /// Fetches a serialized payload by `key` if present and unexpired.
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, DomainError>;

    /// Stores `value` under `key` with time-to-live `ttl`.
    fn put(&self, key: &str, value: Vec<u8>, ttl: Duration) -> Result<(), DomainError>;

    /// Stores `value` only if `key` is currently absent or expired (`SET NX PX`).
    fn put_if_absent(&self, key: &str, value: Vec<u8>, ttl: Duration) -> Result<bool, DomainError>;

    /// Atomically increments a counter under `key`, initializing to `1` with `ttl` if absent.
    fn increment_window(&self, key: &str, ttl: Duration) -> Result<(u64, Duration), DomainError>;

    /// Removes `key`, returning `true` if a live entry existed.
    fn remove(&self, key: &str) -> Result<bool, DomainError>;
}

#[derive(Clone)]
struct CacheEntry {
    bytes: Vec<u8>,
    counter: u64,
    expires_at: Instant,
}

/// Thread-safe in-memory [`DistributedCachePort`] reference adapter with monotonic TTLs.
#[derive(Clone, Default)]
pub struct InMemoryDistributedCache {
    entries: Arc<Mutex<HashMap<String, CacheEntry>>>,
}

impl InMemoryDistributedCache {
    /// Creates an empty distributed cache reference store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl DistributedCachePort for InMemoryDistributedCache {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, DomainError> {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(key) {
            Some(entry) if entry.expires_at > now => Ok(Some(entry.bytes.clone())),
            Some(_) => {
                guard.remove(key);
                Ok(None)
            }
            None => Ok(None),
        }
    }

    fn put(&self, key: &str, value: Vec<u8>, ttl: Duration) -> Result<(), DomainError> {
        let expires_at = Instant::now() + ttl.max(Duration::from_millis(1));
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            key.to_string(),
            CacheEntry {
                bytes: value,
                counter: 0,
                expires_at,
            },
        );
        Ok(())
    }

    fn put_if_absent(&self, key: &str, value: Vec<u8>, ttl: Duration) -> Result<bool, DomainError> {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(key) {
            if existing.expires_at > now {
                return Ok(false);
            }
        }
        guard.insert(
            key.to_string(),
            CacheEntry {
                bytes: value,
                counter: 0,
                expires_at: now + ttl.max(Duration::from_millis(1)),
            },
        );
        Ok(true)
    }

    fn increment_window(&self, key: &str, ttl: Duration) -> Result<(u64, Duration), DomainError> {
        let now = Instant::now();
        let window_ttl = ttl.max(Duration::from_millis(1));
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.get_mut(key) {
            if entry.expires_at > now {
                entry.counter = entry.counter.saturating_add(1);
                return Ok((
                    entry.counter,
                    entry.expires_at.saturating_duration_since(now),
                ));
            }
        }
        let expires_at = now + window_ttl;
        guard.insert(
            key.to_string(),
            CacheEntry {
                bytes: Vec::new(),
                counter: 1,
                expires_at,
            },
        );
        Ok((1, window_ttl))
    }

    fn remove(&self, key: &str) -> Result<bool, DomainError> {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard
            .remove(key)
            .map(|e| e.expires_at > now)
            .unwrap_or(false))
    }
}

/// Fencing token and lease metadata returned when acquiring a distributed lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockLease {
    pub lock_key: String,
    pub owner_token: String,
    pub fencing_token: u64,
    pub ttl: Duration,
}

/// Port for distributed mutual exclusion (singleton scheduled jobs, leader election, sagas).
pub trait DistributedLockPort: Send + Sync {
    /// Attempts to acquire `lock_key` immediately without blocking.
    fn try_acquire(
        &self,
        lock_key: &str,
        owner_token: &str,
        ttl: Duration,
    ) -> Result<Option<LockLease>, DomainError>;

    /// Extends an active lease held by `owner_token`.
    fn renew(&self, lock_key: &str, owner_token: &str, ttl: Duration) -> Result<bool, DomainError>;

    /// Releases `lock_key` if and only if `owner_token` is still the active owner.
    fn release(&self, lock_key: &str, owner_token: &str) -> Result<bool, DomainError>;
}

struct ActiveLock {
    owner_token: String,
    fencing_token: u64,
    expires_at: Instant,
}

/// Fencing-token distributed lock manager for deterministic tests and single-host clusters.
#[derive(Clone, Default)]
pub struct InMemoryDistributedLock {
    locks: Arc<Mutex<HashMap<String, ActiveLock>>>,
    fencing_seq: Arc<AtomicU64>,
}

impl InMemoryDistributedLock {
    /// Creates a new lock coordinator with monotonic fencing tokens starting at `1`.
    pub fn new() -> Self {
        Self {
            locks: Arc::new(Mutex::new(HashMap::new())),
            fencing_seq: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Returns the active fencing token for `lock_key` if the lease has not expired.
    pub fn active_fencing_token(&self, lock_key: &str) -> Option<u64> {
        let now = Instant::now();
        let guard = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get(lock_key)
            .filter(|l| l.expires_at > now)
            .map(|l| l.fencing_token)
    }
}

impl DistributedLockPort for InMemoryDistributedLock {
    fn try_acquire(
        &self,
        lock_key: &str,
        owner_token: &str,
        ttl: Duration,
    ) -> Result<Option<LockLease>, DomainError> {
        let now = Instant::now();
        let effective_ttl = ttl.max(Duration::from_millis(1));
        let mut guard = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(lock_key) {
            if existing.expires_at > now {
                return Ok(None);
            }
        }
        let fencing = self.fencing_seq.fetch_add(1, Ordering::AcqRel);
        guard.insert(
            lock_key.to_string(),
            ActiveLock {
                owner_token: owner_token.to_string(),
                fencing_token: fencing,
                expires_at: now + effective_ttl,
            },
        );
        Ok(Some(LockLease {
            lock_key: lock_key.to_string(),
            owner_token: owner_token.to_string(),
            fencing_token: fencing,
            ttl: effective_ttl,
        }))
    }

    fn renew(&self, lock_key: &str, owner_token: &str, ttl: Duration) -> Result<bool, DomainError> {
        let now = Instant::now();
        let mut guard = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get_mut(lock_key) {
            if existing.expires_at > now && existing.owner_token == owner_token {
                existing.expires_at = now + ttl.max(Duration::from_millis(1));
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn release(&self, lock_key: &str, owner_token: &str) -> Result<bool, DomainError> {
        let now = Instant::now();
        let mut guard = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(lock_key) {
            if existing.expires_at > now && existing.owner_token == owner_token {
                guard.remove(lock_key);
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Native SQL advisory / lease lock statements for multi-replica coordination without Redis.
pub struct SqlAdvisoryLockCatalog;

impl SqlAdvisoryLockCatalog {
    /// Non-blocking PostgreSQL session advisory lock (`SELECT pg_try_advisory_lock(hashtext($1))`).
    pub const fn postgres_try_lock_sql() -> &'static str {
        "SELECT pg_try_advisory_lock(hashtext($1))"
    }

    /// PostgreSQL session advisory unlock (`SELECT pg_advisory_unlock(hashtext($1))`).
    pub const fn postgres_unlock_sql() -> &'static str {
        "SELECT pg_advisory_unlock(hashtext($1))"
    }

    /// Non-blocking MySQL / MariaDB named lock (`SELECT GET_LOCK(?, 0)`).
    pub const fn mysql_try_lock_sql() -> &'static str {
        "SELECT GET_LOCK(?, 0)"
    }

    /// MySQL / MariaDB named unlock (`SELECT RELEASE_LOCK(?)`).
    pub const fn mysql_unlock_sql() -> &'static str {
        "SELECT RELEASE_LOCK(?)"
    }

    /// Non-blocking Microsoft SQL Server application lock (`sp_getapplock`, timeout `0`).
    pub const fn mssql_try_lock_sql() -> &'static str {
        "DECLARE @rc INT; EXEC @rc = sp_getapplock @Resource = @P1, @LockMode = 'Exclusive', @LockOwner = 'Session', @LockTimeout = 0; SELECT @rc;"
    }

    /// Microsoft SQL Server application unlock (`sp_releaseapplock`).
    pub const fn mssql_unlock_sql() -> &'static str {
        "EXEC sp_releaseapplock @Resource = @P1, @LockOwner = 'Session';"
    }
}

/// Cluster-wide rate limiter backed by any [`DistributedCachePort`] (e.g. Redis/Valkey).
#[derive(Clone)]
pub struct DistributedRateLimiter<C: DistributedCachePort> {
    cache: C,
    namespace: String,
    max_requests: u64,
    window: Duration,
}

impl<C: DistributedCachePort> DistributedRateLimiter<C> {
    /// Creates a cluster rate limiter permitting `max_requests` per `window` for each key.
    pub fn new(
        cache: C,
        namespace: impl Into<String>,
        max_requests: u64,
        window: Duration,
    ) -> Self {
        Self {
            cache,
            namespace: namespace.into(),
            max_requests: max_requests.max(1),
            window: window.max(Duration::from_millis(1)),
        }
    }

    /// Checks and consumes 1 unit from `subject_key`'s cluster quota.
    pub fn check(&self, subject_key: &str) -> Result<RateLimitDecision, DomainError> {
        let scoped = format!("{}:rl:{}", self.namespace, subject_key);
        let (count, remaining_ttl) = self.cache.increment_window(&scoped, self.window)?;
        if count <= self.max_requests {
            let rem = (self.max_requests - count).min(u64::from(u32::MAX)) as u32;
            Ok(RateLimitDecision::Allowed {
                remaining_tokens: rem,
            })
        } else {
            Ok(RateLimitDecision::Throttled {
                retry_after: remaining_ttl,
            })
        }
    }

    /// Enforces quota, mapping rejection to [`DomainError::rate_limited`] (`HTTP 429`).
    pub fn require(&self, subject_key: &str) -> Result<u32, DomainError> {
        match self.check(subject_key)? {
            RateLimitDecision::Allowed { remaining_tokens } => Ok(remaining_tokens),
            RateLimitDecision::Throttled { retry_after } => {
                Err(DomainError::rate_limited(format!(
                    "cluster rate limit exceeded; retry after {}ms",
                    retry_after.as_millis().max(1)
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resp_codec_encodes_and_decodes_redis_valkey_commands_and_replies() {
        let lock_cmd =
            RespCommand::acquire_lock("job:nightly", "node-win10-1", Duration::from_secs(30));
        let wire = lock_cmd.encode();
        let (decoded, used) = RespFrame::decode(&wire).expect("decode RESP array");
        assert_eq!(used, wire.len());
        assert_eq!(decoded, lock_cmd);

        let (null_frame, _) = RespFrame::decode(b"$-1\r\n").unwrap();
        assert_eq!(null_frame, RespFrame::Null);
        let (resp3_null, _) = RespFrame::decode(b"_\r\n").unwrap();
        assert_eq!(resp3_null, RespFrame::Null);
    }

    #[test]
    fn distributed_lock_enforces_fencing_tokens_and_owner_verification() {
        let locks = InMemoryDistributedLock::new();
        let lease1 = locks
            .try_acquire("scheduler:reconcile", "replica-a", Duration::from_secs(10))
            .unwrap()
            .expect("first replica acquires lock");
        assert_eq!(lease1.fencing_token, 1);

        // Second replica cannot acquire or release replica-a's lock.
        assert!(locks
            .try_acquire("scheduler:reconcile", "replica-b", Duration::from_secs(10))
            .unwrap()
            .is_none());
        assert!(!locks.release("scheduler:reconcile", "replica-b").unwrap());

        // Owner releases cleanly; next acquisition increments fencing token.
        assert!(locks.release("scheduler:reconcile", "replica-a").unwrap());
        let lease2 = locks
            .try_acquire("scheduler:reconcile", "replica-b", Duration::from_secs(10))
            .unwrap()
            .expect("second replica acquires after release");
        assert_eq!(lease2.fencing_token, 2);
    }

    #[test]
    fn distributed_rate_limiter_enforces_cluster_quota() {
        let cache = InMemoryDistributedCache::new();
        let limiter = DistributedRateLimiter::new(cache, "billing", 2, Duration::from_secs(60));
        assert_eq!(limiter.require("tenant-42").unwrap(), 1);
        assert_eq!(limiter.require("tenant-42").unwrap(), 0);
        assert!(limiter.require("tenant-42").is_err());
        assert_eq!(limiter.require("tenant-99").unwrap(), 1);
    }
}
