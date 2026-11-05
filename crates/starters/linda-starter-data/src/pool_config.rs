//! Unified, Windows-10-tuned connection pool configuration and lock-free pool
//! telemetry shared across SQLite, PostgreSQL, MySQL, MariaDB, MSSQL, and Oracle.

use crate::dialect::{DialectError, SqlDialect};
use linda_core::{parse_boolean, parse_duration, ConfigurationPropertiesError, Environment};
use std::fmt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Engine-agnostic connection pool parameters tuned for Windows 10 IOCP, NTFS,
/// and enterprise NAT/firewall connection lifetimes.
#[derive(Clone, PartialEq, Eq)]
pub struct DatabasePoolConfig {
    /// Target database URI, JDBC URL, or ADO.NET/TNS connection string.
    pub url: String,
    /// Upper bound of concurrent connections held by the pool (clamped to `>= 1`).
    pub max_connections: u32,
    /// Minimum warm connections retained in the pool.
    pub min_connections: u32,
    /// Maximum wait time when all connections are busy before failing fast.
    pub acquire_timeout: Duration,
    /// Time after which an idle connection beyond `min_connections` is closed.
    pub idle_timeout: Option<Duration>,
    /// Maximum total lifetime of a connection before proactive recycling.
    pub max_lifetime: Option<Duration>,
    /// Whether to validate socket/session health before handing out a connection.
    pub test_before_acquire: bool,
    /// Per-connection prepared statement LRU capacity.
    pub statement_cache_capacity: usize,
    /// Enables `PRAGMA journal_mode = WAL` and `synchronous = NORMAL` on file-backed SQLite.
    pub sqlite_wal: bool,
    /// Configures `PRAGMA busy_timeout` on SQLite to avoid `SQLITE_BUSY` lock errors on NTFS.
    pub sqlite_busy_timeout: Duration,
}

impl fmt::Debug for DatabasePoolConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabasePoolConfig")
            .field("url", &self.redacted_url())
            .field("max_connections", &self.max_connections)
            .field("min_connections", &self.min_connections)
            .field("acquire_timeout", &self.acquire_timeout)
            .field("idle_timeout", &self.idle_timeout)
            .field("max_lifetime", &self.max_lifetime)
            .field("test_before_acquire", &self.test_before_acquire)
            .field("statement_cache_capacity", &self.statement_cache_capacity)
            .field("sqlite_wal", &self.sqlite_wal)
            .field("sqlite_busy_timeout", &self.sqlite_busy_timeout)
            .finish()
    }
}

impl DatabasePoolConfig {
    /// Creates a production-ready pool configuration for `url`.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            max_connections: 10,
            min_connections: 1,
            acquire_timeout: Duration::from_secs(10),
            idle_timeout: Some(Duration::from_secs(600)),
            max_lifetime: Some(Duration::from_secs(1800)),
            test_before_acquire: true,
            statement_cache_capacity: 128,
            sqlite_wal: true,
            sqlite_busy_timeout: Duration::from_secs(5),
        }
    }

    /// Detects the [`SqlDialect`] implied by [`Self::url`].
    pub fn dialect(&self) -> Result<SqlDialect, DialectError> {
        SqlDialect::from_url(&self.url)
    }

    /// Returns [`Self::url`] with embedded passwords and secret parameters masked.
    pub fn redacted_url(&self) -> String {
        linda_core::redact_connection_url(&self.url)
    }

    /// Sets the maximum pool size (clamped to `>= 1`) and adjusts `min_connections` if needed.
    pub fn with_max_connections(mut self, max_connections: u32) -> Self {
        let clamped = max_connections.max(1);
        self.max_connections = clamped;
        if self.min_connections > clamped {
            self.min_connections = clamped;
        }
        self
    }

    /// Sets the minimum warm connections (clamped to `<= max_connections`).
    pub fn with_min_connections(mut self, min_connections: u32) -> Self {
        self.min_connections = min_connections.min(self.max_connections.max(1));
        self
    }

    /// Sets the connection acquisition timeout.
    pub const fn with_acquire_timeout(mut self, timeout: Duration) -> Self {
        self.acquire_timeout = timeout;
        self
    }

    /// Sets or disables the idle connection timeout.
    pub const fn with_idle_timeout(mut self, timeout: Option<Duration>) -> Self {
        self.idle_timeout = timeout;
        self
    }

    /// Sets or disables the maximum connection lifetime.
    pub const fn with_max_lifetime(mut self, lifetime: Option<Duration>) -> Self {
        self.max_lifetime = lifetime;
        self
    }

    /// Controls `test_before_acquire`.
    pub const fn with_test_before_acquire(mut self, enabled: bool) -> Self {
        self.test_before_acquire = enabled;
        self
    }

    /// Tunes `max_connections`, `min_connections`, and `sqlite_wal` using the
    /// detected [`linda_core::HardwareProfile`] and [`linda_core::WorkloadKind`].
    pub fn with_hardware_tuning(
        mut self,
        profile: &linda_core::HardwareProfile,
        workload: linda_core::WorkloadKind,
    ) -> Self {
        let plan = profile.recommend_tuning(workload);
        self.max_connections = plan.sql_pool_max_connections;
        self.min_connections = plan.sql_pool_min_connections;
        self.sqlite_wal = plan.sqlite_wal_recommended;
        self
    }

    /// Controls SQLite WAL mode on file-backed databases.
    pub const fn with_sqlite_wal(mut self, enabled: bool) -> Self {
        self.sqlite_wal = enabled;
        self
    }

    /// Loads `database.*` pool properties from a Linda [`Environment`].
    pub fn from_environment(
        environment: &Environment,
    ) -> Result<Self, ConfigurationPropertiesError> {
        let url = environment
            .get("database.url")
            .ok_or_else(|| ConfigurationPropertiesError::MissingProperty {
                key: "database.url".to_owned(),
            })?
            .to_owned();
        let mut config = Self::new(url);

        if let Some(raw) = read_prop(
            environment,
            "database.max-connections",
            "database.max_connections",
        ) {
            let max_conns = parse_u32("database.max-connections", raw)?;
            config = config.with_max_connections(max_conns);
        }
        if let Some(raw) = read_prop(
            environment,
            "database.min-connections",
            "database.min_connections",
        ) {
            let min_conns = parse_u32("database.min-connections", raw)?;
            config = config.with_min_connections(min_conns);
        }
        if let Some(raw) = read_prop(
            environment,
            "database.acquire-timeout",
            "database.acquire_timeout",
        ) {
            config.acquire_timeout = parse_dur("database.acquire-timeout", raw)?;
        }
        if let Some(raw) = read_prop(
            environment,
            "database.idle-timeout",
            "database.idle_timeout",
        ) {
            config.idle_timeout = parse_optional_dur("database.idle-timeout", raw)?;
        }
        if let Some(raw) = read_prop(
            environment,
            "database.max-lifetime",
            "database.max_lifetime",
        ) {
            config.max_lifetime = parse_optional_dur("database.max-lifetime", raw)?;
        }
        if let Some(raw) = read_prop(
            environment,
            "database.test-before-acquire",
            "database.test_before_acquire",
        ) {
            config.test_before_acquire = parse_bool_prop("database.test-before-acquire", raw)?;
        }
        if let Some(raw) = read_prop(
            environment,
            "database.statement-cache-capacity",
            "database.statement_cache_capacity",
        ) {
            config.statement_cache_capacity =
                usize::try_from(parse_u32("database.statement-cache-capacity", raw)?)
                    .unwrap_or(128);
        }
        if let Some(raw) = read_prop(environment, "database.sqlite-wal", "database.sqlite_wal") {
            config.sqlite_wal = parse_bool_prop("database.sqlite-wal", raw)?;
        }
        if let Some(raw) = read_prop(
            environment,
            "database.sqlite-busy-timeout",
            "database.sqlite_busy_timeout",
        ) {
            config.sqlite_busy_timeout = parse_dur("database.sqlite-busy-timeout", raw)?;
        }

        Ok(config)
    }

    /// Renders the SQLite connection initialization PRAGMAs for file-backed databases.
    pub fn sqlite_init_pragmas(&self) -> Vec<String> {
        let busy_ms = self
            .sqlite_busy_timeout
            .as_millis()
            .min(u128::from(u32::MAX));
        let mut pragmas = vec![
            "PRAGMA foreign_keys = ON;".to_owned(),
            format!("PRAGMA busy_timeout = {busy_ms};"),
        ];
        if self.sqlite_wal {
            pragmas.push("PRAGMA journal_mode = WAL;".to_owned());
            pragmas.push("PRAGMA synchronous = NORMAL;".to_owned());
        }
        pragmas
    }
}

fn read_prop<'a>(env: &'a Environment, kebab: &str, snake: &str) -> Option<&'a str> {
    env.get(kebab).or_else(|| env.get(snake))
}

fn parse_u32(key: &str, raw: &str) -> Result<u32, ConfigurationPropertiesError> {
    raw.trim()
        .parse::<u32>()
        .map_err(|_| ConfigurationPropertiesError::InvalidValue {
            key: key.to_owned(),
            expected: "u32",
            value: raw.to_owned(),
        })
}

fn parse_bool_prop(key: &str, raw: &str) -> Result<bool, ConfigurationPropertiesError> {
    parse_boolean(key, raw)
}

fn parse_dur(key: &str, raw: &str) -> Result<Duration, ConfigurationPropertiesError> {
    parse_duration(raw).map_err(|_| ConfigurationPropertiesError::InvalidValue {
        key: key.to_owned(),
        expected: "duration",
        value: raw.to_owned(),
    })
}

fn parse_optional_dur(
    key: &str,
    raw: &str,
) -> Result<Option<Duration>, ConfigurationPropertiesError> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed == "0" || trimmed == "0s" {
        return Ok(None);
    }
    parse_dur(key, trimmed).map(Some)
}

/// Point-in-time pool metrics snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolMetricsSnapshot {
    pub max_connections: u32,
    pub active_connections: u32,
    pub total_acquisitions: u64,
    pub acquire_timeouts: u64,
    pub health_failures: u64,
}

/// Lock-free atomic pool telemetry tracker used by native database adapters.
#[derive(Debug, Clone)]
pub struct PoolTelemetry {
    inner: Arc<PoolTelemetryInner>,
}

#[derive(Debug)]
struct PoolTelemetryInner {
    max_connections: u32,
    active_connections: AtomicU32,
    total_acquisitions: AtomicU64,
    acquire_timeouts: AtomicU64,
    health_failures: AtomicU64,
}

impl PoolTelemetry {
    /// Creates a new telemetry tracker for a pool capped at `max_connections`.
    pub fn new(max_connections: u32) -> Self {
        Self {
            inner: Arc::new(PoolTelemetryInner {
                max_connections: max_connections.max(1),
                active_connections: AtomicU32::new(0),
                total_acquisitions: AtomicU64::new(0),
                acquire_timeouts: AtomicU64::new(0),
                health_failures: AtomicU64::new(0),
            }),
        }
    }

    /// Records a successful slot checkout and returns an RAII guard that releases on drop.
    pub fn record_checkout(&self) -> PoolLeaseGuard {
        self.inner.active_connections.fetch_add(1, Ordering::AcqRel);
        self.inner
            .total_acquisitions
            .fetch_add(1, Ordering::Relaxed);
        PoolLeaseGuard {
            inner: Arc::clone(&self.inner),
        }
    }

    /// Records a pool acquisition timeout.
    pub fn record_timeout(&self) {
        self.inner.acquire_timeouts.fetch_add(1, Ordering::Relaxed);
    }

    /// Records a failed health check or ping probe.
    pub fn record_health_failure(&self) {
        self.inner.health_failures.fetch_add(1, Ordering::Relaxed);
    }

    /// Reads an atomic snapshot of current pool utilization.
    pub fn snapshot(&self) -> PoolMetricsSnapshot {
        PoolMetricsSnapshot {
            max_connections: self.inner.max_connections,
            active_connections: self.inner.active_connections.load(Ordering::Acquire),
            total_acquisitions: self.inner.total_acquisitions.load(Ordering::Relaxed),
            acquire_timeouts: self.inner.acquire_timeouts.load(Ordering::Relaxed),
            health_failures: self.inner.health_failures.load(Ordering::Relaxed),
        }
    }
}

/// RAII guard decrementing `active_connections` when a leased connection returns to the pool.
pub struct PoolLeaseGuard {
    inner: Arc<PoolTelemetryInner>,
}

impl Drop for PoolLeaseGuard {
    fn drop(&mut self) {
        self.inner.active_connections.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda_core::EnvironmentBuilder;

    #[test]
    fn binds_pool_config_from_environment_and_redacts_debug_output() {
        let env = EnvironmentBuilder::new()
            .property(
                "database.url",
                "oracle://system:MyS3cr3t@10.0.0.8:1521/FREEPDB1",
            )
            .property("database.max-connections", "24")
            .property("database.min-connections", "4")
            .property("database.acquire-timeout", "3s")
            .property("database.idle-timeout", "5m")
            .property("database.max-lifetime", "none")
            .property("database.sqlite-wal", "false")
            .build();

        let cfg = DatabasePoolConfig::from_environment(&env).expect("valid pool config");
        assert_eq!(cfg.dialect().unwrap(), SqlDialect::Oracle);
        assert_eq!(cfg.max_connections, 24);
        assert_eq!(cfg.min_connections, 4);
        assert_eq!(cfg.acquire_timeout, Duration::from_secs(3));
        assert_eq!(cfg.idle_timeout, Some(Duration::from_secs(300)));
        assert_eq!(cfg.max_lifetime, None);
        assert!(!cfg.sqlite_wal);

        let debug = format!("{cfg:?}");
        assert!(!debug.contains("MyS3cr3t"));
        assert!(debug.contains("****"));
    }

    #[test]
    fn sqlite_pragmas_enable_wal_and_busy_timeout_for_ntfs_concurrency() {
        let cfg = DatabasePoolConfig::new("sqlite://clinic.db?mode=rwc");
        let pragmas = cfg.sqlite_init_pragmas();
        assert!(pragmas.iter().any(|p| p.contains("journal_mode = WAL")));
        assert!(pragmas.iter().any(|p| p.contains("busy_timeout = 5000")));
    }

    #[test]
    fn pool_telemetry_tracks_active_leases_via_raii() {
        let telemetry = PoolTelemetry::new(8);
        {
            let _g1 = telemetry.record_checkout();
            let _g2 = telemetry.record_checkout();
            assert_eq!(telemetry.snapshot().active_connections, 2);
            assert_eq!(telemetry.snapshot().total_acquisitions, 2);
        }
        assert_eq!(telemetry.snapshot().active_connections, 0);
        assert_eq!(telemetry.snapshot().total_acquisitions, 2);
    }
}
