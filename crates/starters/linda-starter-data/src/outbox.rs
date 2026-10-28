//! Transactional Outbox & Idempotency Store primitives for reliable distributed
//! event publication and at-most-once command deduplication across all 6 SQL
//! dialects (`SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, `Oracle`).

use crate::dialect::{DialectError, SqlDialect};
use crate::migration_engine::fnv1a_64;
use linda_core::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ============================================================================
// 1. Transactional Outbox Pattern
// ============================================================================

/// Delivery lifecycle state of an [`OutboxMessage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboxStatus {
    Pending,
    Dispatched,
    DeadLetter,
}

impl OutboxStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Dispatched => "DISPATCHED",
            Self::DeadLetter => "DEAD_LETTER",
        }
    }
}

/// Durable domain event envelope staged alongside an aggregate mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxMessage {
    pub id: u64,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub event_type: String,
    pub payload_json: String,
    pub status: OutboxStatus,
    pub attempts: u32,
    pub last_error: Option<String>,
}

/// Generates dialect-native DDL and parameterized relay SQL for the outbox table
/// across `SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, and `Oracle`.
pub struct OutboxSqlCatalog;

impl OutboxSqlCatalog {
    pub fn create_table_ddl(dialect: SqlDialect, table: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" INTEGER PRIMARY KEY, \
                 \"aggregate_type\" TEXT NOT NULL, \
                 \"aggregate_id\" TEXT NOT NULL, \
                 \"event_type\" TEXT NOT NULL, \
                 \"payload_json\" TEXT NOT NULL, \
                 \"status\" TEXT NOT NULL DEFAULT 'PENDING', \
                 \"attempts\" INTEGER NOT NULL DEFAULT 0, \
                 \"last_error\" TEXT)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" BIGINT PRIMARY KEY, \
                 \"aggregate_type\" VARCHAR(128) NOT NULL, \
                 \"aggregate_id\" VARCHAR(256) NOT NULL, \
                 \"event_type\" VARCHAR(128) NOT NULL, \
                 \"payload_json\" JSONB NOT NULL, \
                 \"status\" VARCHAR(32) NOT NULL DEFAULT 'PENDING', \
                 \"attempts\" INTEGER NOT NULL DEFAULT 0, \
                 \"last_error\" TEXT)"
            ),
            SqlDialect::MySql => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `id` BIGINT NOT NULL PRIMARY KEY, \
                 `aggregate_type` VARCHAR(128) NOT NULL, \
                 `aggregate_id` VARCHAR(256) NOT NULL, \
                 `event_type` VARCHAR(128) NOT NULL, \
                 `payload_json` JSON NOT NULL, \
                 `status` VARCHAR(32) NOT NULL DEFAULT 'PENDING', \
                 `attempts` INT NOT NULL DEFAULT 0, \
                 `last_error` TEXT) ENGINE=InnoDB"
            ),
            SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `id` BIGINT NOT NULL PRIMARY KEY, \
                 `aggregate_type` VARCHAR(128) NOT NULL, \
                 `aggregate_id` VARCHAR(256) NOT NULL, \
                 `event_type` VARCHAR(128) NOT NULL, \
                 `payload_json` LONGTEXT NOT NULL CHECK (JSON_VALID(`payload_json`)), \
                 `status` VARCHAR(32) NOT NULL DEFAULT 'PENDING', \
                 `attempts` INT NOT NULL DEFAULT 0, \
                 `last_error` TEXT) ENGINE=InnoDB"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{q_table}', N'U') IS NULL \
                 CREATE TABLE {q_table} (\
                 [id] BIGINT NOT NULL PRIMARY KEY, \
                 [aggregate_type] NVARCHAR(128) NOT NULL, \
                 [aggregate_id] NVARCHAR(256) NOT NULL, \
                 [event_type] NVARCHAR(128) NOT NULL, \
                 [payload_json] NVARCHAR(MAX) NOT NULL CHECK (ISJSON([payload_json]) = 1), \
                 [status] NVARCHAR(32) NOT NULL DEFAULT N'PENDING', \
                 [attempts] INT NOT NULL DEFAULT 0, \
                 [last_error] NVARCHAR(MAX) NULL)"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {q_table} (\
                 \"id\" NUMBER(19) PRIMARY KEY, \
                 \"aggregate_type\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"aggregate_id\" VARCHAR2(256 CHAR) NOT NULL, \
                 \"event_type\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"payload_json\" CLOB NOT NULL CHECK (\"payload_json\" IS JSON), \
                 \"status\" VARCHAR2(32 CHAR) DEFAULT 'PENDING' NOT NULL, \
                 \"attempts\" NUMBER(10) DEFAULT 0 NOT NULL, \
                 \"last_error\" CLOB)"
            ),
        };
        Ok(ddl)
    }

    pub fn select_pending_batch_sql(
        dialect: SqlDialect,
        table: &str,
        batch_size: usize,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table)?;
        let q_id = dialect.quote_identifier("id")?;
        let q_status = dialect.quote_identifier("status")?;
        let limit = batch_size.max(1);
        let sql = match dialect {
            SqlDialect::Sqlite | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!(
                    "SELECT * FROM {q_table} WHERE {q_status} = 'PENDING' ORDER BY {q_id} ASC LIMIT {limit}"
                )
            }
            SqlDialect::Postgres => {
                format!(
                    "SELECT * FROM {q_table} WHERE {q_status} = 'PENDING' ORDER BY {q_id} ASC LIMIT {limit} FOR UPDATE SKIP LOCKED"
                )
            }
            SqlDialect::Mssql => {
                format!(
                    "SELECT TOP ({limit}) * FROM {q_table} WITH (UPDLOCK, READPAST) WHERE {q_status} = N'PENDING' ORDER BY {q_id} ASC"
                )
            }
            SqlDialect::Oracle => {
                format!(
                    "SELECT * FROM {q_table} WHERE {q_status} = 'PENDING' ORDER BY {q_id} ASC FETCH FIRST {limit} ROWS ONLY FOR UPDATE SKIP LOCKED"
                )
            }
        };
        Ok(sql)
    }
}

/// Thread-safe in-memory outbox relay store for tests and lightweight services.
#[derive(Default)]
pub struct InMemoryOutboxStore {
    next_id: std::sync::atomic::AtomicU64,
    messages: Mutex<BTreeMap<u64, OutboxMessage>>,
}

impl InMemoryOutboxStore {
    pub fn new() -> Self {
        Self {
            next_id: std::sync::atomic::AtomicU64::new(1),
            messages: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn enqueue(
        &self,
        aggregate_type: impl Into<String>,
        aggregate_id: impl Into<String>,
        event_type: impl Into<String>,
        payload_json: impl Into<String>,
    ) -> OutboxMessage {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let msg = OutboxMessage {
            id,
            aggregate_type: aggregate_type.into(),
            aggregate_id: aggregate_id.into(),
            event_type: event_type.into(),
            payload_json: payload_json.into(),
            status: OutboxStatus::Pending,
            attempts: 0,
            last_error: None,
        };
        self.messages
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, msg.clone());
        msg
    }

    pub fn fetch_pending(&self, batch_size: usize) -> Vec<OutboxMessage> {
        let guard = self.messages.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .values()
            .filter(|m| m.status == OutboxStatus::Pending)
            .take(batch_size.max(1))
            .cloned()
            .collect()
    }

    pub fn mark_dispatched(&self, id: u64) -> bool {
        let mut guard = self.messages.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(msg) = guard.get_mut(&id) {
            msg.status = OutboxStatus::Dispatched;
            msg.last_error = None;
            true
        } else {
            false
        }
    }

    pub fn record_failure(
        &self,
        id: u64,
        error: impl Into<String>,
        max_attempts: u32,
    ) -> Option<OutboxStatus> {
        let mut guard = self.messages.lock().unwrap_or_else(|e| e.into_inner());
        let msg = guard.get_mut(&id)?;
        msg.attempts = msg.attempts.saturating_add(1);
        msg.last_error = Some(error.into());
        if msg.attempts >= max_attempts.max(1) {
            msg.status = OutboxStatus::DeadLetter;
        }
        Some(msg.status)
    }
}

// ============================================================================
// 2. Idempotency Key Store (RFC-Style Payload Fingerprint Deduplication)
// ============================================================================

/// Outcome when checking or completing an idempotent command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdempotencyOutcome {
    /// Key has not been seen (or expired); caller should execute the use case and commit the result.
    Fresh,
    /// Key was already completed with an identical request payload; return cached response.
    Replayed {
        status_code: u16,
        response_body: String,
    },
}

struct StoredIdempotencyEntry {
    payload_hash: u64,
    status_code: u16,
    response_body: String,
    expires_at: Instant,
}

/// Bounded TTL idempotency store preventing duplicate mutations on network retries.
pub struct InMemoryIdempotencyStore {
    ttl: Duration,
    max_entries: usize,
    entries: Mutex<BTreeMap<String, StoredIdempotencyEntry>>,
}

impl InMemoryIdempotencyStore {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries: max_entries.max(16),
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn check(
        &self,
        key: &str,
        request_payload: &[u8],
    ) -> Result<IdempotencyOutcome, DomainError> {
        self.check_at(key, request_payload, Instant::now())
    }

    pub fn check_at(
        &self,
        key: &str,
        request_payload: &[u8],
        now: Instant,
    ) -> Result<IdempotencyOutcome, DomainError> {
        let hash = fnv1a_64(request_payload);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(key) {
            if now < existing.expires_at {
                if existing.payload_hash != hash {
                    return Err(DomainError::conflict(
                        "idempotency.payload_mismatch",
                        format!(
                            "Idempotency-Key `{key}` was already used with a different request payload"
                        ),
                    ));
                }
                return Ok(IdempotencyOutcome::Replayed {
                    status_code: existing.status_code,
                    response_body: existing.response_body.clone(),
                });
            }
            guard.remove(key);
        }
        Ok(IdempotencyOutcome::Fresh)
    }

    pub fn complete(
        &self,
        key: impl Into<String>,
        request_payload: &[u8],
        status_code: u16,
        response_body: impl Into<String>,
    ) {
        self.complete_at(
            key,
            request_payload,
            status_code,
            response_body,
            Instant::now(),
        );
    }

    pub fn complete_at(
        &self,
        key: impl Into<String>,
        request_payload: &[u8],
        status_code: u16,
        response_body: impl Into<String>,
        now: Instant,
    ) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, v| now < v.expires_at);
        if guard.len() >= self.max_entries {
            if let Some(first_key) = guard.keys().next().cloned() {
                guard.remove(&first_key);
            }
        }
        guard.insert(
            key.into(),
            StoredIdempotencyEntry {
                payload_hash: fnv1a_64(request_payload),
                status_code,
                response_body: response_body.into(),
                expires_at: now + self.ttl,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outbox_sql_catalog_generates_locking_queries_for_all_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl = OutboxSqlCatalog::create_table_ddl(dialect, "linda_outbox").unwrap();
            assert!(ddl.contains("linda_outbox"), "{dialect}: {ddl}");
            let select =
                OutboxSqlCatalog::select_pending_batch_sql(dialect, "linda_outbox", 25).unwrap();
            assert!(select.contains("PENDING"), "{dialect}: {select}");
        }
        let pg_sql =
            OutboxSqlCatalog::select_pending_batch_sql(SqlDialect::Postgres, "linda_outbox", 10)
                .unwrap();
        assert!(pg_sql.contains("FOR UPDATE SKIP LOCKED"));
        let mssql_sql =
            OutboxSqlCatalog::select_pending_batch_sql(SqlDialect::Mssql, "linda_outbox", 10)
                .unwrap();
        assert!(mssql_sql.contains("WITH (UPDLOCK, READPAST)"));
        let oracle_sql =
            OutboxSqlCatalog::select_pending_batch_sql(SqlDialect::Oracle, "linda_outbox", 10)
                .unwrap();
        assert!(oracle_sql.contains("FETCH FIRST 10 ROWS ONLY FOR UPDATE SKIP LOCKED"));
    }

    #[test]
    fn outbox_store_moves_messages_to_dispatched_or_dead_letter() {
        let store = InMemoryOutboxStore::new();
        let m1 = store.enqueue("Order", "101", "OrderCreated", "{\"total\":99}");
        let m2 = store.enqueue("Order", "102", "OrderCreated", "{\"total\":50}");
        assert_eq!(store.fetch_pending(10).len(), 2);

        assert!(store.mark_dispatched(m1.id));
        assert_eq!(store.fetch_pending(10).len(), 1);

        assert_eq!(
            store.record_failure(m2.id, "timeout", 2),
            Some(OutboxStatus::Pending)
        );
        assert_eq!(
            store.record_failure(m2.id, "timeout", 2),
            Some(OutboxStatus::DeadLetter)
        );
        assert!(store.fetch_pending(10).is_empty());
    }

    #[test]
    fn idempotency_store_replays_identical_payload_and_rejects_mismatch() {
        let store = InMemoryIdempotencyStore::new(Duration::from_secs(60), 32);
        let t0 = Instant::now();
        assert_eq!(
            store.check_at("idem-1", b"{\"amount\":100}", t0).unwrap(),
            IdempotencyOutcome::Fresh
        );
        store.complete_at("idem-1", b"{\"amount\":100}", 201, "{\"id\":7}", t0);

        assert_eq!(
            store
                .check_at("idem-1", b"{\"amount\":100}", t0 + Duration::from_secs(5))
                .unwrap(),
            IdempotencyOutcome::Replayed {
                status_code: 201,
                response_body: "{\"id\":7}".to_owned(),
            }
        );

        let conflict = store
            .check_at("idem-1", b"{\"amount\":999}", t0 + Duration::from_secs(5))
            .expect_err("mutated body with same key must conflict");
        assert_eq!(conflict.code(), "idempotency.payload_mismatch");

        assert_eq!(
            store
                .check_at("idem-1", b"{\"amount\":999}", t0 + Duration::from_secs(61))
                .unwrap(),
            IdempotencyOutcome::Fresh
        );
    }
}
