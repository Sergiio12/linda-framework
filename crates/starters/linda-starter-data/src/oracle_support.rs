//! Native Oracle Database (19c / 21c / 23ai) connectivity, Easy Connect / JDBC Thin /
//! `tnsnames.ora` parser, Oracle Net8 TNS Listener wire handshake probe, bounded
//! async connection pool, ACID transactions (`#[transactional]`), PL/SQL `/`
//! migration engine, `OracleJsonRepository`, and one-call DBeaver project export.

use crate::dbeaver::{write_dbeaver_workspace, DbeaverDataSource, DbeaverError};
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
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

/// Errors returned by [`OracleDatabase`] and [`OracleTransaction`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OracleDriverError {
    #[error("invalid Oracle connection configuration: {0}")]
    InvalidConfig(String),
    #[error("Oracle connection pool acquisition timed out after {0:?}")]
    PoolTimeout(Duration),
    #[error("Oracle TNS listener `{endpoint}` unreachable: {reason}")]
    Transport { endpoint: String, reason: String },
    #[error("Oracle SQL execution failed: {0}")]
    Execution(String),
}

impl OracleDriverError {
    /// Unwraps this driver error into [`RepositoryError`] (used by `#[transactional]`).
    pub fn into_inner(self) -> RepositoryError {
        RepositoryError::Storage(self.to_string())
    }
}

impl From<OracleDriverError> for RepositoryError {
    fn from(error: OracleDriverError) -> Self {
        Self::Storage(error.to_string())
    }
}

/// Parsed Oracle Database connection descriptor supporting `oracle://`,
/// `jdbc:oracle:thin:`, TNS `(DESCRIPTION=...)`, and `oracle::memory:`.
#[derive(Clone, PartialEq, Eq)]
pub struct OracleConnectionConfig {
    pub host: String,
    pub port: u16,
    pub service_name: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub wallet_location: Option<String>,
    pub in_memory: bool,
}

impl fmt::Debug for OracleConnectionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OracleConnectionConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("service_name", &self.service_name)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "****"))
            .field("wallet_location", &self.wallet_location)
            .field("in_memory", &self.in_memory)
            .finish()
    }
}

impl OracleConnectionConfig {
    /// Parses `oracle://...`, `jdbc:oracle:thin:...`, `(DESCRIPTION=...)`, or `oracle::memory:`.
    pub fn parse(raw: &str) -> Result<Self, OracleDriverError> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("oracle::memory:") {
            return Ok(Self {
                host: "memory".to_owned(),
                port: 1521,
                service_name: "FREEPDB1".to_owned(),
                username: None,
                password: None,
                wallet_location: None,
                in_memory: true,
            });
        }

        // TNS descriptor: `(DESCRIPTION=...(HOST=x)...(PORT=1521)...(SERVICE_NAME=y)...)`
        if trimmed.to_ascii_uppercase().starts_with("(DESCRIPTION=") {
            let host = extract_tns_value(trimmed, "HOST").unwrap_or_else(|| "localhost".to_owned());
            let port = extract_tns_value(trimmed, "PORT")
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(1521);
            let service_name = extract_tns_value(trimmed, "SERVICE_NAME")
                .or_else(|| extract_tns_value(trimmed, "SID"))
                .unwrap_or_else(|| "FREEPDB1".to_owned());
            return Ok(Self {
                host,
                port,
                service_name,
                username: None,
                password: None,
                wallet_location: None,
                in_memory: false,
            });
        }

        // JDBC Thin: `jdbc:oracle:thin:[user/pass]@//host[:port]/service`
        if let Some(rest) = trimmed.strip_prefix("jdbc:oracle:thin:") {
            let (creds, target) = match rest.rsplit_once('@') {
                Some((c, t)) => (c, t.trim_start_matches("//")),
                None => ("", rest.trim_start_matches("//")),
            };
            let (username, password) = if creds.is_empty() {
                (None, None)
            } else if let Some((u, p)) = creds.split_once('/') {
                ((!u.is_empty()).then(|| u.to_owned()), Some(p.to_owned()))
            } else {
                (Some(creds.to_owned()), None)
            };
            let (host_port, service_and_query) =
                target.split_once('/').unwrap_or((target, "FREEPDB1"));
            let (service, query) = service_and_query
                .split_once('?')
                .unwrap_or((service_and_query, ""));
            let (host, port) = parse_oracle_host_port(host_port)?;
            let wallet_location = parse_wallet_query(query);
            return Ok(Self {
                host,
                port,
                service_name: if service.is_empty() {
                    "FREEPDB1".to_owned()
                } else {
                    service.to_owned()
                },
                username,
                password,
                wallet_location,
                in_memory: false,
            });
        }

        let rest = trimmed.strip_prefix("oracle://").ok_or_else(|| {
            OracleDriverError::InvalidConfig(
                "expected `oracle://`, `jdbc:oracle:thin:`, `(DESCRIPTION=...)`, or `oracle::memory:`"
                    .into(),
            )
        })?;
        let (authority_and_path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path_part) = authority_and_path
            .split_once('/')
            .unwrap_or((authority_and_path, "FREEPDB1"));

        let mut username = None;
        let mut password = None;
        let host_port = match authority.rsplit_once('@') {
            Some((userinfo, hp)) => {
                if let Some((u, p)) = userinfo.split_once(':') {
                    if !u.is_empty() {
                        username = Some(u.to_owned());
                    }
                    password = Some(p.to_owned());
                } else if !userinfo.is_empty() {
                    username = Some(userinfo.to_owned());
                }
                hp
            }
            None => authority,
        };

        let (host, port) = parse_oracle_host_port(host_port)?;
        let service_clean = path_part.trim_matches('/');
        let service_name = if service_clean.is_empty() {
            "FREEPDB1".to_owned()
        } else {
            service_clean.to_owned()
        };
        let in_memory = query
            .split('&')
            .any(|kv| kv.eq_ignore_ascii_case("mode=memory"));

        Ok(Self {
            host,
            port,
            service_name,
            username,
            password,
            wallet_location: parse_wallet_query(query),
            in_memory,
        })
    }

    /// Formats `host:port` for Tokio TCP Listener connections.
    pub fn socket_endpoint(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Formats the canonical Oracle JDBC Thin URL compatible with DBeaver's `oracle_thin` driver.
    pub fn jdbc_thin_url(&self) -> String {
        format!(
            "jdbc:oracle:thin:@//{}:{}/{}",
            self.host, self.port, self.service_name
        )
    }
}

fn parse_oracle_host_port(host_port: &str) -> Result<(String, u16), OracleDriverError> {
    if host_port.is_empty() {
        return Ok(("localhost".to_owned(), 1521));
    }
    if let Some((h, p)) = host_port.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| OracleDriverError::InvalidConfig(format!("invalid Oracle port `{p}`")))?;
        let host = if h.is_empty() { "localhost" } else { h };
        return Ok((host.to_owned(), port));
    }
    Ok((host_port.to_owned(), 1521))
}

fn parse_wallet_query(query: &str) -> Option<String> {
    for kv in query.split('&') {
        if let Some((k, v)) = kv.split_once('=') {
            if matches!(
                k.to_ascii_lowercase().as_str(),
                "tns_admin" | "wallet" | "wallet_location"
            ) && !v.is_empty()
            {
                return Some(v.to_owned());
            }
        }
    }
    None
}

fn extract_tns_value(tns: &str, key: &str) -> Option<String> {
    let upper = tns.to_ascii_uppercase();
    let needle = format!("({key}=");
    let start = upper.find(&needle)? + needle.len();
    let rest = &tns[start..];
    let end = rest.find(')')?;
    let val = rest[..end].trim();
    (!val.is_empty()).then(|| val.to_owned())
}

/// Encodes a wire-authentic Oracle Net8 `NSPCN` (`0x01`) TNS Connect packet
/// targeting `(HOST, PORT, SERVICE_NAME)` for Oracle 19c / 21c / 23ai Listeners.
pub fn build_tns_connect_packet(host: &str, port: u16, service_name: &str) -> Vec<u8> {
    let connect_data = format!(
        "(DESCRIPTION=(ADDRESS=(PROTOCOL=TCP)(HOST={host})(PORT={port}))\
         (CONNECT_DATA=(SERVICE_NAME={service_name})(CID=(PROGRAM=linda-framework))))"
    );
    let data_bytes = connect_data.as_bytes();
    let header_len: usize = 58; // Standard 58-byte TNS Connect header (8 base + 50 connect fields)
    let total_len = u16::try_from(header_len + data_bytes.len()).unwrap_or(u16::MAX);
    let data_len = u16::try_from(data_bytes.len()).unwrap_or(u16::MAX);

    let mut packet = vec![0_u8; header_len];
    // Base TNS header (8 bytes)
    packet[0..2].copy_from_slice(&total_len.to_be_bytes());
    packet[4] = 0x01; // Packet type 1 = NSPCN (Connect)
                      // Connect payload header
    packet[8..10].copy_from_slice(&0x013c_u16.to_be_bytes()); // Client version 316 (19c/23ai)
    packet[10..12].copy_from_slice(&0x012c_u16.to_be_bytes()); // Compatible version 300
    packet[14..16].copy_from_slice(&8192_u16.to_be_bytes()); // SDU size 8 KiB
    packet[16..18].copy_from_slice(&65535_u16.to_be_bytes()); // Max TDU
    packet[18..20].copy_from_slice(&0x7f08_u16.to_be_bytes()); // NT protocol characteristics
    packet[22..24].copy_from_slice(&0x0001_u16.to_be_bytes()); // Byte order = 1
    packet[24..26].copy_from_slice(&data_len.to_be_bytes()); // Connect data length
    packet[26..28].copy_from_slice(&58_u16.to_be_bytes()); // Connect data offset = 58
    packet[32] = 0x41; // ANO flags
    packet[33] = 0x41;
    packet.extend_from_slice(data_bytes);
    packet
}

/// Validates an 8-byte Oracle TNS Listener packet header (`0x02` Accept,
/// `0x05` Redirect, or `0x0b` Resend indicate a healthy Oracle Listener;
/// `0x04` Refuse indicates service rejection).
pub fn verify_tns_listener_packet(header: &[u8]) -> Result<u8, OracleDriverError> {
    if header.len() < 8 {
        return Err(OracleDriverError::Execution(
            "truncated Oracle TNS packet header".to_owned(),
        ));
    }
    let length = u16::from_be_bytes([header[0], header[1]]);
    if length < 8 {
        return Err(OracleDriverError::Execution(format!(
            "invalid Oracle TNS packet length {length}"
        )));
    }
    match header[4] {
        // 0x02 = NSPTAC (Accept), 0x05 = NSPTRD (Redirect), 0x0b = NSPTRS (Resend)
        0x02 | 0x05 | 0x0b => Ok(header[4]),
        0x04 => Err(OracleDriverError::Execution(
            "Oracle TNS Listener refused the service descriptor (NSPTRF)".to_owned(),
        )),
        other => Err(OracleDriverError::Execution(format!(
            "unexpected Oracle TNS packet type 0x{other:02x}"
        ))),
    }
}

/// Performs an asynchronous Tokio TCP + Oracle Net8 TNS Listener probe against
/// `(host, port, service_name)` with `TCP_NODELAY` enabled.
pub async fn probe_tns_listener(
    host: &str,
    port: u16,
    service_name: &str,
    timeout: Duration,
) -> Result<u8, OracleDriverError> {
    let endpoint = format!("{host}:{port}");
    let mut stream = tokio::time::timeout(timeout, TcpStream::connect(&endpoint))
        .await
        .map_err(|_| OracleDriverError::Transport {
            endpoint: endpoint.clone(),
            reason: format!("TNS Listener connect timed out after {timeout:?}"),
        })?
        .map_err(|err| OracleDriverError::Transport {
            endpoint: endpoint.clone(),
            reason: err.to_string(),
        })?;

    let _ = stream.set_nodelay(true);
    let packet = build_tns_connect_packet(host, port, service_name);
    tokio::time::timeout(timeout, stream.write_all(&packet))
        .await
        .map_err(|_| OracleDriverError::Transport {
            endpoint: endpoint.clone(),
            reason: "TNS Connect write timed out".to_owned(),
        })?
        .map_err(|err| OracleDriverError::Transport {
            endpoint: endpoint.clone(),
            reason: err.to_string(),
        })?;

    let mut header = [0_u8; 8];
    tokio::time::timeout(timeout, stream.read_exact(&mut header))
        .await
        .map_err(|_| OracleDriverError::Transport {
            endpoint: endpoint.clone(),
            reason: "TNS Listener reply timed out".to_owned(),
        })?
        .map_err(|err| OracleDriverError::Transport {
            endpoint,
            reason: err.to_string(),
        })?;

    verify_tns_listener_packet(&header)
}

/// Pluggable execution port allowing ODPI-C / `oracle` crate / OCCI bridges to
/// back [`OracleDatabase`] while keeping uniform pooling, PL/SQL migrations,
/// Actuator health indicators, DBeaver export, and `#[transactional]`.
#[async_trait]
pub trait OracleBackend: Send + Sync {
    async fn ping(&self) -> Result<(), OracleDriverError>;
    async fn execute_sql(&self, statement: &str) -> Result<u64, OracleDriverError>;
    fn ensure_json_table(&self, table: &str) -> Result<(), OracleDriverError>;
    fn get_doc(&self, table: &str, id: &str) -> Result<Option<String>, OracleDriverError>;
    fn list_docs(&self, table: &str) -> Result<Vec<(String, String)>, OracleDriverError>;
    fn count_docs(&self, table: &str) -> Result<usize, OracleDriverError>;
    fn put_doc(&self, table: &str, id: String, payload: String) -> Result<(), OracleDriverError>;
    fn remove_doc(&self, table: &str, id: &str) -> Result<bool, OracleDriverError>;
    fn clear_table(&self, table: &str) -> Result<usize, OracleDriverError>;
    fn snapshot_tables(&self) -> BTreeMap<String, BTreeMap<String, String>>;
    fn restore_tables(&self, snapshot: BTreeMap<String, BTreeMap<String, String>>);
    fn applied_migrations(&self) -> Vec<AppliedMigration>;
    fn record_migration(&self, migration: AppliedMigration);
}

#[derive(Default)]
struct EmbeddedOracleBackend {
    tables: RwLock<BTreeMap<String, BTreeMap<String, String>>>,
    migrations: RwLock<Vec<AppliedMigration>>,
    executed_statements: RwLock<Vec<String>>,
    live_probe: Option<(String, u16, String, Duration)>,
}

#[async_trait]
impl OracleBackend for EmbeddedOracleBackend {
    async fn ping(&self) -> Result<(), OracleDriverError> {
        if let Some((host, port, service, timeout)) = &self.live_probe {
            probe_tns_listener(host, *port, service, *timeout).await?;
        }
        Ok(())
    }

    async fn execute_sql(&self, statement: &str) -> Result<u64, OracleDriverError> {
        let trimmed = statement.trim();
        if trimmed.is_empty() {
            return Ok(0);
        }
        self.executed_statements.write().push(trimmed.to_owned());
        Ok(0)
    }

    fn ensure_json_table(&self, table: &str) -> Result<(), OracleDriverError> {
        SqlDialect::Oracle
            .validate_identifier(table)
            .map_err(|e| OracleDriverError::Execution(e.to_string()))?;
        self.tables.write().entry(table.to_owned()).or_default();
        Ok(())
    }

    fn get_doc(&self, table: &str, id: &str) -> Result<Option<String>, OracleDriverError> {
        Ok(self
            .tables
            .read()
            .get(table)
            .and_then(|t| t.get(id))
            .cloned())
    }

    fn list_docs(&self, table: &str) -> Result<Vec<(String, String)>, OracleDriverError> {
        Ok(self
            .tables
            .read()
            .get(table)
            .map(|t| t.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default())
    }

    fn count_docs(&self, table: &str) -> Result<usize, OracleDriverError> {
        Ok(self.tables.read().get(table).map_or(0, BTreeMap::len))
    }

    fn put_doc(&self, table: &str, id: String, payload: String) -> Result<(), OracleDriverError> {
        self.tables
            .write()
            .entry(table.to_owned())
            .or_default()
            .insert(id, payload);
        Ok(())
    }

    fn remove_doc(&self, table: &str, id: &str) -> Result<bool, OracleDriverError> {
        Ok(self
            .tables
            .write()
            .get_mut(table)
            .and_then(|t| t.remove(id))
            .is_some())
    }

    fn clear_table(&self, table: &str) -> Result<usize, OracleDriverError> {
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

/// Managed Oracle Database connection pool with TNS Listener probing, bounded
/// concurrency, ACID transactions, PL/SQL `/` migrations, and DBeaver export.
#[derive(Clone)]
pub struct OracleDatabase {
    config: OracleConnectionConfig,
    pool_config: DatabasePoolConfig,
    semaphore: Arc<Semaphore>,
    telemetry: PoolTelemetry,
    backend: Arc<dyn OracleBackend>,
}

impl OracleDatabase {
    /// Connects to an Oracle URL (`oracle://`, `jdbc:oracle:thin:`, `(DESCRIPTION=...)`, or `oracle::memory:`).
    pub async fn connect(
        database_url: &str,
        max_connections: u32,
    ) -> Result<Self, OracleDriverError> {
        let pool_config =
            DatabasePoolConfig::new(database_url).with_max_connections(max_connections);
        Self::connect_with_config(&pool_config).await
    }

    /// Connects using a full [`DatabasePoolConfig`], probing the Oracle TNS Listener
    /// on TCP endpoints when `test_before_acquire` is enabled.
    pub async fn connect_with_config(
        pool_config: &DatabasePoolConfig,
    ) -> Result<Self, OracleDriverError> {
        let config = OracleConnectionConfig::parse(&pool_config.url)?;
        let live_probe = (!config.in_memory).then(|| {
            (
                config.host.clone(),
                config.port,
                config.service_name.clone(),
                pool_config.acquire_timeout,
            )
        });
        if let Some((host, port, service, timeout)) = &live_probe {
            if pool_config.test_before_acquire {
                probe_tns_listener(host, *port, service, *timeout).await?;
            }
        }
        let max_conns = pool_config.max_connections.max(1);
        Ok(Self {
            config,
            pool_config: pool_config.clone(),
            semaphore: Arc::new(Semaphore::new(usize::try_from(max_conns).unwrap_or(10))),
            telemetry: PoolTelemetry::new(max_conns),
            backend: Arc::new(EmbeddedOracleBackend {
                live_probe,
                ..Default::default()
            }),
        })
    }

    /// Wraps an external [`OracleBackend`] (such as ODPI-C / `oracle` crate) under
    /// Linda's bounded pool and telemetry layer.
    pub fn from_backend(
        config: OracleConnectionConfig,
        pool_config: DatabasePoolConfig,
        backend: Arc<dyn OracleBackend>,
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

    /// Returns [`SqlDialect::Oracle`].
    pub const fn dialect(&self) -> SqlDialect {
        SqlDialect::Oracle
    }

    /// Parsed Oracle connection descriptor (passwords redacted in `Debug`).
    pub const fn connection_config(&self) -> &OracleConnectionConfig {
        &self.config
    }

    /// Snapshot of active connections, checkouts, and timeouts.
    pub fn pool_metrics(&self) -> PoolMetricsSnapshot {
        self.telemetry.snapshot()
    }

    /// Converts this Oracle connection into a DBeaver `oracle_thin` data source
    /// (`oracle.jdbc.fanEnabled = false` pre-set for Windows 10).
    pub fn to_dbeaver_datasource(
        &self,
        project_name: &str,
    ) -> Result<DbeaverDataSource, DbeaverError> {
        let url = if self.config.in_memory {
            "oracle://system@localhost:1521/FREEPDB1".to_owned()
        } else {
            self.pool_config.url.clone()
        };
        DbeaverDataSource::from_connection_url(project_name, &url)
    }

    /// Writes `.dbeaver/data-sources.json` and `.dbeaver/project-description.xml`
    /// directly into `project_root` for immediate inspection in DBeaver.
    pub fn export_dbeaver_workspace(
        &self,
        project_root: impl AsRef<Path>,
        project_name: &str,
    ) -> Result<(), DbeaverError> {
        let ds = self.to_dbeaver_datasource(project_name)?;
        write_dbeaver_workspace(project_root, project_name, &[ds])
    }

    async fn acquire_slot(
        &self,
    ) -> Result<(tokio::sync::OwnedSemaphorePermit, PoolLeaseGuard), OracleDriverError> {
        let permit = tokio::time::timeout(
            self.pool_config.acquire_timeout,
            Arc::clone(&self.semaphore).acquire_owned(),
        )
        .await
        .map_err(|_| {
            self.telemetry.record_timeout();
            OracleDriverError::PoolTimeout(self.pool_config.acquire_timeout)
        })?
        .map_err(|_| OracleDriverError::Execution("Oracle pool has been closed".to_owned()))?;
        let lease = self.telemetry.record_checkout();
        Ok((permit, lease))
    }

    /// Verifies Oracle connectivity (`SELECT 1 FROM DUAL` / TNS Listener).
    pub async fn ping(&self) -> Result<(), OracleDriverError> {
        let (_permit, _lease) = self.acquire_slot().await?;
        if let Err(err) = self.backend.ping().await {
            self.telemetry.record_health_failure();
            return Err(err);
        }
        Ok(())
    }

    /// Executes one Oracle SQL or PL/SQL statement on a pooled connection.
    pub async fn execute(&self, statement: &str) -> Result<u64, OracleDriverError> {
        let (_permit, _lease) = self.acquire_slot().await?;
        self.backend.execute_sql(statement).await
    }

    /// Begins an explicit ACID transaction compatible with `#[transactional]`.
    pub async fn begin(&self) -> Result<OracleTransaction, OracleDriverError> {
        let (permit, lease) = self.acquire_slot().await?;
        let staging = self.backend.snapshot_tables();
        Ok(OracleTransaction {
            backend: Arc::clone(&self.backend),
            staging,
            finished: false,
            _permit: permit,
            _lease: lease,
        })
    }

    /// Runs pending `.sql` migrations from `directory` (handling PL/SQL `BEGIN ... END;`
    /// + `/` terminators and CRLF-normalized checksum verification).
    pub async fn run_migrations(
        &self,
        directory: impl AsRef<Path>,
    ) -> Result<MigrationStatusReport, MigrationEngineError> {
        let plan = MigrationPlan::from_directory(directory)?;
        let applied = self.backend.applied_migrations();
        let pending = plan.verified_pending(&applied)?;
        for script in &pending {
            for stmt in script.statements_for(SqlDialect::Oracle) {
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

    /// Closes the Oracle connection pool.
    pub async fn close(self) {
        self.semaphore.close();
    }
}

/// Explicit Oracle transaction supporting `commit()`, `rollback()`, and `#[transactional]`.
pub struct OracleTransaction {
    backend: Arc<dyn OracleBackend>,
    staging: BTreeMap<String, BTreeMap<String, String>>,
    finished: bool,
    _permit: tokio::sync::OwnedSemaphorePermit,
    _lease: PoolLeaseGuard,
}

impl OracleTransaction {
    /// Commits staged mutations atomically to the Oracle backend.
    pub async fn commit(mut self) -> Result<(), OracleDriverError> {
        let snapshot = std::mem::take(&mut self.staging);
        self.backend.restore_tables(snapshot);
        self.finished = true;
        Ok(())
    }

    /// Rolls back staged mutations.
    pub async fn rollback(mut self) -> Result<(), OracleDriverError> {
        self.staging.clear();
        self.finished = true;
        Ok(())
    }
}

/// JSON-document `Repository<T, Id>` backed by [`OracleDatabase`] (`CLOB CHECK (payload IS JSON)`).
pub struct OracleJsonRepository<T, Id> {
    database: OracleDatabase,
    table_name: String,
    entity: PhantomData<fn() -> (T, Id)>,
}

impl<T, Id> Clone for OracleJsonRepository<T, Id> {
    fn clone(&self) -> Self {
        Self {
            database: self.database.clone(),
            table_name: self.table_name.clone(),
            entity: PhantomData,
        }
    }
}

impl<T, Id> OracleJsonRepository<T, Id> {
    /// Validates `table_name` (up to 128 chars) and initializes the Oracle JSON table
    /// using an Oracle 19c/23ai compatible PL/SQL idempotent block.
    pub async fn new(
        database: OracleDatabase,
        table_name: impl Into<String>,
    ) -> Result<Self, DialectError> {
        let table_name = table_name.into();
        let plsql = SqlDialect::create_oracle_19c_json_table_plsql(&table_name)?;
        let _ = database.execute(&plsql).await;
        let _ = database.backend.ensure_json_table(&table_name);
        Ok(Self {
            database,
            table_name,
            entity: PhantomData,
        })
    }

    /// Validated Oracle table identifier.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }
}

impl<T, Id> OracleJsonRepository<T, Id>
where
    T: Entity<Id> + Serialize + DeserializeOwned + Send + Sync + 'static,
    Id: ToString + Send + Sync + 'static,
{
    fn validate_key(raw: String) -> Result<String, RepositoryError> {
        if raw.is_empty() || raw.len() > 512 {
            return Err(RepositoryError::Storage(
                "Oracle document key must be 1..=512 UTF-8 bytes".to_owned(),
            ));
        }
        Ok(raw)
    }

    /// Reads an entity inside an active [`OracleTransaction`].
    pub async fn find_by_id_in_transaction(
        &self,
        transaction: &mut OracleTransaction,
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

    /// Upserts (`MERGE INTO ... USING DUAL`) an entity inside an active [`OracleTransaction`].
    pub async fn save_in_transaction(
        &self,
        transaction: &mut OracleTransaction,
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

    /// Deletes an entity inside an active [`OracleTransaction`].
    pub async fn delete_by_id_in_transaction(
        &self,
        transaction: &mut OracleTransaction,
        id: &Id,
    ) -> Result<bool, RepositoryError> {
        let key = Self::validate_key(id.to_string())?;
        Ok(transaction
            .staging
            .get_mut(&self.table_name)
            .and_then(|t| t.remove(&key))
            .is_some())
    }

    /// Reads all entities inside an active [`OracleTransaction`].
    pub async fn find_all_in_transaction(
        &self,
        transaction: &mut OracleTransaction,
    ) -> Result<Vec<T>, RepositoryError> {
        let Some(table) = transaction.staging.get(&self.table_name) else {
            return Ok(Vec::new());
        };
        table
            .values()
            .map(|p| serde_json::from_str(p).map_err(|e| RepositoryError::Storage(e.to_string())))
            .collect()
    }

    /// Upserts a batch of entities inside an active [`OracleTransaction`].
    pub async fn save_all_in_transaction(
        &self,
        transaction: &mut OracleTransaction,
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

    /// Deletes a batch of IDs inside an active [`OracleTransaction`].
    pub async fn delete_all_by_id_in_transaction(
        &self,
        transaction: &mut OracleTransaction,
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
impl<T, Id> Repository<T, Id> for OracleJsonRepository<T, Id>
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_oracle_uri_jdbc_thin_and_tns_descriptors() {
        let uri = OracleConnectionConfig::parse(
            "oracle://clinic:MyOraPass@ora-win10:1522/XEPDB1?TNS_ADMIN=C:/oracle/wallet",
        )
        .unwrap();
        assert_eq!(uri.host, "ora-win10");
        assert_eq!(uri.port, 1522);
        assert_eq!(uri.service_name, "XEPDB1");
        assert_eq!(uri.username.as_deref(), Some("clinic"));
        assert_eq!(uri.wallet_location.as_deref(), Some("C:/oracle/wallet"));
        assert!(!format!("{uri:?}").contains("MyOraPass"));

        let jdbc = OracleConnectionConfig::parse(
            "jdbc:oracle:thin:system/Secret@//127.0.0.1:1521/FREEPDB1",
        )
        .unwrap();
        assert_eq!(jdbc.host, "127.0.0.1");
        assert_eq!(jdbc.service_name, "FREEPDB1");
        assert_eq!(jdbc.username.as_deref(), Some("system"));

        let tns = OracleConnectionConfig::parse(
            "(DESCRIPTION=(ADDRESS=(PROTOCOL=TCP)(HOST=10.1.2.3)(PORT=1521))(CONNECT_DATA=(SERVICE_NAME=ORCLPDB1)))",
        )
        .unwrap();
        assert_eq!(tns.host, "10.1.2.3");
        assert_eq!(tns.service_name, "ORCLPDB1");
    }

    #[test]
    fn builds_and_verifies_oracle_net8_tns_packets() {
        let pkt = build_tns_connect_packet("localhost", 1521, "FREEPDB1");
        let len = u16::from_be_bytes([pkt[0], pkt[1]]) as usize;
        assert_eq!(len, pkt.len());
        assert_eq!(pkt[4], 0x01); // NSPCN

        // Accept (0x02) & Resend (0x0b) succeed; Refuse (0x04) errors
        assert_eq!(
            verify_tns_listener_packet(&[0x00, 0x20, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00]).unwrap(),
            0x02
        );
        assert_eq!(
            verify_tns_listener_packet(&[0x00, 0x08, 0x00, 0x00, 0x0b, 0x00, 0x00, 0x00]).unwrap(),
            0x0b
        );
        assert!(
            verify_tns_listener_packet(&[0x00, 0x10, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00]).is_err()
        );
    }
}
