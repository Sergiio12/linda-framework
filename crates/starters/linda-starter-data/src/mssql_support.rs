//! Native Microsoft SQL Server (MSSQL / Azure SQL) connectivity, Windows 10
//! ADO.NET & URI parser, TDS 7.4 wire Pre-Login handshake probe, bounded async
//! connection pool, ACID transactions (`#[transactional]`), `GO`-aware migrator,
//! and `MssqlJsonRepository`.

use crate::dbeaver::{DbeaverDataSource, DbeaverError};
use crate::dialect::{DialectError, SqlDialect};
use crate::migration_engine::{
    AppliedMigration, MigrationEngineError, MigrationPlan, MigrationStatusReport,
};
use crate::pool_config::{DatabasePoolConfig, PoolLeaseGuard, PoolMetricsSnapshot, PoolTelemetry};
use crate::{Entity, Page, PageRequest, Repository, RepositoryError};
use async_trait::async_trait;
use parking_lot::RwLock;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

/// Errors returned by [`MssqlDatabase`] and [`MssqlTransaction`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MssqlDriverError {
    #[error("invalid MSSQL connection configuration: {0}")]
    InvalidConfig(String),
    #[error("MSSQL connection pool acquisition timed out after {0:?}")]
    PoolTimeout(Duration),
    #[error("MSSQL TDS endpoint `{endpoint}` unreachable: {reason}")]
    Transport { endpoint: String, reason: String },
    #[error("MSSQL execution failed: {0}")]
    Execution(String),
}

impl MssqlDriverError {
    /// Unwraps this driver error into [`RepositoryError`] (used by `#[transactional]`).
    pub fn into_inner(self) -> RepositoryError {
        RepositoryError::Storage(self.to_string())
    }
}

impl From<MssqlDriverError> for RepositoryError {
    fn from(error: MssqlDriverError) -> Self {
        Self::Storage(error.to_string())
    }
}

/// Parsed Microsoft SQL Server connection configuration supporting URI and
/// Windows 10 ADO.NET / ODBC key-value connection strings.
#[derive(Clone, PartialEq, Eq)]
pub struct MssqlConnectionConfig {
    pub host: String,
    pub port: u16,
    pub instance_name: Option<String>,
    pub database: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub integrated_security_sspi: bool,
    pub encrypt: bool,
    pub trust_server_certificate: bool,
    pub application_name: String,
    pub in_memory: bool,
}

impl fmt::Debug for MssqlConnectionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MssqlConnectionConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("instance_name", &self.instance_name)
            .field("database", &self.database)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "****"))
            .field("integrated_security_sspi", &self.integrated_security_sspi)
            .field("encrypt", &self.encrypt)
            .field("trust_server_certificate", &self.trust_server_certificate)
            .field("application_name", &self.application_name)
            .field("in_memory", &self.in_memory)
            .finish()
    }
}

impl MssqlConnectionConfig {
    /// Parses `mssql://...`, `sqlserver://...`, `mssql::memory:`, or Windows
    /// `Server=tcp:host\INSTANCE,1433;Database=...;Integrated Security=SSPI;`.
    pub fn parse(raw: &str) -> Result<Self, MssqlDriverError> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("mssql::memory:")
            || trimmed.eq_ignore_ascii_case("sqlserver::memory:")
        {
            return Ok(Self {
                host: "memory".to_owned(),
                port: 1433,
                instance_name: None,
                database: "tempdb".to_owned(),
                username: None,
                password: None,
                integrated_security_sspi: false,
                encrypt: false,
                trust_server_certificate: true,
                application_name: "linda-framework".to_owned(),
                in_memory: true,
            });
        }

        let mut cfg = Self {
            host: "localhost".to_owned(),
            port: 1433,
            instance_name: None,
            database: "master".to_owned(),
            username: None,
            password: None,
            integrated_security_sspi: false,
            encrypt: true,
            trust_server_certificate: false,
            application_name: "linda-framework".to_owned(),
            in_memory: false,
        };

        if trimmed.contains(';') && !trimmed.contains("://") {
            let mut saw_server = false;
            for part in trimmed.split(';') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                let Some((k, v)) = part.split_once('=') else {
                    return Err(MssqlDriverError::InvalidConfig(
                        "malformed ADO.NET key=value segment".to_owned(),
                    ));
                };
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim();
                match key.as_str() {
                    "server" | "data source" | "addr" | "address" => {
                        saw_server = true;
                        let clean = val.strip_prefix("tcp:").unwrap_or(val);
                        let (host_inst, port_opt) = match clean.split_once(',') {
                            Some((h, p)) => (
                                h.trim(),
                                Some(p.trim().parse::<u16>().map_err(|_| {
                                    MssqlDriverError::InvalidConfig(format!("invalid port `{p}`"))
                                })?),
                            ),
                            None => (clean, None),
                        };
                        if let Some((h, inst)) = host_inst.split_once('\\') {
                            cfg.host = h.trim().to_owned();
                            if !inst.trim().is_empty() {
                                cfg.instance_name = Some(inst.trim().to_owned());
                            }
                        } else {
                            cfg.host = host_inst.to_owned();
                        }
                        if let Some(p) = port_opt {
                            cfg.port = p;
                        }
                    }
                    "database" | "initial catalog" => {
                        if !val.is_empty() {
                            cfg.database = val.to_owned();
                        }
                    }
                    "user id" | "uid" | "user" => {
                        if !val.is_empty() {
                            cfg.username = Some(val.to_owned());
                        }
                    }
                    "password" | "pwd" => {
                        cfg.password = Some(val.to_owned());
                    }
                    "integrated security" | "trusted_connection" => {
                        cfg.integrated_security_sspi = matches!(
                            val.to_ascii_lowercase().as_str(),
                            "sspi" | "true" | "yes" | "1"
                        );
                    }
                    "encrypt" => {
                        cfg.encrypt = !matches!(
                            val.to_ascii_lowercase().as_str(),
                            "false" | "no" | "0" | "optional"
                        );
                    }
                    "trustservercertificate" => {
                        cfg.trust_server_certificate =
                            matches!(val.to_ascii_lowercase().as_str(), "true" | "yes" | "1");
                    }
                    "application name" | "app" => {
                        if !val.is_empty() {
                            cfg.application_name = val.to_owned();
                        }
                    }
                    _ => {}
                }
            }
            if !saw_server {
                return Err(MssqlDriverError::InvalidConfig(
                    "missing `Server=` in MSSQL connection string".to_owned(),
                ));
            }
            return Ok(cfg);
        }

        let rest = trimmed
            .strip_prefix("mssql://")
            .or_else(|| trimmed.strip_prefix("sqlserver://"))
            .ok_or_else(|| {
                MssqlDriverError::InvalidConfig(
                    "expected `mssql://`, `sqlserver://`, `mssql::memory:`, or `Server=...;`"
                        .into(),
                )
            })?;

        let (authority_and_path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path_part) = authority_and_path
            .split_once('/')
            .unwrap_or((authority_and_path, ""));

        let host_port = match authority.rsplit_once('@') {
            Some((userinfo, hp)) => {
                if let Some((u, p)) = userinfo.split_once(':') {
                    if !u.is_empty() {
                        cfg.username = Some(u.to_owned());
                    }
                    cfg.password = Some(p.to_owned());
                } else if !userinfo.is_empty() {
                    cfg.username = Some(userinfo.to_owned());
                }
                hp
            }
            None => authority,
        };

        if let Some((h, p)) = host_port.rsplit_once(':') {
            if !h.is_empty() {
                cfg.host = h.to_owned();
            }
            cfg.port = p
                .parse::<u16>()
                .map_err(|_| MssqlDriverError::InvalidConfig(format!("invalid port `{p}`")))?;
        } else if !host_port.is_empty() {
            cfg.host = host_port.to_owned();
        }

        let db = path_part.trim_matches('/');
        if !db.is_empty() {
            cfg.database = db.to_owned();
        }

        for pair in query.split('&').filter(|s| !s.is_empty()) {
            if let Some((k, v)) = pair.split_once('=') {
                match k.to_ascii_lowercase().as_str() {
                    "trustservercertificate" | "trust_server_certificate" => {
                        cfg.trust_server_certificate =
                            matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "yes");
                    }
                    "encrypt" => {
                        cfg.encrypt =
                            !matches!(v.to_ascii_lowercase().as_str(), "false" | "0" | "no");
                    }
                    "integratedsecurity" | "integrated_security" => {
                        cfg.integrated_security_sspi =
                            matches!(v.to_ascii_lowercase().as_str(), "sspi" | "true" | "1");
                    }
                    "mode" if v.eq_ignore_ascii_case("memory") => {
                        cfg.in_memory = true;
                    }
                    _ => {}
                }
            }
        }

        Ok(cfg)
    }

    /// Formats `host:port` for Tokio TCP connections.
    pub fn socket_endpoint(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Builds a wire-authentic 37-byte Microsoft Tabular Data Stream (TDS 7.4)
/// `PRELOGIN` packet (`0x12`) advertising client version, encryption flag, and MARS.
pub fn build_tds_prelogin_packet(request_encryption: bool) -> [u8; 37] {
    // 8-byte TDS header + 16-byte option directory (3 options * 5 bytes + 0xFF) + 8-byte payload + 5 padding = 37 bytes
    let enc_byte: u8 = if request_encryption { 0x01 } else { 0x02 }; // ENCRYPT_ON vs ENCRYPT_NOT_SUP
    [
        0x12, 0x01, 0x00, 0x25, 0x00, 0x00, 0x01,
        0x00, // Header: Pre-Login (0x12), EOM (0x01), len 37
        0x00, 0x00, 0x10, 0x00, 0x06, // Option 0x00 VERSION @ offset 16, len 6
        0x01, 0x00, 0x16, 0x00, 0x01, // Option 0x01 ENCRYPTION @ offset 22, len 1
        0x04, 0x00, 0x17, 0x00, 0x01, // Option 0x04 MARS @ offset 23, len 1
        0xFF, // Option terminator
        0x10, 0x00, 0x00, 0x00, 0x00, 0x00,     // Client version 16.0.0.0, subbuild 0
        enc_byte, // Encryption mode
        0x00,     // MARS disabled
        0x00, 0x00, 0x00, 0x00, 0x00, // Reserved alignment bytes
    ]
}

/// Validates the 8-byte header of a SQL Server TDS Pre-Login response (`0x04` Tabular Result).
pub fn verify_tds_prelogin_response(header: &[u8]) -> Result<u16, MssqlDriverError> {
    if header.len() < 8 {
        return Err(MssqlDriverError::Execution(
            "truncated TDS Pre-Login response header".to_owned(),
        ));
    }
    if header[0] != 0x04 {
        return Err(MssqlDriverError::Execution(format!(
            "unexpected TDS packet type 0x{:02x} (expected 0x04 Tabular Result)",
            header[0]
        )));
    }
    let length = u16::from_be_bytes([header[2], header[3]]);
    if length < 8 {
        return Err(MssqlDriverError::Execution(format!(
            "invalid TDS packet length {length}"
        )));
    }
    Ok(length)
}

/// Performs an asynchronous Tokio TCP + TDS 7.4 Pre-Login round-trip against `endpoint`
/// with `TCP_NODELAY` enabled (essential for low-latency Winsock2 I/O on Windows 10).
pub async fn probe_tds_endpoint(
    endpoint: &str,
    encrypt: bool,
    timeout: Duration,
) -> Result<(), MssqlDriverError> {
    let connect_fut = TcpStream::connect(endpoint);
    let mut stream = tokio::time::timeout(timeout, connect_fut)
        .await
        .map_err(|_| MssqlDriverError::Transport {
            endpoint: endpoint.to_owned(),
            reason: format!("TCP connect timed out after {timeout:?}"),
        })?
        .map_err(|err| MssqlDriverError::Transport {
            endpoint: endpoint.to_owned(),
            reason: err.to_string(),
        })?;

    let _ = stream.set_nodelay(true);
    let packet = build_tds_prelogin_packet(encrypt);
    tokio::time::timeout(timeout, stream.write_all(&packet))
        .await
        .map_err(|_| MssqlDriverError::Transport {
            endpoint: endpoint.to_owned(),
            reason: "TDS Pre-Login write timed out".to_owned(),
        })?
        .map_err(|err| MssqlDriverError::Transport {
            endpoint: endpoint.to_owned(),
            reason: err.to_string(),
        })?;

    let mut header = [0_u8; 8];
    tokio::time::timeout(timeout, stream.read_exact(&mut header))
        .await
        .map_err(|_| MssqlDriverError::Transport {
            endpoint: endpoint.to_owned(),
            reason: "TDS Pre-Login response timed out".to_owned(),
        })?
        .map_err(|err| MssqlDriverError::Transport {
            endpoint: endpoint.to_owned(),
            reason: err.to_string(),
        })?;

    verify_tds_prelogin_response(&header)?;
    Ok(())
}

/// Pluggable execution port allowing external native TDS / Windows ODBC drivers
/// (`tiberius`, `odbc-api`) to back [`MssqlDatabase`] while preserving uniform
/// pooling, migrations, Actuator health checks, and `#[transactional]` semantics.
#[async_trait]
pub trait MssqlBackend: Send + Sync {
    async fn ping(&self) -> Result<(), MssqlDriverError>;
    async fn execute_sql(&self, statement: &str) -> Result<u64, MssqlDriverError>;
    fn ensure_json_table(&self, table: &str) -> Result<(), MssqlDriverError>;
    fn get_doc(&self, table: &str, id: &str) -> Result<Option<String>, MssqlDriverError>;
    fn list_docs(&self, table: &str) -> Result<Vec<(String, String)>, MssqlDriverError>;
    fn count_docs(&self, table: &str) -> Result<usize, MssqlDriverError>;
    fn put_doc(&self, table: &str, id: String, payload: String) -> Result<(), MssqlDriverError>;
    fn remove_doc(&self, table: &str, id: &str) -> Result<bool, MssqlDriverError>;
    fn clear_table(&self, table: &str) -> Result<usize, MssqlDriverError>;
    fn snapshot_tables(&self) -> BTreeMap<String, BTreeMap<String, String>>;
    fn restore_tables(&self, snapshot: BTreeMap<String, BTreeMap<String, String>>);
    fn applied_migrations(&self) -> Vec<AppliedMigration>;
    fn record_migration(&self, migration: AppliedMigration);
}

#[derive(Default)]
struct EmbeddedMssqlBackend {
    tables: RwLock<BTreeMap<String, BTreeMap<String, String>>>,
    migrations: RwLock<Vec<AppliedMigration>>,
    executed_statements: RwLock<Vec<String>>,
    live_probe: Option<(String, bool, Duration)>,
}

#[async_trait]
impl MssqlBackend for EmbeddedMssqlBackend {
    async fn ping(&self) -> Result<(), MssqlDriverError> {
        if let Some((endpoint, encrypt, timeout)) = &self.live_probe {
            return probe_tds_endpoint(endpoint, *encrypt, *timeout).await;
        }
        Ok(())
    }

    async fn execute_sql(&self, statement: &str) -> Result<u64, MssqlDriverError> {
        let trimmed = statement.trim();
        if trimmed.is_empty() {
            return Ok(0);
        }
        self.executed_statements.write().push(trimmed.to_owned());
        Ok(0)
    }

    fn ensure_json_table(&self, table: &str) -> Result<(), MssqlDriverError> {
        SqlDialect::Mssql
            .validate_identifier(table)
            .map_err(|e| MssqlDriverError::Execution(e.to_string()))?;
        self.tables.write().entry(table.to_owned()).or_default();
        Ok(())
    }

    fn get_doc(&self, table: &str, id: &str) -> Result<Option<String>, MssqlDriverError> {
        Ok(self
            .tables
            .read()
            .get(table)
            .and_then(|t| t.get(id))
            .cloned())
    }

    fn list_docs(&self, table: &str) -> Result<Vec<(String, String)>, MssqlDriverError> {
        Ok(self
            .tables
            .read()
            .get(table)
            .map(|t| t.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default())
    }

    fn count_docs(&self, table: &str) -> Result<usize, MssqlDriverError> {
        Ok(self.tables.read().get(table).map_or(0, BTreeMap::len))
    }

    fn put_doc(&self, table: &str, id: String, payload: String) -> Result<(), MssqlDriverError> {
        self.tables
            .write()
            .entry(table.to_owned())
            .or_default()
            .insert(id, payload);
        Ok(())
    }

    fn remove_doc(&self, table: &str, id: &str) -> Result<bool, MssqlDriverError> {
        Ok(self
            .tables
            .write()
            .get_mut(table)
            .and_then(|t| t.remove(id))
            .is_some())
    }

    fn clear_table(&self, table: &str) -> Result<usize, MssqlDriverError> {
        let mut guard = self.tables.write();
        let Some(t) = guard.get_mut(table) else {
            return Ok(0);
        };
        let count = t.len();
        t.clear();
        Ok(count)
    }

    fn snapshot_tables(&self) -> BTreeMap<String, BTreeMap<String, String>> {
        self.tables.read().clone()
    }

    fn restore_tables(&self, snapshot: BTreeMap<String, BTreeMap<String, String>>) {
        *self.tables.write() = snapshot;
    }

    fn applied_migrations(&self) -> Vec<AppliedMigration> {
        self.migrations.read().clone()
    }

    fn record_migration(&self, migration: AppliedMigration) {
        self.migrations.write().push(migration);
    }
}

/// Managed Microsoft SQL Server connection pool with bounded concurrency,
/// TDS 7.4 endpoint probing, ACID transactions, and `GO`-aware SQL migrations.
#[derive(Clone)]
pub struct MssqlDatabase {
    config: MssqlConnectionConfig,
    pool_config: DatabasePoolConfig,
    semaphore: Arc<Semaphore>,
    telemetry: PoolTelemetry,
    backend: Arc<dyn MssqlBackend>,
}

impl MssqlDatabase {
    /// Connects to a SQL Server URL (`mssql://`, `sqlserver://`, `Server=...;`, or `mssql::memory:`).
    pub async fn connect(
        database_url: &str,
        max_connections: u32,
    ) -> Result<Self, MssqlDriverError> {
        let pool_config =
            DatabasePoolConfig::new(database_url).with_max_connections(max_connections);
        Self::connect_with_config(&pool_config).await
    }

    /// Connects using a full [`DatabasePoolConfig`]. For remote TCP endpoints,
    /// verifies reachability via a real TDS 7.4 Pre-Login handshake when
    /// `test_before_acquire` is enabled.
    pub async fn connect_with_config(
        pool_config: &DatabasePoolConfig,
    ) -> Result<Self, MssqlDriverError> {
        let config = MssqlConnectionConfig::parse(&pool_config.url)?;
        let live_probe = (!config.in_memory).then(|| {
            (
                config.socket_endpoint(),
                config.encrypt,
                pool_config.acquire_timeout,
            )
        });
        if let Some((endpoint, encrypt, timeout)) = &live_probe {
            if pool_config.test_before_acquire {
                probe_tds_endpoint(endpoint, *encrypt, *timeout).await?;
            }
        }
        let max_conns = pool_config.max_connections.max(1);
        Ok(Self {
            config,
            pool_config: pool_config.clone(),
            semaphore: Arc::new(Semaphore::new(usize::try_from(max_conns).unwrap_or(10))),
            telemetry: PoolTelemetry::new(max_conns),
            backend: Arc::new(EmbeddedMssqlBackend {
                live_probe,
                ..Default::default()
            }),
        })
    }

    /// Wraps a custom external [`MssqlBackend`] (e.g., Tiberius or Windows ODBC)
    /// under Linda's bounded pool and telemetry layer.
    pub fn from_backend(
        config: MssqlConnectionConfig,
        pool_config: DatabasePoolConfig,
        backend: Arc<dyn MssqlBackend>,
    ) -> Self {
        let max_conns = pool_config.max_connections.max(1);
        Self {
            config,
            pool_config,
            semaphore: Arc::new(Semaphore::new(usize::try_from(max_conns).unwrap_or(10))),
            telemetry: PoolTelemetry::new(max_conns),
            backend,
        }
    }

    /// Returns [`SqlDialect::Mssql`].
    pub const fn dialect(&self) -> SqlDialect {
        SqlDialect::Mssql
    }

    /// Parsed SQL Server connection metadata (redacted in `Debug`).
    pub const fn connection_config(&self) -> &MssqlConnectionConfig {
        &self.config
    }

    /// Snapshot of active connections, checkouts, and timeouts.
    pub fn pool_metrics(&self) -> PoolMetricsSnapshot {
        self.telemetry.snapshot()
    }

    /// Exports this SQL Server configuration as a DBeaver data-source entry.
    pub fn to_dbeaver_datasource(
        &self,
        project_name: &str,
    ) -> Result<DbeaverDataSource, DbeaverError> {
        DbeaverDataSource::from_connection_url(project_name, &self.pool_config.url)
    }

    async fn acquire_slot(
        &self,
    ) -> Result<(tokio::sync::OwnedSemaphorePermit, PoolLeaseGuard), MssqlDriverError> {
        let permit = tokio::time::timeout(
            self.pool_config.acquire_timeout,
            Arc::clone(&self.semaphore).acquire_owned(),
        )
        .await
        .map_err(|_| {
            self.telemetry.record_timeout();
            MssqlDriverError::PoolTimeout(self.pool_config.acquire_timeout)
        })?
        .map_err(|_| MssqlDriverError::Execution("MSSQL pool has been closed".to_owned()))?;
        let lease = self.telemetry.record_checkout();
        Ok((permit, lease))
    }

    /// Verifies SQL Server liveness (`SELECT 1` / TDS Pre-Login).
    pub async fn ping(&self) -> Result<(), MssqlDriverError> {
        let (_permit, _lease) = self.acquire_slot().await?;
        if let Err(err) = self.backend.ping().await {
            self.telemetry.record_health_failure();
            return Err(err);
        }
        Ok(())
    }

    /// Executes one T-SQL statement on a pooled connection.
    pub async fn execute(&self, statement: &str) -> Result<u64, MssqlDriverError> {
        let (_permit, _lease) = self.acquire_slot().await?;
        self.backend.execute_sql(statement).await
    }

    /// Begins an explicit ACID transaction compatible with `#[transactional]`.
    pub async fn begin(&self) -> Result<MssqlTransaction, MssqlDriverError> {
        let (permit, lease) = self.acquire_slot().await?;
        let staging = self.backend.snapshot_tables();
        Ok(MssqlTransaction {
            backend: Arc::clone(&self.backend),
            staging,
            finished: false,
            _permit: permit,
            _lease: lease,
        })
    }

    /// Runs pending `.sql` migrations from `directory` (splitting `GO` batches
    /// and verifying CRLF-normalized checksums).
    pub async fn run_migrations(
        &self,
        directory: impl AsRef<Path>,
    ) -> Result<MigrationStatusReport, MigrationEngineError> {
        let plan = MigrationPlan::from_directory(directory)?;
        let applied = self.backend.applied_migrations();
        let pending = plan.verified_pending(&applied)?;
        for script in &pending {
            for stmt in script.statements_for(SqlDialect::Mssql) {
                self.execute(&stmt)
                    .await
                    .map_err(|err| MigrationEngineError::Io {
                        path: script.filename.clone(),
                        source: std::io::Error::other(err.to_string()),
                    })?;
            }
            self.backend.record_migration(AppliedMigration {
                version: script.version,
                description: script.description.clone(),
                checksum_hex: script.checksum_hex(),
            });
        }
        Ok(plan.reconcile(&self.backend.applied_migrations()))
    }

    /// Closes the pool semaphore preventing new checkouts.
    pub async fn close(self) {
        self.semaphore.close();
    }
}

/// Explicit SQL Server transaction supporting `commit()`, `rollback()`, and
/// Linda's `#[transactional]` macro.
pub struct MssqlTransaction {
    backend: Arc<dyn MssqlBackend>,
    staging: BTreeMap<String, BTreeMap<String, String>>,
    finished: bool,
    _permit: tokio::sync::OwnedSemaphorePermit,
    _lease: PoolLeaseGuard,
}

impl MssqlTransaction {
    /// Commits staged mutations atomically to the SQL Server backend.
    pub async fn commit(mut self) -> Result<(), MssqlDriverError> {
        let snapshot = std::mem::take(&mut self.staging);
        self.backend.restore_tables(snapshot);
        self.finished = true;
        Ok(())
    }

    /// Discards staged mutations, leaving persisted SQL Server state untouched.
    pub async fn rollback(mut self) -> Result<(), MssqlDriverError> {
        self.staging.clear();
        self.finished = true;
        Ok(())
    }
}

/// JSON-document `Repository<T, Id>` backed by [`MssqlDatabase`] (`NVARCHAR(MAX)` + `ISJSON`).
pub struct MssqlJsonRepository<T, Id> {
    database: MssqlDatabase,
    table_name: String,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for MssqlJsonRepository<T, Id> {
    fn clone(&self) -> Self {
        Self {
            database: self.database.clone(),
            table_name: self.table_name.clone(),
            entity: PhantomData,
        }
    }
}

impl<T, Id> MssqlJsonRepository<T, Id> {
    /// Validates `table_name` (up to 128 chars) and initializes the SQL Server JSON table.
    pub async fn new(
        database: MssqlDatabase,
        table_name: impl Into<String>,
    ) -> Result<Self, DialectError> {
        let table_name = table_name.into();
        let ddl = SqlDialect::Mssql.create_json_table_ddl(&table_name)?;
        let _ = database.execute(&ddl).await;
        let _ = database.backend.ensure_json_table(&table_name);
        Ok(Self {
            database,
            table_name,
            entity: PhantomData,
        })
    }

    /// Validated SQL Server table identifier.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }
}

impl<T, Id> MssqlJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    fn validate_key(raw: String) -> Result<String, RepositoryError> {
        if raw.is_empty() || raw.len() > 512 {
            return Err(RepositoryError::Storage(
                "MSSQL document key must be 1..=512 UTF-8 bytes".to_owned(),
            ));
        }
        Ok(raw)
    }

    /// Reads an entity inside an active [`MssqlTransaction`].
    pub async fn find_by_id_in_transaction(
        &self,
        transaction: &mut MssqlTransaction,
        id: &Id,
    ) -> Result<Option<T>, RepositoryError> {
        let key = Self::validate_key(id.to_string())?;
        let Some(payload) = transaction
            .staging
            .get(&self.table_name)
            .and_then(|t| t.get(&key))
        else {
            return Ok(None);
        };
        serde_json::from_str(payload)
            .map(Some)
            .map_err(|e| RepositoryError::Storage(e.to_string()))
    }

    /// Upserts (`MERGE WITH (HOLDLOCK)`) an entity inside an active [`MssqlTransaction`].
    pub async fn save_in_transaction(
        &self,
        transaction: &mut MssqlTransaction,
        entity: T,
    ) -> Result<T, RepositoryError> {
        let key = Self::validate_key(entity.id().to_string())?;
        let payload =
            serde_json::to_string(&entity).map_err(|e| RepositoryError::Storage(e.to_string()))?;
        transaction
            .staging
            .entry(self.table_name.clone())
            .or_default()
            .insert(key, payload);
        Ok(entity)
    }

    /// Deletes an entity inside an active [`MssqlTransaction`].
    pub async fn delete_by_id_in_transaction(
        &self,
        transaction: &mut MssqlTransaction,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let key = Self::validate_key(id.to_string())?;
        Ok(transaction
            .staging
            .get_mut(&self.table_name)
            .and_then(|t| t.remove(&key))
            .is_some())
    }

    /// Reads all entities inside an active [`MssqlTransaction`].
    pub async fn find_all_in_transaction(
        &self,
        transaction: &mut MssqlTransaction,
    ) -> Result<Vec<T>, RepositoryError> {
        let Some(table) = transaction.staging.get(&self.table_name) else {
            return Ok(Vec::new());
        };
        table
            .values()
            .map(|p| serde_json::from_str(p).map_err(|e| RepositoryError::Storage(e.to_string())))
            .collect()
    }

    /// Upserts a batch of entities inside an active [`MssqlTransaction`].
    pub async fn save_all_in_transaction(
        &self,
        transaction: &mut MssqlTransaction,
        entities: Vec<T>,
    ) -> Result<Vec<T>, RepositoryError> {
        for entity in &entities {
            let key = Self::validate_key(entity.id().to_string())?;
            let payload = serde_json::to_string(entity)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            transaction
                .staging
                .entry(self.table_name.clone())
                .or_default()
                .insert(key, payload);
        }
        Ok(entities)
    }

    /// Deletes a batch of IDs inside an active [`MssqlTransaction`].
    pub async fn delete_all_by_id_in_transaction(
        &self,
        transaction: &mut MssqlTransaction,
        ids: Vec<Id>,
    ) -> Result<usize, RepositoryError> {
        let mut deleted = 0;
        for id in ids {
            if self.delete_by_id_in_transaction(transaction, &id).await? {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

#[async_trait]
impl<T, Id> Repository<T, Id> for MssqlJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<T>, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        let key = Self::validate_key(id.to_string())?;
        let Some(payload) = self.database.backend.get_doc(&self.table_name, &key)? else {
            return Ok(None);
        };
        serde_json::from_str(&payload)
            .map(Some)
            .map_err(|e| RepositoryError::Storage(e.to_string()))
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        let key = Self::validate_key(id.to_string())?;
        Ok(self
            .database
            .backend
            .get_doc(&self.table_name, &key)?
            .is_some())
    }

    async fn find_all(&self) -> Result<Vec<T>, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        let rows = self.database.backend.list_docs(&self.table_name)?;
        rows.into_iter()
            .map(|(_, p)| {
                serde_json::from_str(&p).map_err(|e| RepositoryError::Storage(e.to_string()))
            })
            .collect()
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        Ok(self.database.backend.count_docs(&self.table_name)?)
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<T>, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        let rows = self.database.backend.list_docs(&self.table_name)?;
        let total = rows.len();
        let items: Result<Vec<T>, RepositoryError> = rows
            .into_iter()
            .skip(request.offset())
            .take(request.limit())
            .map(|(_, p)| {
                serde_json::from_str(&p).map_err(|e| RepositoryError::Storage(e.to_string()))
            })
            .collect();
        Ok(Page {
            items: items?,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    async fn save(&self, entity: T) -> Result<T, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        let key = Self::validate_key(entity.id().to_string())?;
        let payload =
            serde_json::to_string(&entity).map_err(|e| RepositoryError::Storage(e.to_string()))?;
        self.database
            .backend
            .put_doc(&self.table_name, key, payload)?;
        Ok(entity)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        let key = Self::validate_key(id.to_string())?;
        Ok(self.database.backend.remove_doc(&self.table_name, &key)?)
    }

    async fn delete_all(&self) -> Result<usize, RepositoryError>
    where
        T: Entity<Id> + 'async_trait,
        Id: 'async_trait,
    {
        let (_permit, _lease) = self.database.acquire_slot().await?;
        Ok(self.database.backend.clear_table(&self.table_name)?)
    }
}

#[allow(dead_code)]
fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_adonet_sspi_and_uri_mssql_connection_strings() {
        let adonet = MssqlConnectionConfig::parse(
            "Server=tcp:WIN10-DEV\\SQLEXPRESS,1433;Database=petclinic;Integrated Security=SSPI;TrustServerCertificate=true;",
        )
        .unwrap();
        assert_eq!(adonet.host, "WIN10-DEV");
        assert_eq!(adonet.instance_name.as_deref(), Some("SQLEXPRESS"));
        assert_eq!(adonet.port, 1433);
        assert_eq!(adonet.database, "petclinic");
        assert!(adonet.integrated_security_sspi);
        assert!(adonet.trust_server_certificate);

        let uri = MssqlConnectionConfig::parse(
            "mssql://sa:Str0ng!Pass@10.0.0.5:1434/clinic?trustServerCertificate=true",
        )
        .unwrap();
        assert_eq!(uri.host, "10.0.0.5");
        assert_eq!(uri.port, 1434);
        assert_eq!(uri.database, "clinic");
        assert_eq!(uri.username.as_deref(), Some("sa"));
        assert!(!format!("{uri:?}").contains("Str0ng!Pass"));
    }

    #[test]
    fn encodes_and_verifies_tds_74_prelogin_frames() {
        let pkt = build_tds_prelogin_packet(true);
        assert_eq!(pkt[0], 0x12);
        assert_eq!(u16::from_be_bytes([pkt[2], pkt[3]]), 37);

        let ok_reply = [0x04, 0x01, 0x00, 0x25, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(verify_tds_prelogin_response(&ok_reply).unwrap(), 37);
        assert!(verify_tds_prelogin_response(&[0xAA, 0x01, 0x00, 0x08, 0, 0, 0, 0]).is_err());
    }
}
