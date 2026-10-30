use crate::error::input_error;
use crate::infra_gen::detect_db_from_cargo_toml;
use crate::project::DatabaseBackend;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_MIGRATION_BODY: &str =
    "-- Add your migration SQL below.\n-- SQLx runs this file in a transaction by default.\n\n";

/// Built-in enterprise SQL DDL templates selectable via `cargo linda migrate add <name> --template ...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MigrationTemplate {
    Blank,
    Outbox,
    Idempotency,
    Audit,
    AuditChain,
    EventStore,
    JobQueue,
    BlobStore,
    SoftDeleteHistory,
    MfaTotp,
    TenantQuotas,
    GdprPrivacy,
    DistributedLeases,
    FinancialLedger,
    WebAuthnPasskeys,
    ShardTopology,
    TimeSeriesRollup,
    StreamOffsets,
    XaTwoPhase,
    OnlineBackfill,
    ProjectionWatermarks,
    PartitionLifecycle,
    ColumnarTiers,
    RebacTuples,
    ErasureShards,
    DedupChunks,
    BanditArms,
    KmsEnvelopes,
    ThresholdShares,
    EpaxosInstances,
    DistributedSnapshots,
    CraqVersions,
    CorfuSharedLog,
    FasterCheckpoints,
    BatchCheckpoints,
    StateMachineInstances,
    DistributedSessions,
    EventPublications,
    DurableInboxAcl,
    SchedulerLocksJwk,
    ConfigEpochsDmn,
}

impl MigrationTemplate {
    pub(super) fn parse(raw: &str) -> Result<Self, Box<dyn Error>> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "blank" | "empty" => Ok(Self::Blank),
            "outbox" => Ok(Self::Outbox),
            "idempotency" => Ok(Self::Idempotency),
            "audit" | "audit-log" | "audit_log" => Ok(Self::Audit),
            "audit-chain" | "audit_chain" | "ledger" => Ok(Self::AuditChain),
            "event-store" | "event_store" | "events" => Ok(Self::EventStore),
            "job-queue" | "job_queue" | "jobs" => Ok(Self::JobQueue),
            "blob-store" | "blob_store" | "blobs" | "storage" => Ok(Self::BlobStore),
            "soft-delete-history" | "soft_delete_history" | "temporal" | "history" => {
                Ok(Self::SoftDeleteHistory)
            }
            "mfa-totp" | "mfa_totp" | "mfa" | "totp" => Ok(Self::MfaTotp),
            "tenant-quotas" | "tenant_quotas" | "quotas" | "quota" => Ok(Self::TenantQuotas),
            "gdpr-privacy" | "gdpr_privacy" | "gdpr" | "privacy" => Ok(Self::GdprPrivacy),
            "distributed-leases" | "distributed_leases" | "leases" | "leader-election" => {
                Ok(Self::DistributedLeases)
            }
            "financial-ledger" | "financial_ledger" | "double-entry" | "double_entry"
            | "accounting" => Ok(Self::FinancialLedger),
            "webauthn-passkeys" | "webauthn_passkeys" | "webauthn" | "passkeys" | "fido2" => {
                Ok(Self::WebAuthnPasskeys)
            }
            "shard-topology" | "shard_topology" | "sharding" | "shards" => {
                Ok(Self::ShardTopology)
            }
            "timeseries-rollup" | "timeseries_rollup" | "timeseries" | "rollup" => {
                Ok(Self::TimeSeriesRollup)
            }
            "stream-offsets" | "stream_offsets" | "consumer-offsets" | "consumer_offsets"
            | "kafka-offsets" => Ok(Self::StreamOffsets),
            "xa-2pc" | "xa_2pc" | "xa" | "two-phase-commit" | "2pc" => Ok(Self::XaTwoPhase),
            "online-backfill" | "online_backfill" | "expand-contract" | "backfill" => {
                Ok(Self::OnlineBackfill)
            }
            "projection-watermarks"
            | "projection_watermarks"
            | "materialized-views"
            | "cqrs-projections" => Ok(Self::ProjectionWatermarks),
            "partition-lifecycle" | "partition_lifecycle" | "time-partitions" | "retention" => {
                Ok(Self::PartitionLifecycle)
            }
            "columnar-tiers" | "columnar_tiers" | "columnstore" | "cold-tier" => {
                Ok(Self::ColumnarTiers)
            }
            "rebac-tuples" | "rebac_tuples" | "zanzibar" | "permissions-graph" => {
                Ok(Self::RebacTuples)
            }
            "erasure-shards" | "erasure_shards" | "reed-solomon" | "ec-storage" => {
                Ok(Self::ErasureShards)
            }
            "dedup-chunks" | "dedup_chunks" | "fastcdc" | "cas-chunks" => Ok(Self::DedupChunks),
            "bandit-arms" | "bandit_arms" | "thompson-bandit" | "mab-arms" => Ok(Self::BanditArms),
            "kms-envelopes" | "kms_envelopes" | "envelope-kms" | "chacha20-vault" => {
                Ok(Self::KmsEnvelopes)
            }
            "threshold-shares" | "threshold_shares" | "shamir-quorum" | "unseal-shares" => {
                Ok(Self::ThresholdShares)
            }
            "epaxos-instances" | "epaxos_instances" | "epaxos" | "leaderless-consensus" => {
                Ok(Self::EpaxosInstances)
            }
            "distributed-snapshots"
            | "distributed_snapshots"
            | "chandy-lamport"
            | "checkpoint-cuts" => Ok(Self::DistributedSnapshots),
            "craq-versions" | "craq_versions" | "chain-replication" | "craq" => {
                Ok(Self::CraqVersions)
            }
            "corfu-shared-log" | "corfu_shared_log" | "corfu" | "scalog" => {
                Ok(Self::CorfuSharedLog)
            }
            "faster-checkpoints" | "faster_checkpoints" | "faster-cpr" | "hybrid-log" => {
                Ok(Self::FasterCheckpoints)
            }
            "batch-checkpoints" | "batch_checkpoints" | "spring-batch" | "step-executions" => {
                Ok(Self::BatchCheckpoints)
            }
            "state-machine" | "state_machine" | "fsm-instances" | "fsm_instances" => {
                Ok(Self::StateMachineInstances)
            }
            "distributed-sessions" | "distributed_sessions" | "spring-session" | "sessions" => {
                Ok(Self::DistributedSessions)
            }
            "event-publications"
            | "event_publications"
            | "modulith-events"
            | "modulith_events" => Ok(Self::EventPublications),
            "durable-inbox-acl"
            | "durable_inbox_acl"
            | "durable-workflow"
            | "object-acl" => Ok(Self::DurableInboxAcl),
            "scheduler-locks-jwk"
            | "scheduler_locks_jwk"
            | "shedlock-fenced"
            | "oidc-jwk-apq" => Ok(Self::SchedulerLocksJwk),
            "config-epochs-dmn"
            | "config_epochs_dmn"
            | "config-bus"
            | "dmn-decision-audit" => Ok(Self::ConfigEpochsDmn),
            other => Err(input_error(format!(
                "unknown migration template `{other}` (expected `blank`, `outbox`, `idempotency`, `audit`, `audit-chain`, `event-store`, `job-queue`, `blob-store`, `soft-delete-history`, `mfa-totp`, `tenant-quotas`, `gdpr-privacy`, `distributed-leases`, `financial-ledger`, `webauthn-passkeys`, `shard-topology`, `timeseries-rollup`, `stream-offsets`, `xa-2pc`, `online-backfill`, `projection-watermarks`, `partition-lifecycle`, `columnar-tiers`, `rebac-tuples`, `erasure-shards`, `dedup-chunks`, `bandit-arms`, `kms-envelopes`, `threshold-shares`, `epaxos-instances`, `distributed-snapshots`, `craq-versions`, `corfu-shared-log`, `faster-checkpoints`, `batch-checkpoints`, `state-machine`, `distributed-sessions`, `event-publications`, `durable-inbox-acl`, `scheduler-locks-jwk`, or `config-epochs-dmn`)"
            ))),
        }
    }
}

pub(super) fn migrate_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    match arguments {
        [action, rest @ ..] if action == "add" => add_migration_cli(rest),
        [action, rest @ ..] if action == "status" => migration_status(rest),
        [action, rest @ ..] if action == "verify" => verify_migrations_cli(rest),
        [action] if action == "run" => {
            let status = Command::new("sqlx")
                .args(["migrate", "run"])
                .status()
                .map_err(sqlx_cli_spawn_error)?;
            if status.success() {
                Ok(())
            } else {
                Err(input_error(format!(
                    "`sqlx migrate run` exited with {status}"
                )))
            }
        }
        _ => Err(input_error(
            "use `cargo linda migrate add <name> [--template blank|outbox|idempotency|audit|audit-chain|event-store|job-queue|blob-store|soft-delete-history|mfa-totp|tenant-quotas|gdpr-privacy|distributed-leases|financial-ledger|webauthn-passkeys|shard-topology|timeseries-rollup|stream-offsets|xa-2pc|online-backfill|projection-watermarks|partition-lifecycle|columnar-tiers|rebac-tuples|erasure-shards|dedup-chunks|bandit-arms|kms-envelopes|threshold-shares|epaxos-instances|distributed-snapshots|craq-versions|corfu-shared-log|faster-checkpoints|batch-checkpoints|state-machine|distributed-sessions|event-publications|durable-inbox-acl] [--db <engine>] [--path <dir>]`, `cargo linda migrate status [--path <dir>]`, `cargo linda migrate verify [--path <dir>]`, or `cargo linda migrate run`",
        )),
    }
}

fn add_migration_cli(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let Some(name) = arguments.first() else {
        return Err(input_error(
            "`cargo linda migrate add` requires a migration name",
        ));
    };
    if name.starts_with('-') {
        return Err(input_error(format!(
            "migration name must precede flags, got `{name}`"
        )));
    }

    let mut root = PathBuf::from(".");
    let mut template = MigrationTemplate::Blank;
    let mut explicit_db: Option<DatabaseBackend> = None;

    let mut idx = 1;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--template" | "-t" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error(
                        "`--template` requires `blank`, `outbox`, `idempotency`, or `audit`",
                    )
                })?;
                template = MigrationTemplate::parse(raw)?;
            }
            "--db" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--db` requires an engine name"))?;
                explicit_db = Some(DatabaseBackend::from_name(raw).ok_or_else(|| {
                    input_error(format!(
                        "unknown database `{raw}` (expected sqlite, postgres, mysql, mariadb, mssql, or oracle)"
                    ))
                })?);
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(raw);
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `migrate add` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let safe_name = sanitize_migration_name(name)?;
    let backend = explicit_db
        .or_else(|| detect_db_from_cargo_toml(&root))
        .unwrap_or(DatabaseBackend::Sqlite);
    let body = render_migration_template(template, backend);
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let migrations_dir = root.join("migrations");
    let path = create_migration_file_with_body(&migrations_dir, &safe_name, timestamp, &body)?;
    println!("Created migration {}", path.display());
    Ok(())
}

pub(super) fn migration_status(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let root = parse_optional_path_flag(arguments, "migrate status")?;
    let entries = collect_migration_statuses(&root.join("migrations"))?;
    if entries.is_empty() {
        println!(
            "No SQL migrations found in {}",
            root.join("migrations").display()
        );
        return Ok(());
    }
    println!("{:<16} {:<18} FILENAME", "VERSION", "CHECKSUM(FNV1A)");
    for (version, checksum, filename) in entries {
        println!("{version:<16} {checksum:016x}   {filename}");
    }
    Ok(())
}

pub(super) fn verify_migrations_cli(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let root = parse_optional_path_flag(arguments, "migrate verify")?;
    let migrations_dir = root.join("migrations");
    let count = verify_migrations_dir(&migrations_dir)?;
    println!(
        "Verified {count} SQL migration(s) in {} (versions monotonic, syntax balanced, CRLF-normalized FNV-1a valid)",
        migrations_dir.display()
    );
    Ok(())
}

pub(super) fn verify_migrations_dir(migrations_dir: &Path) -> Result<usize, Box<dyn Error>> {
    let entries = collect_migration_statuses(migrations_dir)?;
    for (_version, _checksum, filename) in &entries {
        let full_path = migrations_dir.join(filename);
        let sql = fs::read_to_string(&full_path)?;
        validate_sql_content(filename, &sql)?;
    }
    Ok(entries.len())
}

fn validate_sql_content(filename: &str, sql: &str) -> Result<(), Box<dyn Error>> {
    for line in sql.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("<<<<<<<")
            || trimmed.starts_with("=======")
            || trimmed.starts_with(">>>>>>>")
        {
            return Err(input_error(format!(
                "migration `{filename}` contains unresolved Git merge conflict markers"
            )));
        }
    }

    let stripped = strip_sql_comments_and_verify_quotes(filename, sql)?;
    if stripped.trim().is_empty() {
        return Err(input_error(format!(
            "migration `{filename}` contains no executable SQL statements (comments/whitespace only)"
        )));
    }
    Ok(())
}

fn strip_sql_comments_and_verify_quotes(
    filename: &str,
    sql: &str,
) -> Result<String, Box<dyn Error>> {
    let mut out = String::with_capacity(sql.len());
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;
    let mut in_single = false;

    while i < chars.len() {
        if in_single {
            out.push(chars[i]);
            if chars[i] == '\'' {
                if chars.get(i + 1) == Some(&'\'') {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }

        if chars[i] == '-' && chars.get(i + 1) == Some(&'-') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            let mut closed = false;
            while i + 1 < chars.len() {
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err(input_error(format!(
                    "migration `{filename}` has an unclosed `/* ... */` block comment"
                )));
            }
            continue;
        }
        if chars[i] == '\'' {
            in_single = true;
        }
        out.push(chars[i]);
        i += 1;
    }

    if in_single {
        return Err(input_error(format!(
            "migration `{filename}` has an unclosed single-quoted SQL string literal"
        )));
    }
    Ok(out)
}

fn parse_optional_path_flag(arguments: &[String], cmd: &str) -> Result<PathBuf, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" => {
                idx += 1;
                let dir = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(dir);
            }
            option => {
                return Err(input_error(format!("unexpected `{cmd}` option `{option}`")));
            }
        }
        idx += 1;
    }
    Ok(root)
}

pub(super) type MigrationStatusRow = (u128, u64, String);

pub(super) fn collect_migration_statuses(
    migrations_dir: &Path,
) -> Result<Vec<MigrationStatusRow>, Box<dyn Error>> {
    if !migrations_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    let mut seen_versions = std::collections::BTreeMap::new();
    for entry in fs::read_dir(migrations_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(OsStr::to_str) != Some("sql") {
            continue;
        }
        let Some(filename) = path.file_name().and_then(OsStr::to_str) else {
            continue;
        };
        let Some(stem) = filename.strip_suffix(".sql") else {
            continue;
        };
        let Some((ver_raw, desc)) = stem.split_once('_') else {
            return Err(input_error(format!(
                "invalid migration filename `{filename}` (expected `<version>_<description>.sql`)"
            )));
        };
        let version: u128 = ver_raw.parse().map_err(|_| {
            input_error(format!(
                "non-numeric migration version `{ver_raw}` in `{filename}`"
            ))
        })?;
        if version == 0 || desc.trim().is_empty() {
            return Err(input_error(format!(
                "migration `{filename}` must have positive version and non-empty description"
            )));
        }
        if let Some(prev) = seen_versions.insert(version, filename.to_owned()) {
            return Err(input_error(format!(
                "duplicate migration version `{version}` in `{prev}` and `{filename}`"
            )));
        }
        let sql = fs::read_to_string(&path)?;
        let checksum = fnv1a_normalized(&sql);
        rows.push((version, checksum, filename.to_owned()));
    }
    rows.sort_by_key(|row| row.0);
    Ok(rows)
}

fn fnv1a_normalized(sql: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let bytes = sql.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        let b = if bytes[idx] == b'\r' && bytes.get(idx + 1) == Some(&b'\n') {
            idx += 1;
            b'\n'
        } else {
            bytes[idx]
        };
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
        idx += 1;
    }
    hash
}

pub(super) fn sqlx_cli_spawn_error(error: io::Error) -> Box<dyn Error> {
    if error.kind() == io::ErrorKind::NotFound {
        input_error(concat!(
            "`sqlx` CLI is required for `cargo linda migrate run`; install it with `",
            "cargo install sqlx-cli --no-default-features --features sqlite,postgres,mysql`",
        ))
    } else {
        Box::new(error)
    }
}

fn sanitize_migration_name(name: &str) -> Result<String, Box<dyn Error>> {
    let safe_name = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned();
    if safe_name.is_empty() {
        return Err(input_error(
            "migration name must contain an ASCII letter or digit",
        ));
    }
    Ok(safe_name)
}

pub(super) fn create_migration_file(
    directory: &Path,
    safe_name: &str,
    timestamp: u128,
) -> io::Result<PathBuf> {
    create_migration_file_with_body(directory, safe_name, timestamp, DEFAULT_MIGRATION_BODY)
}

pub(super) fn create_migration_file_with_body(
    directory: &Path,
    safe_name: &str,
    timestamp: u128,
    body: &str,
) -> io::Result<PathBuf> {
    fs::create_dir_all(directory)?;
    let mut version = next_migration_version(directory, timestamp)?;
    loop {
        let path = directory.join(format!("{version}_{safe_name}.sql"));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                version = version.checked_add(1).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "migration version space exhausted",
                    )
                })?;
                continue;
            }
            Err(error) => return Err(error),
        };
        if let Err(error) = file.write_all(body.as_bytes()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
}

pub(super) fn render_migration_template(
    template: MigrationTemplate,
    backend: DatabaseBackend,
) -> String {
    match template {
        MigrationTemplate::Blank => DEFAULT_MIGRATION_BODY.to_owned(),
        MigrationTemplate::Outbox => match backend {
            DatabaseBackend::Sqlite => "-- Transactional Outbox DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_outbox_messages\" (\n    \"id\" TEXT PRIMARY KEY NOT NULL,\n    \"aggregate_type\" TEXT NOT NULL,\n    \"aggregate_id\" TEXT NOT NULL,\n    \"event_type\" TEXT NOT NULL,\n    \"payload_json\" TEXT NOT NULL,\n    \"status\" TEXT NOT NULL DEFAULT 'PENDING',\n    \"attempts\" INTEGER NOT NULL DEFAULT 0,\n    \"next_attempt_millis\" INTEGER NOT NULL DEFAULT 0,\n    \"created_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_outbox_pending\" ON \"linda_outbox_messages\" (\"status\", \"next_attempt_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Transactional Outbox DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_outbox_messages\" (\n    \"id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"aggregate_type\" VARCHAR(128) NOT NULL,\n    \"aggregate_id\" VARCHAR(128) NOT NULL,\n    \"event_type\" VARCHAR(128) NOT NULL,\n    \"payload_json\" JSONB NOT NULL,\n    \"status\" VARCHAR(32) NOT NULL DEFAULT 'PENDING',\n    \"attempts\" INTEGER NOT NULL DEFAULT 0,\n    \"next_attempt_millis\" BIGINT NOT NULL DEFAULT 0,\n    \"created_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_outbox_pending\" ON \"linda_outbox_messages\" (\"status\", \"next_attempt_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Transactional Outbox DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_outbox_messages` (\n    `id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `aggregate_type` VARCHAR(128) NOT NULL,\n    `aggregate_id` VARCHAR(128) NOT NULL,\n    `event_type` VARCHAR(128) NOT NULL,\n    `payload_json` JSON NOT NULL,\n    `status` VARCHAR(32) NOT NULL DEFAULT 'PENDING',\n    `attempts` INT NOT NULL DEFAULT 0,\n    `next_attempt_millis` BIGINT NOT NULL DEFAULT 0,\n    `created_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_outbox_pending` (`status`, `next_attempt_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Transactional Outbox DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_outbox_messages', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_outbox_messages] (\n        [id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [aggregate_type] NVARCHAR(128) NOT NULL,\n        [aggregate_id] NVARCHAR(128) NOT NULL,\n        [event_type] NVARCHAR(128) NOT NULL,\n        [payload_json] NVARCHAR(MAX) NOT NULL,\n        [status] NVARCHAR(32) NOT NULL DEFAULT N'PENDING',\n        [attempts] INT NOT NULL DEFAULT 0,\n        [next_attempt_millis] BIGINT NOT NULL DEFAULT 0,\n        [created_at_millis] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_outbox_pending] ON [dbo].[linda_outbox_messages] ([status], [next_attempt_millis]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Transactional Outbox DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_outbox_messages\" (\n    \"id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"aggregate_type\" VARCHAR2(128 CHAR) NOT NULL,\n    \"aggregate_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"event_type\" VARCHAR2(128 CHAR) NOT NULL,\n    \"payload_json\" CLOB NOT NULL,\n    \"status\" VARCHAR2(32 CHAR) DEFAULT 'PENDING' NOT NULL,\n    \"attempts\" NUMBER(10) DEFAULT 0 NOT NULL,\n    \"next_attempt_millis\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"created_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_outbox_pending\" ON \"linda_outbox_messages\" (\"status\", \"next_attempt_millis\");\n".to_owned(),
        },
        MigrationTemplate::Idempotency => match backend {
            DatabaseBackend::Sqlite => "-- Idempotency Key Store DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_idempotency_keys\" (\n    \"idempotency_key\" TEXT PRIMARY KEY NOT NULL,\n    \"request_hash\" TEXT NOT NULL,\n    \"response_status\" INTEGER NOT NULL,\n    \"response_body\" TEXT NOT NULL,\n    \"expires_at_millis\" INTEGER NOT NULL\n);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Idempotency Key Store DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_idempotency_keys\" (\n    \"idempotency_key\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"request_hash\" VARCHAR(128) NOT NULL,\n    \"response_status\" INTEGER NOT NULL,\n    \"response_body\" TEXT NOT NULL,\n    \"expires_at_millis\" BIGINT NOT NULL\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Idempotency Key Store DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_idempotency_keys` (\n    `idempotency_key` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `request_hash` VARCHAR(128) NOT NULL,\n    `response_status` INT NOT NULL,\n    `response_body` LONGTEXT NOT NULL,\n    `expires_at_millis` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Idempotency Key Store DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_idempotency_keys', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_idempotency_keys] (\n        [idempotency_key] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [request_hash] NVARCHAR(128) NOT NULL,\n        [response_status] INT NOT NULL,\n        [response_body] NVARCHAR(MAX) NOT NULL,\n        [expires_at_millis] BIGINT NOT NULL\n    );\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Idempotency Key Store DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_idempotency_keys\" (\n    \"idempotency_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"request_hash\" VARCHAR2(128 CHAR) NOT NULL,\n    \"response_status\" NUMBER(10) NOT NULL,\n    \"response_body\" CLOB NOT NULL,\n    \"expires_at_millis\" NUMBER(19) NOT NULL\n);\n".to_owned(),
        },
        MigrationTemplate::Audit => match backend {
            DatabaseBackend::Sqlite => "-- Immutable Security & Domain Audit Trail DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_audit_events\" (\n    \"event_id\" TEXT PRIMARY KEY NOT NULL,\n    \"occurred_at_millis\" INTEGER NOT NULL,\n    \"actor\" TEXT,\n    \"tenant\" TEXT,\n    \"action\" TEXT NOT NULL,\n    \"resource_id\" TEXT NOT NULL,\n    \"correlation_id\" TEXT NOT NULL,\n    \"metadata_json\" TEXT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_audit_time\" ON \"linda_audit_events\" (\"occurred_at_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Immutable Security & Domain Audit Trail DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_audit_events\" (\n    \"event_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"occurred_at_millis\" BIGINT NOT NULL,\n    \"actor\" VARCHAR(128),\n    \"tenant\" VARCHAR(128),\n    \"action\" VARCHAR(128) NOT NULL,\n    \"resource_id\" VARCHAR(128) NOT NULL,\n    \"correlation_id\" VARCHAR(128) NOT NULL,\n    \"metadata_json\" JSONB NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_audit_time\" ON \"linda_audit_events\" (\"occurred_at_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Immutable Security & Domain Audit Trail DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_audit_events` (\n    `event_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `occurred_at_millis` BIGINT NOT NULL,\n    `actor` VARCHAR(128),\n    `tenant` VARCHAR(128),\n    `action` VARCHAR(128) NOT NULL,\n    `resource_id` VARCHAR(128) NOT NULL,\n    `correlation_id` VARCHAR(128) NOT NULL,\n    `metadata_json` JSON NOT NULL,\n    INDEX `idx_linda_audit_time` (`occurred_at_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Immutable Security & Domain Audit Trail DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_audit_events', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_audit_events] (\n        [event_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [occurred_at_millis] BIGINT NOT NULL,\n        [actor] NVARCHAR(128) NULL,\n        [tenant] NVARCHAR(128) NULL,\n        [action] NVARCHAR(128) NOT NULL,\n        [resource_id] NVARCHAR(128) NOT NULL,\n        [correlation_id] NVARCHAR(128) NOT NULL,\n        [metadata_json] NVARCHAR(MAX) NOT NULL\n    );\n    CREATE INDEX [idx_linda_audit_time] ON [dbo].[linda_audit_events] ([occurred_at_millis]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Immutable Security & Domain Audit Trail DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_audit_events\" (\n    \"event_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"occurred_at_millis\" NUMBER(19) NOT NULL,\n    \"actor\" VARCHAR2(128 CHAR),\n    \"tenant\" VARCHAR2(128 CHAR),\n    \"action\" VARCHAR2(128 CHAR) NOT NULL,\n    \"resource_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"metadata_json\" CLOB NOT NULL\n);\nCREATE INDEX \"idx_linda_audit_time\" ON \"linda_audit_events\" (\"occurred_at_millis\");\n".to_owned(),
        },
        MigrationTemplate::AuditChain => match backend {
            DatabaseBackend::Sqlite => "-- SHA-256 Hash-Chained Tamper-Evident Audit Ledger DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_audit_chain\" (\n    \"sequence\" INTEGER PRIMARY KEY NOT NULL,\n    \"occurred_at_millis\" INTEGER NOT NULL,\n    \"actor\" TEXT,\n    \"tenant\" TEXT,\n    \"action\" TEXT NOT NULL,\n    \"resource_id\" TEXT NOT NULL,\n    \"correlation_id\" TEXT NOT NULL,\n    \"metadata_json\" TEXT NOT NULL,\n    \"prev_hash_hex\" TEXT NOT NULL,\n    \"entry_hash_hex\" TEXT NOT NULL UNIQUE\n);\n".to_owned(),
            DatabaseBackend::Postgres => "-- SHA-256 Hash-Chained Tamper-Evident Audit Ledger DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_audit_chain\" (\n    \"sequence\" BIGINT PRIMARY KEY NOT NULL,\n    \"occurred_at_millis\" BIGINT NOT NULL,\n    \"actor\" VARCHAR(128),\n    \"tenant\" VARCHAR(64),\n    \"action\" VARCHAR(128) NOT NULL,\n    \"resource_id\" VARCHAR(128) NOT NULL,\n    \"correlation_id\" VARCHAR(128) NOT NULL,\n    \"metadata_json\" JSONB NOT NULL,\n    \"prev_hash_hex\" CHAR(64) NOT NULL,\n    \"entry_hash_hex\" CHAR(64) NOT NULL UNIQUE\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- SHA-256 Hash-Chained Tamper-Evident Audit Ledger DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_audit_chain` (\n    `sequence` BIGINT PRIMARY KEY NOT NULL,\n    `occurred_at_millis` BIGINT NOT NULL,\n    `actor` VARCHAR(128),\n    `tenant` VARCHAR(64),\n    `action` VARCHAR(128) NOT NULL,\n    `resource_id` VARCHAR(128) NOT NULL,\n    `correlation_id` VARCHAR(128) NOT NULL,\n    `metadata_json` JSON NOT NULL,\n    `prev_hash_hex` CHAR(64) NOT NULL,\n    `entry_hash_hex` CHAR(64) NOT NULL UNIQUE\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- SHA-256 Hash-Chained Tamper-Evident Audit Ledger DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_audit_chain', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_audit_chain] (\n        [sequence] BIGINT NOT NULL PRIMARY KEY,\n        [occurred_at_millis] BIGINT NOT NULL,\n        [actor] NVARCHAR(128) NULL,\n        [tenant] NVARCHAR(64) NULL,\n        [action] NVARCHAR(128) NOT NULL,\n        [resource_id] NVARCHAR(128) NOT NULL,\n        [correlation_id] NVARCHAR(128) NOT NULL,\n        [metadata_json] NVARCHAR(MAX) NOT NULL,\n        [prev_hash_hex] CHAR(64) NOT NULL,\n        [entry_hash_hex] CHAR(64) NOT NULL UNIQUE\n    );\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- SHA-256 Hash-Chained Tamper-Evident Audit Ledger DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_audit_chain\" (\n    \"sequence\" NUMBER(19) PRIMARY KEY NOT NULL,\n    \"occurred_at_millis\" NUMBER(19) NOT NULL,\n    \"actor\" VARCHAR2(128 CHAR),\n    \"tenant\" VARCHAR2(64 CHAR),\n    \"action\" VARCHAR2(128 CHAR) NOT NULL,\n    \"resource_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"metadata_json\" CLOB NOT NULL,\n    \"prev_hash_hex\" CHAR(64 CHAR) NOT NULL,\n    \"entry_hash_hex\" CHAR(64 CHAR) NOT NULL UNIQUE\n);\n".to_owned(),
        },
        MigrationTemplate::EventStore => match backend {
            DatabaseBackend::Sqlite => "-- Event Sourcing Stream + Snapshot DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_event_stream\" (\n    \"stream_id\" TEXT NOT NULL,\n    \"stream_version\" INTEGER NOT NULL,\n    \"event_type\" TEXT NOT NULL,\n    \"payload_json\" TEXT NOT NULL,\n    \"correlation_id\" TEXT NOT NULL,\n    \"occurred_at_millis\" INTEGER NOT NULL,\n    PRIMARY KEY (\"stream_id\", \"stream_version\")\n);\nCREATE TABLE IF NOT EXISTS \"linda_aggregate_snapshots\" (\n    \"stream_id\" TEXT PRIMARY KEY NOT NULL,\n    \"stream_version\" INTEGER NOT NULL,\n    \"state_json\" TEXT NOT NULL,\n    \"captured_at_millis\" INTEGER NOT NULL\n);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Event Sourcing Stream + Snapshot DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_event_stream\" (\n    \"stream_id\" VARCHAR(128) NOT NULL,\n    \"stream_version\" BIGINT NOT NULL,\n    \"event_type\" VARCHAR(128) NOT NULL,\n    \"payload_json\" JSONB NOT NULL,\n    \"correlation_id\" VARCHAR(128) NOT NULL,\n    \"occurred_at_millis\" BIGINT NOT NULL,\n    PRIMARY KEY (\"stream_id\", \"stream_version\")\n);\nCREATE TABLE IF NOT EXISTS \"linda_aggregate_snapshots\" (\n    \"stream_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"stream_version\" BIGINT NOT NULL,\n    \"state_json\" JSONB NOT NULL,\n    \"captured_at_millis\" BIGINT NOT NULL\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Event Sourcing Stream + Snapshot DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_event_stream` (\n    `stream_id` VARCHAR(128) NOT NULL,\n    `stream_version` BIGINT NOT NULL,\n    `event_type` VARCHAR(128) NOT NULL,\n    `payload_json` JSON NOT NULL,\n    `correlation_id` VARCHAR(128) NOT NULL,\n    `occurred_at_millis` BIGINT NOT NULL,\n    PRIMARY KEY (`stream_id`, `stream_version`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_aggregate_snapshots` (\n    `stream_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `stream_version` BIGINT NOT NULL,\n    `state_json` JSON NOT NULL,\n    `captured_at_millis` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Event Sourcing Stream + Snapshot DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_event_stream', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_event_stream] (\n        [stream_id] NVARCHAR(128) NOT NULL,\n        [stream_version] BIGINT NOT NULL,\n        [event_type] NVARCHAR(128) NOT NULL,\n        [payload_json] NVARCHAR(MAX) NOT NULL,\n        [correlation_id] NVARCHAR(128) NOT NULL,\n        [occurred_at_millis] BIGINT NOT NULL,\n        CONSTRAINT [PK_linda_event_stream] PRIMARY KEY ([stream_id], [stream_version])\n    );\nEND;\nIF OBJECT_ID(N'dbo.linda_aggregate_snapshots', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_aggregate_snapshots] (\n        [stream_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [stream_version] BIGINT NOT NULL,\n        [state_json] NVARCHAR(MAX) NOT NULL,\n        [captured_at_millis] BIGINT NOT NULL\n    );\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Event Sourcing Stream + Snapshot DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_event_stream\" (\n    \"stream_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"stream_version\" NUMBER(19) NOT NULL,\n    \"event_type\" VARCHAR2(128 CHAR) NOT NULL,\n    \"payload_json\" CLOB NOT NULL,\n    \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"occurred_at_millis\" NUMBER(19) NOT NULL,\n    CONSTRAINT \"PK_linda_event_stream\" PRIMARY KEY (\"stream_id\", \"stream_version\")\n);\nCREATE TABLE \"linda_aggregate_snapshots\" (\n    \"stream_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"stream_version\" NUMBER(19) NOT NULL,\n    \"state_json\" CLOB NOT NULL,\n    \"captured_at_millis\" NUMBER(19) NOT NULL\n);\n".to_owned(),
        },
        MigrationTemplate::JobQueue => match backend {
            DatabaseBackend::Sqlite => "-- Priority Background Job Queue + DLQ DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_job_queue\" (\n    \"id\" TEXT PRIMARY KEY NOT NULL,\n    \"queue_name\" TEXT NOT NULL,\n    \"job_type\" TEXT NOT NULL,\n    \"payload_json\" TEXT NOT NULL,\n    \"priority\" INTEGER NOT NULL DEFAULT 10,\n    \"state\" TEXT NOT NULL DEFAULT 'QUEUED',\n    \"attempts\" INTEGER NOT NULL DEFAULT 0,\n    \"max_attempts\" INTEGER NOT NULL DEFAULT 5,\n    \"available_at_millis\" INTEGER NOT NULL,\n    \"lease_owner\" TEXT,\n    \"lease_expires_at_millis\" INTEGER,\n    \"tenant_id\" TEXT,\n    \"correlation_id\" TEXT NOT NULL,\n    \"last_error\" TEXT\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_job_queue_ready\" ON \"linda_job_queue\" (\"queue_name\", \"state\", \"priority\" DESC, \"available_at_millis\" ASC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Priority Background Job Queue + DLQ DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_job_queue\" (\n    \"id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"queue_name\" VARCHAR(128) NOT NULL,\n    \"job_type\" VARCHAR(128) NOT NULL,\n    \"payload_json\" JSONB NOT NULL,\n    \"priority\" INTEGER NOT NULL DEFAULT 10,\n    \"state\" VARCHAR(32) NOT NULL DEFAULT 'QUEUED',\n    \"attempts\" INTEGER NOT NULL DEFAULT 0,\n    \"max_attempts\" INTEGER NOT NULL DEFAULT 5,\n    \"available_at_millis\" BIGINT NOT NULL,\n    \"lease_owner\" VARCHAR(128),\n    \"lease_expires_at_millis\" BIGINT,\n    \"tenant_id\" VARCHAR(64),\n    \"correlation_id\" VARCHAR(128) NOT NULL,\n    \"last_error\" TEXT\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_job_queue_ready\" ON \"linda_job_queue\" (\"queue_name\", \"state\", \"priority\" DESC, \"available_at_millis\" ASC);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Priority Background Job Queue + DLQ DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_job_queue` (\n    `id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `queue_name` VARCHAR(128) NOT NULL,\n    `job_type` VARCHAR(128) NOT NULL,\n    `payload_json` JSON NOT NULL,\n    `priority` INT NOT NULL DEFAULT 10,\n    `state` VARCHAR(32) NOT NULL DEFAULT 'QUEUED',\n    `attempts` INT NOT NULL DEFAULT 0,\n    `max_attempts` INT NOT NULL DEFAULT 5,\n    `available_at_millis` BIGINT NOT NULL,\n    `lease_owner` VARCHAR(128),\n    `lease_expires_at_millis` BIGINT,\n    `tenant_id` VARCHAR(64),\n    `correlation_id` VARCHAR(128) NOT NULL,\n    `last_error` TEXT,\n    INDEX `idx_linda_job_queue_ready` (`queue_name`, `state`, `priority` DESC, `available_at_millis` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Priority Background Job Queue + DLQ DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_job_queue', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_job_queue] (\n        [id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [queue_name] NVARCHAR(128) NOT NULL,\n        [job_type] NVARCHAR(128) NOT NULL,\n        [payload_json] NVARCHAR(MAX) NOT NULL,\n        [priority] INT NOT NULL DEFAULT 10,\n        [state] NVARCHAR(32) NOT NULL DEFAULT N'QUEUED',\n        [attempts] INT NOT NULL DEFAULT 0,\n        [max_attempts] INT NOT NULL DEFAULT 5,\n        [available_at_millis] BIGINT NOT NULL,\n        [lease_owner] NVARCHAR(128) NULL,\n        [lease_expires_at_millis] BIGINT NULL,\n        [tenant_id] NVARCHAR(64) NULL,\n        [correlation_id] NVARCHAR(128) NOT NULL,\n        [last_error] NVARCHAR(MAX) NULL\n    );\n    CREATE INDEX [idx_linda_job_queue_ready] ON [dbo].[linda_job_queue] ([queue_name], [state], [priority] DESC, [available_at_millis] ASC);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Priority Background Job Queue + DLQ DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_job_queue\" (\n    \"id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"queue_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"job_type\" VARCHAR2(128 CHAR) NOT NULL,\n    \"payload_json\" CLOB NOT NULL,\n    \"priority\" NUMBER(10) DEFAULT 10 NOT NULL,\n    \"state\" VARCHAR2(32 CHAR) DEFAULT 'QUEUED' NOT NULL,\n    \"attempts\" NUMBER(10) DEFAULT 0 NOT NULL,\n    \"max_attempts\" NUMBER(10) DEFAULT 5 NOT NULL,\n    \"available_at_millis\" NUMBER(19) NOT NULL,\n    \"lease_owner\" VARCHAR2(128 CHAR),\n    \"lease_expires_at_millis\" NUMBER(19),\n    \"tenant_id\" VARCHAR2(64 CHAR),\n    \"correlation_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"last_error\" CLOB\n);\nCREATE INDEX \"idx_linda_job_queue_ready\" ON \"linda_job_queue\" (\"queue_name\", \"state\", \"priority\" DESC, \"available_at_millis\" ASC);\n".to_owned(),
        },
        MigrationTemplate::BlobStore => match backend {
            DatabaseBackend::Sqlite => "-- Content-Addressed Blob Metadata & SHA-256 Dedup DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_blob_objects\" (\n    \"object_key\" TEXT PRIMARY KEY NOT NULL,\n    \"sha256_hex\" TEXT NOT NULL,\n    \"size_bytes\" INTEGER NOT NULL,\n    \"content_type\" TEXT NOT NULL,\n    \"etag\" TEXT NOT NULL,\n    \"tenant_id\" TEXT,\n    \"uploaded_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_blob_sha256\" ON \"linda_blob_objects\" (\"sha256_hex\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Content-Addressed Blob Metadata & SHA-256 Dedup DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_blob_objects\" (\n    \"object_key\" VARCHAR(512) PRIMARY KEY NOT NULL,\n    \"sha256_hex\" CHAR(64) NOT NULL,\n    \"size_bytes\" BIGINT NOT NULL,\n    \"content_type\" VARCHAR(128) NOT NULL,\n    \"etag\" VARCHAR(64) NOT NULL,\n    \"tenant_id\" VARCHAR(64),\n    \"uploaded_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_blob_sha256\" ON \"linda_blob_objects\" (\"sha256_hex\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Content-Addressed Blob Metadata & SHA-256 Dedup DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_blob_objects` (\n    `object_key` VARCHAR(512) PRIMARY KEY NOT NULL,\n    `sha256_hex` CHAR(64) NOT NULL,\n    `size_bytes` BIGINT NOT NULL,\n    `content_type` VARCHAR(128) NOT NULL,\n    `etag` VARCHAR(64) NOT NULL,\n    `tenant_id` VARCHAR(64) NULL,\n    `uploaded_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_blob_sha256` (`sha256_hex`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Content-Addressed Blob Metadata & SHA-256 Dedup DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_blob_objects', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_blob_objects] (\n        [object_key] NVARCHAR(512) NOT NULL PRIMARY KEY,\n        [sha256_hex] CHAR(64) NOT NULL,\n        [size_bytes] BIGINT NOT NULL,\n        [content_type] NVARCHAR(128) NOT NULL,\n        [etag] NVARCHAR(64) NOT NULL,\n        [tenant_id] NVARCHAR(64) NULL,\n        [uploaded_at_millis] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_blob_sha256] ON [dbo].[linda_blob_objects] ([sha256_hex]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Content-Addressed Blob Metadata & SHA-256 Dedup DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_blob_objects\" (\n    \"object_key\" VARCHAR2(512 CHAR) PRIMARY KEY NOT NULL,\n    \"sha256_hex\" CHAR(64 CHAR) NOT NULL,\n    \"size_bytes\" NUMBER(19) NOT NULL,\n    \"content_type\" VARCHAR2(128 CHAR) NOT NULL,\n    \"etag\" VARCHAR2(64 CHAR) NOT NULL,\n    \"tenant_id\" VARCHAR2(64 CHAR),\n    \"uploaded_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_blob_sha256\" ON \"linda_blob_objects\" (\"sha256_hex\");\n".to_owned(),
        },
        MigrationTemplate::SoftDeleteHistory => match backend {
            DatabaseBackend::Sqlite => "-- Temporal Point-in-Time (`AS OF`) Entity History DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_entity_history\" (\n    \"entity_type\" TEXT NOT NULL,\n    \"entity_id\" TEXT NOT NULL,\n    \"valid_from_millis\" INTEGER NOT NULL,\n    \"valid_to_millis\" INTEGER,\n    \"operation\" TEXT NOT NULL,\n    \"changed_by\" TEXT,\n    \"snapshot_json\" TEXT NOT NULL,\n    PRIMARY KEY (\"entity_type\", \"entity_id\", \"valid_from_millis\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_history_as_of\" ON \"linda_entity_history\" (\"entity_type\", \"entity_id\", \"valid_to_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Temporal Point-in-Time (`AS OF`) Entity History DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_entity_history\" (\n    \"entity_type\" VARCHAR(128) NOT NULL,\n    \"entity_id\" VARCHAR(128) NOT NULL,\n    \"valid_from_millis\" BIGINT NOT NULL,\n    \"valid_to_millis\" BIGINT,\n    \"operation\" VARCHAR(32) NOT NULL,\n    \"changed_by\" VARCHAR(128),\n    \"snapshot_json\" JSONB NOT NULL,\n    PRIMARY KEY (\"entity_type\", \"entity_id\", \"valid_from_millis\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_history_as_of\" ON \"linda_entity_history\" (\"entity_type\", \"entity_id\", \"valid_to_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Temporal Point-in-Time (`AS OF`) Entity History DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_entity_history` (\n    `entity_type` VARCHAR(128) NOT NULL,\n    `entity_id` VARCHAR(128) NOT NULL,\n    `valid_from_millis` BIGINT NOT NULL,\n    `valid_to_millis` BIGINT NULL,\n    `operation` VARCHAR(32) NOT NULL,\n    `changed_by` VARCHAR(128) NULL,\n    `snapshot_json` JSON NOT NULL,\n    PRIMARY KEY (`entity_type`, `entity_id`, `valid_from_millis`),\n    INDEX `idx_linda_history_as_of` (`entity_type`, `entity_id`, `valid_to_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Temporal Point-in-Time (`AS OF`) Entity History DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_entity_history', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_entity_history] (\n        [entity_type] NVARCHAR(128) NOT NULL,\n        [entity_id] NVARCHAR(128) NOT NULL,\n        [valid_from_millis] BIGINT NOT NULL,\n        [valid_to_millis] BIGINT NULL,\n        [operation] NVARCHAR(32) NOT NULL,\n        [changed_by] NVARCHAR(128) NULL,\n        [snapshot_json] NVARCHAR(MAX) NOT NULL,\n        CONSTRAINT [PK_linda_entity_history] PRIMARY KEY ([entity_type], [entity_id], [valid_from_millis])\n    );\n    CREATE INDEX [idx_linda_history_as_of] ON [dbo].[linda_entity_history] ([entity_type], [entity_id], [valid_to_millis]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Temporal Point-in-Time (`AS OF`) Entity History DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_entity_history\" (\n    \"entity_type\" VARCHAR2(128 CHAR) NOT NULL,\n    \"entity_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"valid_from_millis\" NUMBER(19) NOT NULL,\n    \"valid_to_millis\" NUMBER(19),\n    \"operation\" VARCHAR2(32 CHAR) NOT NULL,\n    \"changed_by\" VARCHAR2(128 CHAR),\n    \"snapshot_json\" CLOB NOT NULL,\n    CONSTRAINT \"PK_linda_entity_history\" PRIMARY KEY (\"entity_type\", \"entity_id\", \"valid_from_millis\")\n);\nCREATE INDEX \"idx_linda_history_as_of\" ON \"linda_entity_history\" (\"entity_type\", \"entity_id\", \"valid_to_millis\");\n".to_owned(),
        },
        MigrationTemplate::MfaTotp => match backend {
            DatabaseBackend::Sqlite => "-- RFC 6238 TOTP MFA Enrollment & Replay Watermark DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_mfa_credentials\" (\n    \"subject_id\" TEXT PRIMARY KEY NOT NULL,\n    \"tenant_id\" TEXT,\n    \"encrypted_secret\" TEXT NOT NULL,\n    \"algorithm\" TEXT NOT NULL DEFAULT 'SHA1',\n    \"digits\" INTEGER NOT NULL DEFAULT 6,\n    \"enabled\" INTEGER NOT NULL DEFAULT 1,\n    \"last_used_step\" INTEGER,\n    \"enrolled_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_mfa_tenant\" ON \"linda_mfa_credentials\" (\"tenant_id\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- RFC 6238 TOTP MFA Enrollment & Replay Watermark DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_mfa_credentials\" (\n    \"subject_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR(64),\n    \"encrypted_secret\" TEXT NOT NULL,\n    \"algorithm\" VARCHAR(16) NOT NULL DEFAULT 'SHA1',\n    \"digits\" SMALLINT NOT NULL DEFAULT 6,\n    \"enabled\" SMALLINT NOT NULL DEFAULT 1,\n    \"last_used_step\" BIGINT,\n    \"enrolled_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_mfa_tenant\" ON \"linda_mfa_credentials\" (\"tenant_id\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- RFC 6238 TOTP MFA Enrollment & Replay Watermark DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_mfa_credentials` (\n    `subject_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `tenant_id` VARCHAR(64) NULL,\n    `encrypted_secret` TEXT NOT NULL,\n    `algorithm` VARCHAR(16) NOT NULL DEFAULT 'SHA1',\n    `digits` SMALLINT NOT NULL DEFAULT 6,\n    `enabled` SMALLINT NOT NULL DEFAULT 1,\n    `last_used_step` BIGINT NULL,\n    `enrolled_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_mfa_tenant` (`tenant_id`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- RFC 6238 TOTP MFA Enrollment & Replay Watermark DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_mfa_credentials', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_mfa_credentials] (\n        [subject_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [tenant_id] NVARCHAR(64) NULL,\n        [encrypted_secret] NVARCHAR(MAX) NOT NULL,\n        [algorithm] NVARCHAR(16) NOT NULL DEFAULT N'SHA1',\n        [digits] SMALLINT NOT NULL DEFAULT 6,\n        [enabled] SMALLINT NOT NULL DEFAULT 1,\n        [last_used_step] BIGINT NULL,\n        [enrolled_at_millis] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_mfa_tenant] ON [dbo].[linda_mfa_credentials] ([tenant_id]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- RFC 6238 TOTP MFA Enrollment & Replay Watermark DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_mfa_credentials\" (\n    \"subject_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR2(64 CHAR),\n    \"encrypted_secret\" CLOB NOT NULL,\n    \"algorithm\" VARCHAR2(16 CHAR) DEFAULT 'SHA1' NOT NULL,\n    \"digits\" NUMBER(5) DEFAULT 6 NOT NULL,\n    \"enabled\" NUMBER(5) DEFAULT 1 NOT NULL,\n    \"last_used_step\" NUMBER(19),\n    \"enrolled_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_mfa_tenant\" ON \"linda_mfa_credentials\" (\"tenant_id\");\n".to_owned(),
        },
        MigrationTemplate::TenantQuotas => match backend {
            DatabaseBackend::Sqlite => "-- Multi-Tenant Resource Quotas & Usage Metering DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_tenant_quotas\" (\n    \"tenant_id\" TEXT NOT NULL,\n    \"metric_key\" TEXT NOT NULL,\n    \"window_start_secs\" INTEGER NOT NULL,\n    \"consumed_units\" INTEGER NOT NULL DEFAULT 0,\n    \"hard_limit_units\" INTEGER NOT NULL,\n    \"updated_at_millis\" INTEGER NOT NULL,\n    PRIMARY KEY (\"tenant_id\", \"metric_key\", \"window_start_secs\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_quotas_window\" ON \"linda_tenant_quotas\" (\"tenant_id\", \"window_start_secs\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Multi-Tenant Resource Quotas & Usage Metering DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_tenant_quotas\" (\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"metric_key\" VARCHAR(64) NOT NULL,\n    \"window_start_secs\" BIGINT NOT NULL,\n    \"consumed_units\" BIGINT NOT NULL DEFAULT 0,\n    \"hard_limit_units\" BIGINT NOT NULL,\n    \"updated_at_millis\" BIGINT NOT NULL,\n    PRIMARY KEY (\"tenant_id\", \"metric_key\", \"window_start_secs\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_quotas_window\" ON \"linda_tenant_quotas\" (\"tenant_id\", \"window_start_secs\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Multi-Tenant Resource Quotas & Usage Metering DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_tenant_quotas` (\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `metric_key` VARCHAR(64) NOT NULL,\n    `window_start_secs` BIGINT NOT NULL,\n    `consumed_units` BIGINT NOT NULL DEFAULT 0,\n    `hard_limit_units` BIGINT NOT NULL,\n    `updated_at_millis` BIGINT NOT NULL,\n    PRIMARY KEY (`tenant_id`, `metric_key`, `window_start_secs`),\n    INDEX `idx_linda_quotas_window` (`tenant_id`, `window_start_secs`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Multi-Tenant Resource Quotas & Usage Metering DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_tenant_quotas', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_tenant_quotas] (\n        [tenant_id] NVARCHAR(64) NOT NULL,\n        [metric_key] NVARCHAR(64) NOT NULL,\n        [window_start_secs] BIGINT NOT NULL,\n        [consumed_units] BIGINT NOT NULL DEFAULT 0,\n        [hard_limit_units] BIGINT NOT NULL,\n        [updated_at_millis] BIGINT NOT NULL,\n        CONSTRAINT [PK_linda_tenant_quotas] PRIMARY KEY ([tenant_id], [metric_key], [window_start_secs])\n    );\n    CREATE INDEX [idx_linda_quotas_window] ON [dbo].[linda_tenant_quotas] ([tenant_id], [window_start_secs]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Multi-Tenant Resource Quotas & Usage Metering DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_tenant_quotas\" (\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"metric_key\" VARCHAR2(64 CHAR) NOT NULL,\n    \"window_start_secs\" NUMBER(19) NOT NULL,\n    \"consumed_units\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"hard_limit_units\" NUMBER(19) NOT NULL,\n    \"updated_at_millis\" NUMBER(19) NOT NULL,\n    CONSTRAINT \"PK_linda_tenant_quotas\" PRIMARY KEY (\"tenant_id\", \"metric_key\", \"window_start_secs\")\n);\nCREATE INDEX \"idx_linda_quotas_window\" ON \"linda_tenant_quotas\" (\"tenant_id\", \"window_start_secs\");\n".to_owned(),
        },
        MigrationTemplate::GdprPrivacy => match backend {
            DatabaseBackend::Sqlite => "-- GDPR / ISO 27701 Consent & Art. 17 Erasure Governance DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_privacy_consents\" (\n    \"consent_id\" TEXT PRIMARY KEY NOT NULL,\n    \"tenant_id\" TEXT NOT NULL,\n    \"subject_id\" TEXT NOT NULL,\n    \"purpose\" TEXT NOT NULL,\n    \"legal_basis\" TEXT NOT NULL,\n    \"policy_version\" TEXT NOT NULL,\n    \"granted_at_secs\" INTEGER NOT NULL,\n    \"expires_at_secs\" INTEGER,\n    \"revoked_at_secs\" INTEGER\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_privacy_subject\" ON \"linda_privacy_consents\" (\"tenant_id\", \"subject_id\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- GDPR / ISO 27701 Consent & Art. 17 Erasure Governance DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_privacy_consents\" (\n    \"consent_id\" VARCHAR(256) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"subject_id\" VARCHAR(128) NOT NULL,\n    \"purpose\" VARCHAR(64) NOT NULL,\n    \"legal_basis\" VARCHAR(32) NOT NULL,\n    \"policy_version\" VARCHAR(32) NOT NULL,\n    \"granted_at_secs\" BIGINT NOT NULL,\n    \"expires_at_secs\" BIGINT,\n    \"revoked_at_secs\" BIGINT\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_privacy_subject\" ON \"linda_privacy_consents\" (\"tenant_id\", \"subject_id\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- GDPR / ISO 27701 Consent & Art. 17 Erasure Governance DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_privacy_consents` (\n    `consent_id` VARCHAR(255) PRIMARY KEY NOT NULL,\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `subject_id` VARCHAR(128) NOT NULL,\n    `purpose` VARCHAR(64) NOT NULL,\n    `legal_basis` VARCHAR(32) NOT NULL,\n    `policy_version` VARCHAR(32) NOT NULL,\n    `granted_at_secs` BIGINT NOT NULL,\n    `expires_at_secs` BIGINT NULL,\n    `revoked_at_secs` BIGINT NULL,\n    INDEX `idx_linda_privacy_subject` (`tenant_id`, `subject_id`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- GDPR / ISO 27701 Consent & Art. 17 Erasure Governance DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_privacy_consents', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_privacy_consents] (\n        [consent_id] NVARCHAR(256) NOT NULL PRIMARY KEY,\n        [tenant_id] NVARCHAR(64) NOT NULL,\n        [subject_id] NVARCHAR(128) NOT NULL,\n        [purpose] NVARCHAR(64) NOT NULL,\n        [legal_basis] NVARCHAR(32) NOT NULL,\n        [policy_version] NVARCHAR(32) NOT NULL,\n        [granted_at_secs] BIGINT NOT NULL,\n        [expires_at_secs] BIGINT NULL,\n        [revoked_at_secs] BIGINT NULL\n    );\n    CREATE INDEX [idx_linda_privacy_subject] ON [dbo].[linda_privacy_consents] ([tenant_id], [subject_id]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- GDPR / ISO 27701 Consent & Art. 17 Erasure Governance DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_privacy_consents\" (\n    \"consent_id\" VARCHAR2(256 CHAR) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"subject_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"purpose\" VARCHAR2(64 CHAR) NOT NULL,\n    \"legal_basis\" VARCHAR2(32 CHAR) NOT NULL,\n    \"policy_version\" VARCHAR2(32 CHAR) NOT NULL,\n    \"granted_at_secs\" NUMBER(19) NOT NULL,\n    \"expires_at_secs\" NUMBER(19),\n    \"revoked_at_secs\" NUMBER(19)\n);\nCREATE INDEX \"idx_linda_privacy_subject\" ON \"linda_privacy_consents\" (\"tenant_id\", \"subject_id\");\n".to_owned(),
        },
        MigrationTemplate::DistributedLeases => match backend {
            DatabaseBackend::Sqlite => "-- Cluster Distributed Leases & Monotonic Fencing Tokens DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_distributed_leases\" (\n    \"lease_key\" TEXT PRIMARY KEY NOT NULL,\n    \"owner_id\" TEXT NOT NULL,\n    \"fencing_token\" INTEGER NOT NULL DEFAULT 1,\n    \"acquired_at_millis\" INTEGER NOT NULL,\n    \"expires_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_leases_expiry\" ON \"linda_distributed_leases\" (\"expires_at_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Cluster Distributed Leases & Monotonic Fencing Tokens DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_distributed_leases\" (\n    \"lease_key\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"owner_id\" VARCHAR(128) NOT NULL,\n    \"fencing_token\" BIGINT NOT NULL DEFAULT 1,\n    \"acquired_at_millis\" BIGINT NOT NULL,\n    \"expires_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_leases_expiry\" ON \"linda_distributed_leases\" (\"expires_at_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Cluster Distributed Leases & Monotonic Fencing Tokens DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_distributed_leases` (\n    `lease_key` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `owner_id` VARCHAR(128) NOT NULL,\n    `fencing_token` BIGINT NOT NULL DEFAULT 1,\n    `acquired_at_millis` BIGINT NOT NULL,\n    `expires_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_leases_expiry` (`expires_at_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Cluster Distributed Leases & Monotonic Fencing Tokens DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_distributed_leases', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_distributed_leases] (\n        [lease_key] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [owner_id] NVARCHAR(128) NOT NULL,\n        [fencing_token] BIGINT NOT NULL DEFAULT 1,\n        [acquired_at_millis] BIGINT NOT NULL,\n        [expires_at_millis] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_leases_expiry] ON [dbo].[linda_distributed_leases] ([expires_at_millis]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Cluster Distributed Leases & Monotonic Fencing Tokens DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_distributed_leases\" (\n    \"lease_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"owner_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"fencing_token\" NUMBER(19) DEFAULT 1 NOT NULL,\n    \"acquired_at_millis\" NUMBER(19) NOT NULL,\n    \"expires_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_leases_expiry\" ON \"linda_distributed_leases\" (\"expires_at_millis\");\n".to_owned(),
        },
        MigrationTemplate::FinancialLedger => match backend {
            DatabaseBackend::Sqlite => "-- Pacioli Double-Entry Financial Ledger Postings DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_ledger_postings\" (\n    \"posting_id\" TEXT PRIMARY KEY NOT NULL,\n    \"tenant_id\" TEXT NOT NULL,\n    \"journal_id\" TEXT NOT NULL,\n    \"account_code\" TEXT NOT NULL,\n    \"side\" TEXT NOT NULL CHECK (\"side\" IN ('DEBIT', 'CREDIT')),\n    \"amount_minor\" INTEGER NOT NULL CHECK (\"amount_minor\" > 0),\n    \"currency\" TEXT NOT NULL,\n    \"posted_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_ledger_balance\" ON \"linda_ledger_postings\" (\"tenant_id\", \"account_code\", \"currency\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Pacioli Double-Entry Financial Ledger Postings DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_ledger_postings\" (\n    \"posting_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"journal_id\" VARCHAR(128) NOT NULL,\n    \"account_code\" VARCHAR(64) NOT NULL,\n    \"side\" VARCHAR(8) NOT NULL CHECK (\"side\" IN ('DEBIT', 'CREDIT')),\n    \"amount_minor\" BIGINT NOT NULL CHECK (\"amount_minor\" > 0),\n    \"currency\" CHAR(3) NOT NULL,\n    \"posted_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_ledger_balance\" ON \"linda_ledger_postings\" (\"tenant_id\", \"account_code\", \"currency\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Pacioli Double-Entry Financial Ledger Postings DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_ledger_postings` (\n    `posting_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `journal_id` VARCHAR(128) NOT NULL,\n    `account_code` VARCHAR(64) NOT NULL,\n    `side` VARCHAR(8) NOT NULL,\n    `amount_minor` BIGINT NOT NULL,\n    `currency` CHAR(3) NOT NULL,\n    `posted_at_millis` BIGINT NOT NULL,\n    CONSTRAINT `chk_linda_ledger_side` CHECK (`side` IN ('DEBIT', 'CREDIT')),\n    CONSTRAINT `chk_linda_ledger_amt` CHECK (`amount_minor` > 0),\n    INDEX `idx_linda_ledger_balance` (`tenant_id`, `account_code`, `currency`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Pacioli Double-Entry Financial Ledger Postings DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_ledger_postings', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_ledger_postings] (\n        [posting_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n        [tenant_id] NVARCHAR(64) NOT NULL,\n        [journal_id] NVARCHAR(128) NOT NULL,\n        [account_code] NVARCHAR(64) NOT NULL,\n        [side] NVARCHAR(8) NOT NULL CHECK ([side] IN (N'DEBIT', N'CREDIT')),\n        [amount_minor] BIGINT NOT NULL CHECK ([amount_minor] > 0),\n        [currency] NCHAR(3) NOT NULL,\n        [posted_at_millis] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_ledger_balance] ON [dbo].[linda_ledger_postings] ([tenant_id], [account_code], [currency]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Pacioli Double-Entry Financial Ledger Postings DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_ledger_postings\" (\n    \"posting_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"journal_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"account_code\" VARCHAR2(64 CHAR) NOT NULL,\n    \"side\" VARCHAR2(8 CHAR) NOT NULL CHECK (\"side\" IN ('DEBIT', 'CREDIT')),\n    \"amount_minor\" NUMBER(19) NOT NULL CHECK (\"amount_minor\" > 0),\n    \"currency\" CHAR(3 CHAR) NOT NULL,\n    \"posted_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_ledger_balance\" ON \"linda_ledger_postings\" (\"tenant_id\", \"account_code\", \"currency\");\n".to_owned(),
        },
        MigrationTemplate::WebAuthnPasskeys => match backend {
            DatabaseBackend::Sqlite => "-- W3C WebAuthn / FIDO2 Passkey Credentials & Clone-Detection DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_passkey_credentials\" (\n    \"credential_id\" TEXT PRIMARY KEY NOT NULL,\n    \"tenant_id\" TEXT NOT NULL,\n    \"subject_id\" TEXT NOT NULL,\n    \"public_key_cose_b64\" TEXT NOT NULL,\n    \"sign_count\" INTEGER NOT NULL DEFAULT 0,\n    \"backup_eligible\" INTEGER NOT NULL DEFAULT 0,\n    \"created_at_millis\" INTEGER NOT NULL,\n    \"last_used_at_millis\" INTEGER\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_passkey_subject\" ON \"linda_passkey_credentials\" (\"tenant_id\", \"subject_id\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- W3C WebAuthn / FIDO2 Passkey Credentials & Clone-Detection DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_passkey_credentials\" (\n    \"credential_id\" VARCHAR(256) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"subject_id\" VARCHAR(128) NOT NULL,\n    \"public_key_cose_b64\" TEXT NOT NULL,\n    \"sign_count\" BIGINT NOT NULL DEFAULT 0,\n    \"backup_eligible\" SMALLINT NOT NULL DEFAULT 0,\n    \"created_at_millis\" BIGINT NOT NULL,\n    \"last_used_at_millis\" BIGINT\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_passkey_subject\" ON \"linda_passkey_credentials\" (\"tenant_id\", \"subject_id\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- W3C WebAuthn / FIDO2 Passkey Credentials & Clone-Detection DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_passkey_credentials` (\n    `credential_id` VARCHAR(255) PRIMARY KEY NOT NULL,\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `subject_id` VARCHAR(128) NOT NULL,\n    `public_key_cose_b64` TEXT NOT NULL,\n    `sign_count` BIGINT NOT NULL DEFAULT 0,\n    `backup_eligible` SMALLINT NOT NULL DEFAULT 0,\n    `created_at_millis` BIGINT NOT NULL,\n    `last_used_at_millis` BIGINT NULL,\n    INDEX `idx_linda_passkey_subject` (`tenant_id`, `subject_id`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- W3C WebAuthn / FIDO2 Passkey Credentials & Clone-Detection DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_passkey_credentials', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_passkey_credentials] (\n        [credential_id] NVARCHAR(256) NOT NULL PRIMARY KEY,\n        [tenant_id] NVARCHAR(64) NOT NULL,\n        [subject_id] NVARCHAR(128) NOT NULL,\n        [public_key_cose_b64] NVARCHAR(MAX) NOT NULL,\n        [sign_count] BIGINT NOT NULL DEFAULT 0,\n        [backup_eligible] SMALLINT NOT NULL DEFAULT 0,\n        [created_at_millis] BIGINT NOT NULL,\n        [last_used_at_millis] BIGINT NULL\n    );\n    CREATE INDEX [idx_linda_passkey_subject] ON [dbo].[linda_passkey_credentials] ([tenant_id], [subject_id]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- W3C WebAuthn / FIDO2 Passkey Credentials & Clone-Detection DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_passkey_credentials\" (\n    \"credential_id\" VARCHAR2(256 CHAR) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"subject_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"public_key_cose_b64\" CLOB NOT NULL,\n    \"sign_count\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"backup_eligible\" NUMBER(5) DEFAULT 0 NOT NULL,\n    \"created_at_millis\" NUMBER(19) NOT NULL,\n    \"last_used_at_millis\" NUMBER(19)\n);\nCREATE INDEX \"idx_linda_passkey_subject\" ON \"linda_passkey_credentials\" (\"tenant_id\", \"subject_id\");\n".to_owned(),
        },
        MigrationTemplate::ShardTopology => match backend {
            DatabaseBackend::Sqlite => "-- Horizontal Consistent-Hash Shard Topology & Replica Map DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_shard_map\" (\n    \"shard_id\" TEXT PRIMARY KEY NOT NULL,\n    \"hash_start\" INTEGER NOT NULL,\n    \"hash_end\" INTEGER NOT NULL,\n    \"zone_id\" TEXT NOT NULL,\n    \"primary_alias\" TEXT NOT NULL,\n    \"replica_alias\" TEXT NOT NULL,\n    \"status\" TEXT NOT NULL,\n    \"updated_at_ms\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_shard_range\" ON \"linda_shard_map\" (\"hash_start\", \"hash_end\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Horizontal Consistent-Hash Shard Topology & Replica Map DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_shard_map\" (\n    \"shard_id\" VARCHAR(64) PRIMARY KEY NOT NULL,\n    \"hash_start\" BIGINT NOT NULL,\n    \"hash_end\" BIGINT NOT NULL,\n    \"zone_id\" VARCHAR(64) NOT NULL,\n    \"primary_alias\" VARCHAR(128) NOT NULL,\n    \"replica_alias\" VARCHAR(128) NOT NULL,\n    \"status\" VARCHAR(32) NOT NULL,\n    \"updated_at_ms\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_shard_range\" ON \"linda_shard_map\" (\"hash_start\", \"hash_end\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Horizontal Consistent-Hash Shard Topology & Replica Map DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_shard_map` (\n    `shard_id` VARCHAR(64) PRIMARY KEY NOT NULL,\n    `hash_start` BIGINT NOT NULL,\n    `hash_end` BIGINT NOT NULL,\n    `zone_id` VARCHAR(64) NOT NULL,\n    `primary_alias` VARCHAR(128) NOT NULL,\n    `replica_alias` VARCHAR(128) NOT NULL,\n    `status` VARCHAR(32) NOT NULL,\n    `updated_at_ms` BIGINT NOT NULL,\n    INDEX `idx_linda_shard_range` (`hash_start`, `hash_end`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Horizontal Consistent-Hash Shard Topology & Replica Map DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_shard_map', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_shard_map] (\n        [shard_id] NVARCHAR(64) NOT NULL PRIMARY KEY,\n        [hash_start] BIGINT NOT NULL,\n        [hash_end] BIGINT NOT NULL,\n        [zone_id] NVARCHAR(64) NOT NULL,\n        [primary_alias] NVARCHAR(128) NOT NULL,\n        [replica_alias] NVARCHAR(128) NOT NULL,\n        [status] NVARCHAR(32) NOT NULL,\n        [updated_at_ms] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_shard_range] ON [dbo].[linda_shard_map] ([hash_start], [hash_end]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Horizontal Consistent-Hash Shard Topology & Replica Map DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_shard_map\" (\n    \"shard_id\" VARCHAR2(64 CHAR) PRIMARY KEY NOT NULL,\n    \"hash_start\" NUMBER(19) NOT NULL,\n    \"hash_end\" NUMBER(19) NOT NULL,\n    \"zone_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"primary_alias\" VARCHAR2(128 CHAR) NOT NULL,\n    \"replica_alias\" VARCHAR2(128 CHAR) NOT NULL,\n    \"status\" VARCHAR2(32 CHAR) NOT NULL,\n    \"updated_at_ms\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_shard_range\" ON \"linda_shard_map\" (\"hash_start\", \"hash_end\");\n".to_owned(),
        },
        MigrationTemplate::TimeSeriesRollup => match backend {
            DatabaseBackend::Sqlite => "-- Append-Only Time-Series & Hourly Rollup DDL (SQLite WITHOUT ROWID)\nCREATE TABLE IF NOT EXISTS \"linda_timeseries_points\" (\n    \"point_id\" INTEGER PRIMARY KEY AUTOINCREMENT,\n    \"tenant_id\" TEXT NOT NULL,\n    \"metric_name\" TEXT NOT NULL,\n    \"recorded_at_secs\" INTEGER NOT NULL,\n    \"sample_value\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_timeseries_points_ts\" ON \"linda_timeseries_points\" (\"tenant_id\", \"metric_name\", \"recorded_at_secs\");\nCREATE TABLE IF NOT EXISTS \"linda_timeseries_hourly_rollup\" (\n    \"tenant_id\" TEXT NOT NULL,\n    \"metric_name\" TEXT NOT NULL,\n    \"bucket_hour_secs\" INTEGER NOT NULL,\n    \"sample_count\" INTEGER NOT NULL,\n    \"sum_value\" INTEGER NOT NULL,\n    \"min_value\" INTEGER NOT NULL,\n    \"max_value\" INTEGER NOT NULL,\n    PRIMARY KEY (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\")\n) WITHOUT ROWID;\n".to_owned(),
            DatabaseBackend::Postgres => "-- Append-Only Time-Series & Hourly Rollup DDL (PostgreSQL BRIN Index)\nCREATE TABLE IF NOT EXISTS \"linda_timeseries_points\" (\n    \"point_id\" BIGSERIAL PRIMARY KEY,\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"metric_name\" VARCHAR(128) NOT NULL,\n    \"recorded_at_secs\" BIGINT NOT NULL,\n    \"sample_value\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_timeseries_points_ts\" ON \"linda_timeseries_points\" USING BRIN (\"recorded_at_secs\");\nCREATE TABLE IF NOT EXISTS \"linda_timeseries_hourly_rollup\" (\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"metric_name\" VARCHAR(128) NOT NULL,\n    \"bucket_hour_secs\" BIGINT NOT NULL,\n    \"sample_count\" BIGINT NOT NULL,\n    \"sum_value\" BIGINT NOT NULL,\n    \"min_value\" BIGINT NOT NULL,\n    \"max_value\" BIGINT NOT NULL,\n    PRIMARY KEY (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\")\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Append-Only Time-Series & Hourly Rollup DDL (MySQL / MariaDB Clustered InnoDB)\nCREATE TABLE IF NOT EXISTS `linda_timeseries_points` (\n    `point_id` BIGINT NOT NULL AUTO_INCREMENT,\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `metric_name` VARCHAR(128) NOT NULL,\n    `recorded_at_secs` BIGINT NOT NULL,\n    `sample_value` BIGINT NOT NULL,\n    PRIMARY KEY (`tenant_id`, `metric_name`, `recorded_at_secs`, `point_id`),\n    KEY `idx_point_id` (`point_id`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_timeseries_hourly_rollup` (\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `metric_name` VARCHAR(128) NOT NULL,\n    `bucket_hour_secs` BIGINT NOT NULL,\n    `sample_count` BIGINT NOT NULL,\n    `sum_value` BIGINT NOT NULL,\n    `min_value` BIGINT NOT NULL,\n    `max_value` BIGINT NOT NULL,\n    PRIMARY KEY (`tenant_id`, `metric_name`, `bucket_hour_secs`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Append-Only Time-Series & Hourly Rollup DDL (Microsoft SQL Server Clustered)\nIF OBJECT_ID(N'dbo.linda_timeseries_points', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_timeseries_points] (\n        [point_id] BIGINT IDENTITY(1,1) NOT NULL,\n        [tenant_id] NVARCHAR(64) NOT NULL,\n        [metric_name] NVARCHAR(128) NOT NULL,\n        [recorded_at_secs] BIGINT NOT NULL,\n        [sample_value] BIGINT NOT NULL,\n        CONSTRAINT [PK_linda_timeseries_points] PRIMARY KEY CLUSTERED ([tenant_id], [metric_name], [recorded_at_secs], [point_id])\n    );\nEND;\nIF OBJECT_ID(N'dbo.linda_timeseries_hourly_rollup', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_timeseries_hourly_rollup] (\n        [tenant_id] NVARCHAR(64) NOT NULL,\n        [metric_name] NVARCHAR(128) NOT NULL,\n        [bucket_hour_secs] BIGINT NOT NULL,\n        [sample_count] BIGINT NOT NULL,\n        [sum_value] BIGINT NOT NULL,\n        [min_value] BIGINT NOT NULL,\n        [max_value] BIGINT NOT NULL,\n        CONSTRAINT [PK_linda_timeseries_hourly_rollup] PRIMARY KEY CLUSTERED ([tenant_id], [metric_name], [bucket_hour_secs])\n    );\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Append-Only Time-Series & Hourly Rollup DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_timeseries_points\" (\n    \"point_id\" NUMBER(19) GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"metric_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"recorded_at_secs\" NUMBER(19) NOT NULL,\n    \"sample_value\" NUMBER(19) NOT NULL\n);\nCREATE TABLE \"linda_timeseries_hourly_rollup\" (\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"metric_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"bucket_hour_secs\" NUMBER(19) NOT NULL,\n    \"sample_count\" NUMBER(19) NOT NULL,\n    \"sum_value\" NUMBER(19) NOT NULL,\n    \"min_value\" NUMBER(19) NOT NULL,\n    \"max_value\" NUMBER(19) NOT NULL,\n    CONSTRAINT \"PK_linda_ts_hourly_rollup\" PRIMARY KEY (\"tenant_id\", \"metric_name\", \"bucket_hour_secs\")\n);\n".to_owned(),
        },
        MigrationTemplate::StreamOffsets => match backend {
            DatabaseBackend::Sqlite => "-- Event-Stream Partition Consumer Offsets & Epoch Fencing DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_stream_consumer_offsets\" (\n    \"partition_key\" TEXT PRIMARY KEY NOT NULL,\n    \"consumer_group\" TEXT NOT NULL,\n    \"stream_topic\" TEXT NOT NULL,\n    \"partition_id\" INTEGER NOT NULL,\n    \"committed_offset\" INTEGER NOT NULL,\n    \"leader_epoch\" INTEGER NOT NULL DEFAULT 0,\n    \"owner_instance\" TEXT NOT NULL,\n    \"updated_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_stream_offsets_group\" ON \"linda_stream_consumer_offsets\" (\"consumer_group\", \"stream_topic\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Event-Stream Partition Consumer Offsets & Epoch Fencing DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_stream_consumer_offsets\" (\n    \"partition_key\" VARCHAR(256) PRIMARY KEY NOT NULL,\n    \"consumer_group\" VARCHAR(128) NOT NULL,\n    \"stream_topic\" VARCHAR(128) NOT NULL,\n    \"partition_id\" INTEGER NOT NULL,\n    \"committed_offset\" BIGINT NOT NULL,\n    \"leader_epoch\" BIGINT NOT NULL DEFAULT 0,\n    \"owner_instance\" VARCHAR(128) NOT NULL,\n    \"updated_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_stream_offsets_group\" ON \"linda_stream_consumer_offsets\" (\"consumer_group\", \"stream_topic\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Event-Stream Partition Consumer Offsets & Epoch Fencing DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_stream_consumer_offsets` (\n    `partition_key` VARCHAR(255) PRIMARY KEY NOT NULL,\n    `consumer_group` VARCHAR(128) NOT NULL,\n    `stream_topic` VARCHAR(128) NOT NULL,\n    `partition_id` INT NOT NULL,\n    `committed_offset` BIGINT NOT NULL,\n    `leader_epoch` BIGINT NOT NULL DEFAULT 0,\n    `owner_instance` VARCHAR(128) NOT NULL,\n    `updated_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_stream_offsets_group` (`consumer_group`, `stream_topic`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Event-Stream Partition Consumer Offsets & Epoch Fencing DDL (Microsoft SQL Server)\nIF OBJECT_ID(N'dbo.linda_stream_consumer_offsets', N'U') IS NULL\nBEGIN\n    CREATE TABLE [dbo].[linda_stream_consumer_offsets] (\n        [partition_key] NVARCHAR(256) NOT NULL PRIMARY KEY,\n        [consumer_group] NVARCHAR(128) NOT NULL,\n        [stream_topic] NVARCHAR(128) NOT NULL,\n        [partition_id] INT NOT NULL,\n        [committed_offset] BIGINT NOT NULL,\n        [leader_epoch] BIGINT NOT NULL DEFAULT 0,\n        [owner_instance] NVARCHAR(128) NOT NULL,\n        [updated_at_millis] BIGINT NOT NULL\n    );\n    CREATE INDEX [idx_linda_stream_offsets_group] ON [dbo].[linda_stream_consumer_offsets] ([consumer_group], [stream_topic]);\nEND;\n".to_owned(),
            DatabaseBackend::Oracle => "-- Event-Stream Partition Consumer Offsets & Epoch Fencing DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_stream_consumer_offsets\" (\n    \"partition_key\" VARCHAR2(256 CHAR) PRIMARY KEY NOT NULL,\n    \"consumer_group\" VARCHAR2(128 CHAR) NOT NULL,\n    \"stream_topic\" VARCHAR2(128 CHAR) NOT NULL,\n    \"partition_id\" NUMBER(10) NOT NULL,\n    \"committed_offset\" NUMBER(19) NOT NULL,\n    \"leader_epoch\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"owner_instance\" VARCHAR2(128 CHAR) NOT NULL,\n    \"updated_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_stream_offsets_group\" ON \"linda_stream_consumer_offsets\" (\"consumer_group\", \"stream_topic\");\n".to_owned(),
        },
        MigrationTemplate::XaTwoPhase => match backend {
            DatabaseBackend::Sqlite => "-- Cross-Shard 2PC / XA Global Transaction Coordinator DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_xa_transactions\" (\n    \"global_xid\" TEXT PRIMARY KEY NOT NULL,\n    \"tenant_id\" TEXT NOT NULL,\n    \"participant_shards\" TEXT NOT NULL,\n    \"xa_state\" TEXT NOT NULL,\n    \"coordinator_node\" TEXT NOT NULL,\n    \"deadline_millis\" INTEGER NOT NULL,\n    \"updated_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_xa_indoubt\" ON \"linda_xa_transactions\" (\"xa_state\", \"deadline_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Cross-Shard 2PC / XA Global Transaction Coordinator DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_xa_transactions\" (\n    \"global_xid\" VARCHAR(64) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR(64) NOT NULL,\n    \"participant_shards\" VARCHAR(512) NOT NULL,\n    \"xa_state\" VARCHAR(16) NOT NULL,\n    \"coordinator_node\" VARCHAR(128) NOT NULL,\n    \"deadline_millis\" BIGINT NOT NULL,\n    \"updated_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_xa_indoubt\" ON \"linda_xa_transactions\" (\"xa_state\", \"deadline_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Cross-Shard 2PC / XA Global Transaction Coordinator DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_xa_transactions` (\n    `global_xid` VARCHAR(64) PRIMARY KEY NOT NULL,\n    `tenant_id` VARCHAR(64) NOT NULL,\n    `participant_shards` VARCHAR(512) NOT NULL,\n    `xa_state` VARCHAR(16) NOT NULL,\n    `coordinator_node` VARCHAR(128) NOT NULL,\n    `deadline_millis` BIGINT NOT NULL,\n    `updated_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_xa_indoubt` (`xa_state`, `deadline_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Cross-Shard 2PC / XA Global Transaction Coordinator DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_xa_transactions', N'U') IS NULL\nCREATE TABLE [dbo].[linda_xa_transactions] (\n    [global_xid] NVARCHAR(64) NOT NULL PRIMARY KEY,\n    [tenant_id] NVARCHAR(64) NOT NULL,\n    [participant_shards] NVARCHAR(512) NOT NULL,\n    [xa_state] NVARCHAR(16) NOT NULL,\n    [coordinator_node] NVARCHAR(128) NOT NULL,\n    [deadline_millis] BIGINT NOT NULL,\n    [updated_at_millis] BIGINT NOT NULL\n);\nCREATE INDEX [idx_linda_xa_indoubt] ON [dbo].[linda_xa_transactions] ([xa_state], [deadline_millis]);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Cross-Shard 2PC / XA Global Transaction Coordinator DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_xa_transactions\" (\n    \"global_xid\" VARCHAR2(64 CHAR) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR2(64 CHAR) NOT NULL,\n    \"participant_shards\" VARCHAR2(512 CHAR) NOT NULL,\n    \"xa_state\" VARCHAR2(16 CHAR) NOT NULL,\n    \"coordinator_node\" VARCHAR2(128 CHAR) NOT NULL,\n    \"deadline_millis\" NUMBER(19) NOT NULL,\n    \"updated_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_xa_indoubt\" ON \"linda_xa_transactions\" (\"xa_state\", \"deadline_millis\");\n".to_owned(),
        },
        MigrationTemplate::OnlineBackfill => match backend {
            DatabaseBackend::Sqlite => "-- Zero-Downtime Expand/Contract Online Schema Backfill Checkpoints DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_schema_backfills\" (\n    \"migration_key\" TEXT PRIMARY KEY NOT NULL,\n    \"target_table\" TEXT NOT NULL,\n    \"last_cursor_pk\" INTEGER NOT NULL DEFAULT 0,\n    \"rows_migrated\" INTEGER NOT NULL DEFAULT 0,\n    \"status\" TEXT NOT NULL,\n    \"updated_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_backfills_status\" ON \"linda_schema_backfills\" (\"status\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Zero-Downtime Expand/Contract Online Schema Backfill Checkpoints DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_schema_backfills\" (\n    \"migration_key\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"target_table\" VARCHAR(128) NOT NULL,\n    \"last_cursor_pk\" BIGINT NOT NULL DEFAULT 0,\n    \"rows_migrated\" BIGINT NOT NULL DEFAULT 0,\n    \"status\" VARCHAR(32) NOT NULL,\n    \"updated_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_backfills_status\" ON \"linda_schema_backfills\" (\"status\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Zero-Downtime Expand/Contract Online Schema Backfill Checkpoints DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_schema_backfills` (\n    `migration_key` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `target_table` VARCHAR(128) NOT NULL,\n    `last_cursor_pk` BIGINT NOT NULL DEFAULT 0,\n    `rows_migrated` BIGINT NOT NULL DEFAULT 0,\n    `status` VARCHAR(32) NOT NULL,\n    `updated_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_backfills_status` (`status`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Zero-Downtime Expand/Contract Online Schema Backfill Checkpoints DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_schema_backfills', N'U') IS NULL\nCREATE TABLE [dbo].[linda_schema_backfills] (\n    [migration_key] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [target_table] NVARCHAR(128) NOT NULL,\n    [last_cursor_pk] BIGINT NOT NULL DEFAULT 0,\n    [rows_migrated] BIGINT NOT NULL DEFAULT 0,\n    [status] NVARCHAR(32) NOT NULL,\n    [updated_at_millis] BIGINT NOT NULL\n);\nCREATE INDEX [idx_linda_backfills_status] ON [dbo].[linda_schema_backfills] ([status]);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Zero-Downtime Expand/Contract Online Schema Backfill Checkpoints DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_schema_backfills\" (\n    \"migration_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"target_table\" VARCHAR2(128 CHAR) NOT NULL,\n    \"last_cursor_pk\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"rows_migrated\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"status\" VARCHAR2(32 CHAR) NOT NULL,\n    \"updated_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_backfills_status\" ON \"linda_schema_backfills\" (\"status\");\n".to_owned(),
        },
        MigrationTemplate::ProjectionWatermarks => match backend {
            DatabaseBackend::Sqlite => "-- CQRS Materialized Read-Model Projection Watermarks DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_projection_watermarks\" (\n    \"projection_name\" TEXT PRIMARY KEY NOT NULL,\n    \"source_stream\" TEXT NOT NULL,\n    \"last_event_seq\" INTEGER NOT NULL DEFAULT 0,\n    \"lag_events\" INTEGER NOT NULL DEFAULT 0,\n    \"updated_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_projection_lag\" ON \"linda_projection_watermarks\" (\"lag_events\" DESC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- CQRS Materialized Read-Model Projection Watermarks DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_projection_watermarks\" (\n    \"projection_name\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"source_stream\" VARCHAR(128) NOT NULL,\n    \"last_event_seq\" BIGINT NOT NULL DEFAULT 0,\n    \"lag_events\" BIGINT NOT NULL DEFAULT 0,\n    \"updated_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_projection_lag\" ON \"linda_projection_watermarks\" (\"lag_events\" DESC);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- CQRS Materialized Read-Model Projection Watermarks DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_projection_watermarks` (\n    `projection_name` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `source_stream` VARCHAR(128) NOT NULL,\n    `last_event_seq` BIGINT NOT NULL DEFAULT 0,\n    `lag_events` BIGINT NOT NULL DEFAULT 0,\n    `updated_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_projection_lag` (`lag_events`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- CQRS Materialized Read-Model Projection Watermarks DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_projection_watermarks', N'U') IS NULL\nCREATE TABLE [dbo].[linda_projection_watermarks] (\n    [projection_name] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [source_stream] NVARCHAR(128) NOT NULL,\n    [last_event_seq] BIGINT NOT NULL DEFAULT 0,\n    [lag_events] BIGINT NOT NULL DEFAULT 0,\n    [updated_at_millis] BIGINT NOT NULL\n);\nCREATE INDEX [idx_linda_projection_lag] ON [dbo].[linda_projection_watermarks] ([lag_events] DESC);\n".to_owned(),
            DatabaseBackend::Oracle => "-- CQRS Materialized Read-Model Projection Watermarks DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_projection_watermarks\" (\n    \"projection_name\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"source_stream\" VARCHAR2(128 CHAR) NOT NULL,\n    \"last_event_seq\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"lag_events\" NUMBER(19) DEFAULT 0 NOT NULL,\n    \"updated_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_projection_lag\" ON \"linda_projection_watermarks\" (\"lag_events\");\n".to_owned(),
        },
        MigrationTemplate::PartitionLifecycle => match backend {
            DatabaseBackend::Sqlite => "-- Time-Range Partition Lifecycle & Archival Retention Ledger DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_partition_ledger\" (\n    \"table_name\" TEXT NOT NULL,\n    \"partition_name\" TEXT NOT NULL,\n    \"lower_bound_millis\" INTEGER NOT NULL,\n    \"upper_bound_millis\" INTEGER NOT NULL,\n    \"lifecycle_state\" TEXT NOT NULL,\n    \"updated_at_millis\" INTEGER NOT NULL,\n    PRIMARY KEY (\"table_name\", \"partition_name\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_partition_expiry\" ON \"linda_partition_ledger\" (\"lifecycle_state\", \"upper_bound_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Time-Range Partition Lifecycle & Archival Retention Ledger DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_partition_ledger\" (\n    \"table_name\" VARCHAR(128) NOT NULL,\n    \"partition_name\" VARCHAR(128) NOT NULL,\n    \"lower_bound_millis\" BIGINT NOT NULL,\n    \"upper_bound_millis\" BIGINT NOT NULL,\n    \"lifecycle_state\" VARCHAR(32) NOT NULL,\n    \"updated_at_millis\" BIGINT NOT NULL,\n    PRIMARY KEY (\"table_name\", \"partition_name\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_partition_expiry\" ON \"linda_partition_ledger\" (\"lifecycle_state\", \"upper_bound_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Time-Range Partition Lifecycle & Archival Retention Ledger DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_partition_ledger` (\n    `table_name` VARCHAR(128) NOT NULL,\n    `partition_name` VARCHAR(128) NOT NULL,\n    `lower_bound_millis` BIGINT NOT NULL,\n    `upper_bound_millis` BIGINT NOT NULL,\n    `lifecycle_state` VARCHAR(32) NOT NULL,\n    `updated_at_millis` BIGINT NOT NULL,\n    PRIMARY KEY (`table_name`, `partition_name`),\n    INDEX `idx_linda_partition_expiry` (`lifecycle_state`, `upper_bound_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Time-Range Partition Lifecycle & Archival Retention Ledger DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_partition_ledger', N'U') IS NULL\nCREATE TABLE [dbo].[linda_partition_ledger] (\n    [table_name] NVARCHAR(128) NOT NULL,\n    [partition_name] NVARCHAR(128) NOT NULL,\n    [lower_bound_millis] BIGINT NOT NULL,\n    [upper_bound_millis] BIGINT NOT NULL,\n    [lifecycle_state] NVARCHAR(32) NOT NULL,\n    [updated_at_millis] BIGINT NOT NULL,\n    CONSTRAINT [pk_linda_partition_ledger] PRIMARY KEY ([table_name], [partition_name])\n);\nCREATE INDEX [idx_linda_partition_expiry] ON [dbo].[linda_partition_ledger] ([lifecycle_state], [upper_bound_millis]);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Time-Range Partition Lifecycle & Archival Retention Ledger DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_partition_ledger\" (\n    \"table_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"partition_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"lower_bound_millis\" NUMBER(19) NOT NULL,\n    \"upper_bound_millis\" NUMBER(19) NOT NULL,\n    \"lifecycle_state\" VARCHAR2(32 CHAR) NOT NULL,\n    \"updated_at_millis\" NUMBER(19) NOT NULL,\n    CONSTRAINT \"pk_linda_partition_ledger\" PRIMARY KEY (\"table_name\", \"partition_name\")\n);\nCREATE INDEX \"idx_linda_partition_expiry\" ON \"linda_partition_ledger\" (\"lifecycle_state\", \"upper_bound_millis\");\n".to_owned(),
        },
        MigrationTemplate::ColumnarTiers => match backend {
            DatabaseBackend::Sqlite => "-- HTAP Columnar Cold-Tier Compression Ledger DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_columnar_tiers\" (\n    \"partition_key\" TEXT PRIMARY KEY NOT NULL,\n    \"table_name\" TEXT NOT NULL,\n    \"compression_codec\" TEXT NOT NULL,\n    \"raw_bytes\" INTEGER NOT NULL,\n    \"compressed_bytes\" INTEGER NOT NULL,\n    \"compacted_at_millis\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_columnar_compacted\" ON \"linda_columnar_tiers\" (\"compacted_at_millis\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- HTAP Columnar Cold-Tier Compression Ledger DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_columnar_tiers\" (\n    \"partition_key\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"table_name\" VARCHAR(128) NOT NULL,\n    \"compression_codec\" VARCHAR(64) NOT NULL,\n    \"raw_bytes\" BIGINT NOT NULL,\n    \"compressed_bytes\" BIGINT NOT NULL,\n    \"compacted_at_millis\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_columnar_compacted\" ON \"linda_columnar_tiers\" (\"compacted_at_millis\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- HTAP Columnar Cold-Tier Compression Ledger DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_columnar_tiers` (\n    `partition_key` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `table_name` VARCHAR(128) NOT NULL,\n    `compression_codec` VARCHAR(64) NOT NULL,\n    `raw_bytes` BIGINT NOT NULL,\n    `compressed_bytes` BIGINT NOT NULL,\n    `compacted_at_millis` BIGINT NOT NULL,\n    INDEX `idx_linda_columnar_compacted` (`compacted_at_millis`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- HTAP Columnar Cold-Tier Compression Ledger DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_columnar_tiers', N'U') IS NULL\nCREATE TABLE [dbo].[linda_columnar_tiers] (\n    [partition_key] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [table_name] NVARCHAR(128) NOT NULL,\n    [compression_codec] NVARCHAR(64) NOT NULL,\n    [raw_bytes] BIGINT NOT NULL,\n    [compressed_bytes] BIGINT NOT NULL,\n    [compacted_at_millis] BIGINT NOT NULL\n);\nCREATE INDEX [idx_linda_columnar_compacted] ON [dbo].[linda_columnar_tiers] ([compacted_at_millis]);\n".to_owned(),
            DatabaseBackend::Oracle => "-- HTAP Columnar Cold-Tier Compression Ledger DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_columnar_tiers\" (\n    \"partition_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"table_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"compression_codec\" VARCHAR2(64 CHAR) NOT NULL,\n    \"raw_bytes\" NUMBER(19) NOT NULL,\n    \"compressed_bytes\" NUMBER(19) NOT NULL,\n    \"compacted_at_millis\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_columnar_compacted\" ON \"linda_columnar_tiers\" (\"compacted_at_millis\");\n".to_owned(),
        },
        MigrationTemplate::RebacTuples => match backend {
            DatabaseBackend::Sqlite => "-- Google Zanzibar ReBAC Relation Tuples & Zookie Causal Consistency DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_rebac_tuples\" (\n    \"tuple_id\" TEXT PRIMARY KEY NOT NULL,\n    \"namespace\" TEXT NOT NULL,\n    \"object_id\" TEXT NOT NULL,\n    \"relation\" TEXT NOT NULL,\n    \"subject_key\" TEXT NOT NULL,\n    \"zookie_seq\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_rebac_obj_rel\" ON \"linda_rebac_tuples\" (\"namespace\", \"object_id\", \"relation\", \"zookie_seq\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Google Zanzibar ReBAC Relation Tuples & Zookie Causal Consistency DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_rebac_tuples\" (\n    \"tuple_id\" VARCHAR(255) PRIMARY KEY NOT NULL,\n    \"namespace\" VARCHAR(64) NOT NULL,\n    \"object_id\" VARCHAR(128) NOT NULL,\n    \"relation\" VARCHAR(64) NOT NULL,\n    \"subject_key\" VARCHAR(192) NOT NULL,\n    \"zookie_seq\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_rebac_obj_rel\" ON \"linda_rebac_tuples\" (\"namespace\", \"object_id\", \"relation\") INCLUDE (\"subject_key\", \"zookie_seq\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Google Zanzibar ReBAC Relation Tuples & Zookie Causal Consistency DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_rebac_tuples` (\n    `tuple_id` VARCHAR(255) PRIMARY KEY NOT NULL,\n    `namespace` VARCHAR(64) NOT NULL,\n    `object_id` VARCHAR(128) NOT NULL,\n    `relation` VARCHAR(64) NOT NULL,\n    `subject_key` VARCHAR(192) NOT NULL,\n    `zookie_seq` BIGINT NOT NULL,\n    INDEX `idx_linda_rebac_obj_rel` (`namespace`, `object_id`, `relation`, `zookie_seq`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Google Zanzibar ReBAC Relation Tuples & Zookie Causal Consistency DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_rebac_tuples', N'U') IS NULL\nCREATE TABLE [dbo].[linda_rebac_tuples] (\n    [tuple_id] NVARCHAR(255) NOT NULL PRIMARY KEY,\n    [namespace] NVARCHAR(64) NOT NULL,\n    [object_id] NVARCHAR(128) NOT NULL,\n    [relation] NVARCHAR(64) NOT NULL,\n    [subject_key] NVARCHAR(192) NOT NULL,\n    [zookie_seq] BIGINT NOT NULL\n);\nCREATE INDEX [idx_linda_rebac_obj_rel] ON [dbo].[linda_rebac_tuples] ([namespace], [object_id], [relation], [zookie_seq]);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Google Zanzibar ReBAC Relation Tuples & Zookie Causal Consistency DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_rebac_tuples\" (\n    \"tuple_id\" VARCHAR2(255 CHAR) PRIMARY KEY NOT NULL,\n    \"namespace\" VARCHAR2(64 CHAR) NOT NULL,\n    \"object_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"relation\" VARCHAR2(64 CHAR) NOT NULL,\n    \"subject_key\" VARCHAR2(192 CHAR) NOT NULL,\n    \"zookie_seq\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_rebac_obj_rel\" ON \"linda_rebac_tuples\" (\"namespace\", \"object_id\", \"relation\", \"zookie_seq\");\n".to_owned(),
        },
        MigrationTemplate::ErasureShards => match backend {
            DatabaseBackend::Sqlite => "-- Reed-Solomon (k + m) Erasure-Coded Cold Storage Shard Manifest DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_erasure_shards\" (\n    \"shard_id\" TEXT PRIMARY KEY NOT NULL,\n    \"object_key\" TEXT NOT NULL,\n    \"shard_idx\" INTEGER NOT NULL,\n    \"data_k\" INTEGER NOT NULL,\n    \"parity_m\" INTEGER NOT NULL,\n    \"shard_bytes\" INTEGER NOT NULL,\n    \"sha256_hex\" TEXT NOT NULL,\n    \"storage_zone\" TEXT NOT NULL,\n    \"status\" TEXT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_erasure_shards_stripe\" ON \"linda_erasure_shards\" (\"object_key\", \"status\", \"storage_zone\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Reed-Solomon (k + m) Erasure-Coded Cold Storage Shard Manifest DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_erasure_shards\" (\n    \"shard_id\" VARCHAR(255) PRIMARY KEY NOT NULL,\n    \"object_key\" VARCHAR(192) NOT NULL,\n    \"shard_idx\" INTEGER NOT NULL,\n    \"data_k\" INTEGER NOT NULL,\n    \"parity_m\" INTEGER NOT NULL,\n    \"shard_bytes\" BIGINT NOT NULL,\n    \"sha256_hex\" CHAR(64) NOT NULL,\n    \"storage_zone\" VARCHAR(64) NOT NULL,\n    \"status\" VARCHAR(32) NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_erasure_shards_stripe\" ON \"linda_erasure_shards\" (\"object_key\", \"status\") INCLUDE (\"storage_zone\", \"shard_idx\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Reed-Solomon (k + m) Erasure-Coded Cold Storage Shard Manifest DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_erasure_shards` (\n    `shard_id` VARCHAR(255) PRIMARY KEY NOT NULL,\n    `object_key` VARCHAR(192) NOT NULL,\n    `shard_idx` INT NOT NULL,\n    `data_k` INT NOT NULL,\n    `parity_m` INT NOT NULL,\n    `shard_bytes` BIGINT NOT NULL,\n    `sha256_hex` CHAR(64) NOT NULL,\n    `storage_zone` VARCHAR(64) NOT NULL,\n    `status` VARCHAR(32) NOT NULL,\n    INDEX `idx_linda_erasure_shards_stripe` (`object_key`, `status`, `storage_zone`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Reed-Solomon (k + m) Erasure-Coded Cold Storage Shard Manifest DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_erasure_shards', N'U') IS NULL\nCREATE TABLE [dbo].[linda_erasure_shards] (\n    [shard_id] NVARCHAR(255) NOT NULL PRIMARY KEY,\n    [object_key] NVARCHAR(192) NOT NULL,\n    [shard_idx] INT NOT NULL,\n    [data_k] INT NOT NULL,\n    [parity_m] INT NOT NULL,\n    [shard_bytes] BIGINT NOT NULL,\n    [sha256_hex] CHAR(64) NOT NULL,\n    [storage_zone] NVARCHAR(64) NOT NULL,\n    [status] NVARCHAR(32) NOT NULL,\n    INDEX [idx_linda_erasure_shards_stripe] NONCLUSTERED ([object_key], [status], [storage_zone])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Reed-Solomon (k + m) Erasure-Coded Cold Storage Shard Manifest DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_erasure_shards\" (\n    \"shard_id\" VARCHAR2(255 CHAR) PRIMARY KEY NOT NULL,\n    \"object_key\" VARCHAR2(192 CHAR) NOT NULL,\n    \"shard_idx\" NUMBER(10) NOT NULL,\n    \"data_k\" NUMBER(10) NOT NULL,\n    \"parity_m\" NUMBER(10) NOT NULL,\n    \"shard_bytes\" NUMBER(19) NOT NULL,\n    \"sha256_hex\" CHAR(64 CHAR) NOT NULL,\n    \"storage_zone\" VARCHAR2(64 CHAR) NOT NULL,\n    \"status\" VARCHAR2(32 CHAR) NOT NULL\n);\nCREATE INDEX \"idx_linda_erasure_shards_stripe\" ON \"linda_erasure_shards\" (\"object_key\", \"status\", \"storage_zone\");\n".to_owned(),
        },
        MigrationTemplate::DedupChunks => match backend {
            DatabaseBackend::Sqlite => "-- FastCDC Content-Addressed Deduplication Chunk Manifest & GC DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_dedup_chunks\" (\n    \"chunk_sha256\" TEXT PRIMARY KEY NOT NULL,\n    \"byte_length\" INTEGER NOT NULL,\n    \"ref_count\" INTEGER NOT NULL,\n    \"storage_uri\" TEXT NOT NULL,\n    \"compression_codec\" TEXT NOT NULL,\n    \"updated_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_dedup_chunks_gc\" ON \"linda_dedup_chunks\" (\"ref_count\", \"updated_at_secs\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- FastCDC Content-Addressed Deduplication Chunk Manifest & GC DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_dedup_chunks\" (\n    \"chunk_sha256\" CHAR(64) PRIMARY KEY NOT NULL,\n    \"byte_length\" BIGINT NOT NULL,\n    \"ref_count\" BIGINT NOT NULL,\n    \"storage_uri\" VARCHAR(512) NOT NULL,\n    \"compression_codec\" VARCHAR(32) NOT NULL,\n    \"updated_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_dedup_chunks_gc\" ON \"linda_dedup_chunks\" (\"ref_count\", \"updated_at_secs\") INCLUDE (\"byte_length\", \"storage_uri\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- FastCDC Content-Addressed Deduplication Chunk Manifest & GC DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_dedup_chunks` (\n    `chunk_sha256` CHAR(64) PRIMARY KEY NOT NULL,\n    `byte_length` BIGINT NOT NULL,\n    `ref_count` BIGINT NOT NULL,\n    `storage_uri` VARCHAR(512) NOT NULL,\n    `compression_codec` VARCHAR(32) NOT NULL,\n    `updated_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_dedup_chunks_gc` (`ref_count`, `updated_at_secs`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- FastCDC Content-Addressed Deduplication Chunk Manifest & GC DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_dedup_chunks', N'U') IS NULL\nCREATE TABLE [dbo].[linda_dedup_chunks] (\n    [chunk_sha256] CHAR(64) NOT NULL PRIMARY KEY,\n    [byte_length] BIGINT NOT NULL,\n    [ref_count] BIGINT NOT NULL,\n    [storage_uri] NVARCHAR(512) NOT NULL,\n    [compression_codec] NVARCHAR(32) NOT NULL,\n    [updated_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_dedup_chunks_gc] NONCLUSTERED ([ref_count], [updated_at_secs])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- FastCDC Content-Addressed Deduplication Chunk Manifest & GC DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_dedup_chunks\" (\n    \"chunk_sha256\" CHAR(64 CHAR) PRIMARY KEY NOT NULL,\n    \"byte_length\" NUMBER(19) NOT NULL,\n    \"ref_count\" NUMBER(19) NOT NULL,\n    \"storage_uri\" VARCHAR2(512 CHAR) NOT NULL,\n    \"compression_codec\" VARCHAR2(32 CHAR) NOT NULL,\n    \"updated_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_dedup_chunks_gc\" ON \"linda_dedup_chunks\" (\"ref_count\", \"updated_at_secs\");\n".to_owned(),
        },
        MigrationTemplate::BanditArms => match backend {
            DatabaseBackend::Sqlite => "-- Multi-Armed Bandit (Thompson Sampling / UCB1) Posterior Arms DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_bandit_arms\" (\n    \"arm_key\" TEXT PRIMARY KEY NOT NULL,\n    \"experiment_id\" TEXT NOT NULL,\n    \"route_target\" TEXT NOT NULL,\n    \"alpha_milli\" INTEGER NOT NULL,\n    \"beta_milli\" INTEGER NOT NULL,\n    \"total_pulls\" INTEGER NOT NULL,\n    \"ewma_latency_us\" INTEGER NOT NULL,\n    \"updated_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_bandit_arms_exp\" ON \"linda_bandit_arms\" (\"experiment_id\", \"updated_at_secs\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Multi-Armed Bandit (Thompson Sampling / UCB1) Posterior Arms DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_bandit_arms\" (\n    \"arm_key\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"experiment_id\" VARCHAR(96) NOT NULL,\n    \"route_target\" VARCHAR(512) NOT NULL,\n    \"alpha_milli\" BIGINT NOT NULL,\n    \"beta_milli\" BIGINT NOT NULL,\n    \"total_pulls\" BIGINT NOT NULL,\n    \"ewma_latency_us\" BIGINT NOT NULL,\n    \"updated_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_bandit_arms_exp\" ON \"linda_bandit_arms\" (\"experiment_id\", \"updated_at_secs\") INCLUDE (\"alpha_milli\", \"beta_milli\", \"route_target\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Multi-Armed Bandit (Thompson Sampling / UCB1) Posterior Arms DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_bandit_arms` (\n    `arm_key` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `experiment_id` VARCHAR(96) NOT NULL,\n    `route_target` VARCHAR(512) NOT NULL,\n    `alpha_milli` BIGINT NOT NULL,\n    `beta_milli` BIGINT NOT NULL,\n    `total_pulls` BIGINT NOT NULL,\n    `ewma_latency_us` BIGINT NOT NULL,\n    `updated_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_bandit_arms_exp` (`experiment_id`, `updated_at_secs`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Multi-Armed Bandit (Thompson Sampling / UCB1) Posterior Arms DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_bandit_arms', N'U') IS NULL\nCREATE TABLE [dbo].[linda_bandit_arms] (\n    [arm_key] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [experiment_id] NVARCHAR(96) NOT NULL,\n    [route_target] NVARCHAR(512) NOT NULL,\n    [alpha_milli] BIGINT NOT NULL,\n    [beta_milli] BIGINT NOT NULL,\n    [total_pulls] BIGINT NOT NULL,\n    [ewma_latency_us] BIGINT NOT NULL,\n    [updated_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_bandit_arms_exp] NONCLUSTERED ([experiment_id], [updated_at_secs])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Multi-Armed Bandit (Thompson Sampling / UCB1) Posterior Arms DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_bandit_arms\" (\n    \"arm_key\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"experiment_id\" VARCHAR2(96 CHAR) NOT NULL,\n    \"route_target\" VARCHAR2(512 CHAR) NOT NULL,\n    \"alpha_milli\" NUMBER(19) NOT NULL,\n    \"beta_milli\" NUMBER(19) NOT NULL,\n    \"total_pulls\" NUMBER(19) NOT NULL,\n    \"ewma_latency_us\" NUMBER(19) NOT NULL,\n    \"updated_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_bandit_arms_exp\" ON \"linda_bandit_arms\" (\"experiment_id\", \"updated_at_secs\");\n".to_owned(),
        },
        MigrationTemplate::KmsEnvelopes => match backend {
            DatabaseBackend::Sqlite => "-- ChaCha20-Poly1305 Envelope KMS Wrapped DEK & Key-Rotation DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_kms_envelopes\" (\n    \"resource_id\" TEXT PRIMARY KEY NOT NULL,\n    \"tenant_id\" TEXT NOT NULL,\n    \"kek_version\" INTEGER NOT NULL,\n    \"wrapped_dek_hex\" TEXT NOT NULL,\n    \"dek_nonce_hex\" TEXT NOT NULL,\n    \"dek_tag_hex\" TEXT NOT NULL,\n    \"rotated_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_kms_envelopes_kek_ver\" ON \"linda_kms_envelopes\" (\"kek_version\", \"rotated_at_secs\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- ChaCha20-Poly1305 Envelope KMS Wrapped DEK & Key-Rotation DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_kms_envelopes\" (\n    \"resource_id\" VARCHAR(192) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR(96) NOT NULL,\n    \"kek_version\" BIGINT NOT NULL,\n    \"wrapped_dek_hex\" VARCHAR(128) NOT NULL,\n    \"dek_nonce_hex\" VARCHAR(48) NOT NULL,\n    \"dek_tag_hex\" VARCHAR(64) NOT NULL,\n    \"rotated_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_kms_envelopes_kek_ver\" ON \"linda_kms_envelopes\" (\"kek_version\", \"rotated_at_secs\") INCLUDE (\"tenant_id\", \"wrapped_dek_hex\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- ChaCha20-Poly1305 Envelope KMS Wrapped DEK & Key-Rotation DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_kms_envelopes` (\n    `resource_id` VARCHAR(192) PRIMARY KEY NOT NULL,\n    `tenant_id` VARCHAR(96) NOT NULL,\n    `kek_version` BIGINT NOT NULL,\n    `wrapped_dek_hex` VARCHAR(128) NOT NULL,\n    `dek_nonce_hex` VARCHAR(48) NOT NULL,\n    `dek_tag_hex` VARCHAR(64) NOT NULL,\n    `rotated_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_kms_envelopes_kek_ver` (`kek_version`, `rotated_at_secs`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- ChaCha20-Poly1305 Envelope KMS Wrapped DEK & Key-Rotation DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_kms_envelopes', N'U') IS NULL\nCREATE TABLE [dbo].[linda_kms_envelopes] (\n    [resource_id] NVARCHAR(192) NOT NULL PRIMARY KEY,\n    [tenant_id] NVARCHAR(96) NOT NULL,\n    [kek_version] BIGINT NOT NULL,\n    [wrapped_dek_hex] NVARCHAR(128) NOT NULL,\n    [dek_nonce_hex] NVARCHAR(48) NOT NULL,\n    [dek_tag_hex] NVARCHAR(64) NOT NULL,\n    [rotated_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_kms_envelopes_kek_ver] NONCLUSTERED ([kek_version], [rotated_at_secs])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- ChaCha20-Poly1305 Envelope KMS Wrapped DEK & Key-Rotation DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_kms_envelopes\" (\n    \"resource_id\" VARCHAR2(192 CHAR) PRIMARY KEY NOT NULL,\n    \"tenant_id\" VARCHAR2(96 CHAR) NOT NULL,\n    \"kek_version\" NUMBER(19) NOT NULL,\n    \"wrapped_dek_hex\" VARCHAR2(128 CHAR) NOT NULL,\n    \"dek_nonce_hex\" VARCHAR2(48 CHAR) NOT NULL,\n    \"dek_tag_hex\" VARCHAR2(64 CHAR) NOT NULL,\n    \"rotated_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_kms_envelopes_kek_ver\" ON \"linda_kms_envelopes\" (\"kek_version\", \"rotated_at_secs\");\n".to_owned(),
        },
        MigrationTemplate::ThresholdShares => match backend {
            DatabaseBackend::Sqlite => "-- Shamir (t, n) Threshold Custodian Key-Ceremony & Unseal Quorum DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_threshold_shares\" (\n    \"share_id\" TEXT PRIMARY KEY NOT NULL,\n    \"ceremony_id\" TEXT NOT NULL,\n    \"custodian_principal\" TEXT NOT NULL,\n    \"share_index\" INTEGER NOT NULL,\n    \"threshold_t\" INTEGER NOT NULL,\n    \"commitment_sha256_hex\" TEXT NOT NULL,\n    \"sealed_share_hex\" TEXT NOT NULL,\n    \"submitted_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_threshold_shares_ceremony\" ON \"linda_threshold_shares\" (\"ceremony_id\", \"share_index\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Shamir (t, n) Threshold Custodian Key-Ceremony & Unseal Quorum DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_threshold_shares\" (\n    \"share_id\" VARCHAR(160) PRIMARY KEY NOT NULL,\n    \"ceremony_id\" VARCHAR(96) NOT NULL,\n    \"custodian_principal\" VARCHAR(192) NOT NULL,\n    \"share_index\" BIGINT NOT NULL,\n    \"threshold_t\" BIGINT NOT NULL,\n    \"commitment_sha256_hex\" VARCHAR(64) NOT NULL,\n    \"sealed_share_hex\" TEXT NOT NULL,\n    \"submitted_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_threshold_shares_ceremony\" ON \"linda_threshold_shares\" (\"ceremony_id\", \"share_index\") INCLUDE (\"commitment_sha256_hex\", \"custodian_principal\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Shamir (t, n) Threshold Custodian Key-Ceremony & Unseal Quorum DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_threshold_shares` (\n    `share_id` VARCHAR(160) PRIMARY KEY NOT NULL,\n    `ceremony_id` VARCHAR(96) NOT NULL,\n    `custodian_principal` VARCHAR(192) NOT NULL,\n    `share_index` BIGINT NOT NULL,\n    `threshold_t` BIGINT NOT NULL,\n    `commitment_sha256_hex` VARCHAR(64) NOT NULL,\n    `sealed_share_hex` TEXT NOT NULL,\n    `submitted_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_threshold_shares_ceremony` (`ceremony_id`, `share_index`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Shamir (t, n) Threshold Custodian Key-Ceremony & Unseal Quorum DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_threshold_shares', N'U') IS NULL\nCREATE TABLE [dbo].[linda_threshold_shares] (\n    [share_id] NVARCHAR(160) NOT NULL PRIMARY KEY,\n    [ceremony_id] NVARCHAR(96) NOT NULL,\n    [custodian_principal] NVARCHAR(192) NOT NULL,\n    [share_index] BIGINT NOT NULL,\n    [threshold_t] BIGINT NOT NULL,\n    [commitment_sha256_hex] NVARCHAR(64) NOT NULL,\n    [sealed_share_hex] NVARCHAR(MAX) NOT NULL,\n    [submitted_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_threshold_shares_ceremony] NONCLUSTERED ([ceremony_id], [share_index])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Shamir (t, n) Threshold Custodian Key-Ceremony & Unseal Quorum DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_threshold_shares\" (\n    \"share_id\" VARCHAR2(160 CHAR) PRIMARY KEY NOT NULL,\n    \"ceremony_id\" VARCHAR2(96 CHAR) NOT NULL,\n    \"custodian_principal\" VARCHAR2(192 CHAR) NOT NULL,\n    \"share_index\" NUMBER(10) NOT NULL,\n    \"threshold_t\" NUMBER(10) NOT NULL,\n    \"commitment_sha256_hex\" VARCHAR2(64 CHAR) NOT NULL,\n    \"sealed_share_hex\" CLOB NOT NULL,\n    \"submitted_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_threshold_shares_ceremony\" ON \"linda_threshold_shares\" (\"ceremony_id\", \"share_index\");\n".to_owned(),
        },
        MigrationTemplate::EpaxosInstances => match backend {
            DatabaseBackend::Sqlite => "-- Moraru-Andersen-Kaminsky EPaxos Leaderless Instance Log & Dependency Graph DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_epaxos_instances\" (\n    \"slot_key\" TEXT PRIMARY KEY NOT NULL,\n    \"replica_id\" INTEGER NOT NULL,\n    \"instance_seq\" INTEGER NOT NULL,\n    \"ballot_epoch\" INTEGER NOT NULL,\n    \"committed_seq\" INTEGER NOT NULL,\n    \"deps_csv\" TEXT NOT NULL,\n    \"status\" TEXT NOT NULL,\n    \"command_payload_hex\" TEXT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_epaxos_instances_status_seq\" ON \"linda_epaxos_instances\" (\"status\", \"committed_seq\", \"replica_id\", \"instance_seq\");\n".to_owned(),
            DatabaseBackend::Postgres => "-- Moraru-Andersen-Kaminsky EPaxos Leaderless Instance Log & Dependency Graph DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_epaxos_instances\" (\n    \"slot_key\" VARCHAR(96) PRIMARY KEY NOT NULL,\n    \"replica_id\" BIGINT NOT NULL,\n    \"instance_seq\" BIGINT NOT NULL,\n    \"ballot_epoch\" BIGINT NOT NULL,\n    \"committed_seq\" BIGINT NOT NULL,\n    \"deps_csv\" TEXT NOT NULL,\n    \"status\" VARCHAR(24) NOT NULL,\n    \"command_payload_hex\" TEXT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_epaxos_instances_status_seq\" ON \"linda_epaxos_instances\" (\"status\", \"committed_seq\", \"replica_id\", \"instance_seq\") INCLUDE (\"deps_csv\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Moraru-Andersen-Kaminsky EPaxos Leaderless Instance Log & Dependency Graph DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_epaxos_instances` (\n    `slot_key` VARCHAR(96) PRIMARY KEY NOT NULL,\n    `replica_id` BIGINT NOT NULL,\n    `instance_seq` BIGINT NOT NULL,\n    `ballot_epoch` BIGINT NOT NULL,\n    `committed_seq` BIGINT NOT NULL,\n    `deps_csv` TEXT NOT NULL,\n    `status` VARCHAR(24) NOT NULL,\n    `command_payload_hex` MEDIUMTEXT NOT NULL,\n    INDEX `idx_linda_epaxos_instances_status_seq` (`status`, `committed_seq`, `replica_id`, `instance_seq`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Moraru-Andersen-Kaminsky EPaxos Leaderless Instance Log & Dependency Graph DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_epaxos_instances', N'U') IS NULL\nCREATE TABLE [dbo].[linda_epaxos_instances] (\n    [slot_key] NVARCHAR(96) NOT NULL PRIMARY KEY,\n    [replica_id] BIGINT NOT NULL,\n    [instance_seq] BIGINT NOT NULL,\n    [ballot_epoch] BIGINT NOT NULL,\n    [committed_seq] BIGINT NOT NULL,\n    [deps_csv] NVARCHAR(MAX) NOT NULL,\n    [status] NVARCHAR(24) NOT NULL,\n    [command_payload_hex] NVARCHAR(MAX) NOT NULL,\n    INDEX [idx_linda_epaxos_instances_status_seq] NONCLUSTERED ([status], [committed_seq], [replica_id], [instance_seq])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Moraru-Andersen-Kaminsky EPaxos Leaderless Instance Log & Dependency Graph DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_epaxos_instances\" (\n    \"slot_key\" VARCHAR2(96 CHAR) PRIMARY KEY NOT NULL,\n    \"replica_id\" NUMBER(10) NOT NULL,\n    \"instance_seq\" NUMBER(19) NOT NULL,\n    \"ballot_epoch\" NUMBER(19) NOT NULL,\n    \"committed_seq\" NUMBER(19) NOT NULL,\n    \"deps_csv\" CLOB NOT NULL,\n    \"status\" VARCHAR2(24 CHAR) NOT NULL,\n    \"command_payload_hex\" CLOB NOT NULL\n);\nCREATE INDEX \"idx_linda_epaxos_instances_status_seq\" ON \"linda_epaxos_instances\" (\"status\", \"committed_seq\", \"replica_id\", \"instance_seq\");\n".to_owned(),
        },
        MigrationTemplate::DistributedSnapshots => match backend {
            DatabaseBackend::Sqlite => "-- Chandy-Lamport Consistent Distributed Global Snapshot & Stream Barrier DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_distributed_snapshots\" (\n    \"cut_id\" TEXT PRIMARY KEY NOT NULL,\n    \"stream_topology\" TEXT NOT NULL,\n    \"epoch\" INTEGER NOT NULL,\n    \"operator_id\" TEXT NOT NULL,\n    \"in_flight_count\" INTEGER NOT NULL,\n    \"cut_digest_sha256_hex\" TEXT NOT NULL,\n    \"state_blob_uri\" TEXT NOT NULL,\n    \"completed_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_distributed_snapshots_topology_epoch\" ON \"linda_distributed_snapshots\" (\"stream_topology\", \"epoch\" DESC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Chandy-Lamport Consistent Distributed Global Snapshot & Stream Barrier DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_distributed_snapshots\" (\n    \"cut_id\" VARCHAR(160) PRIMARY KEY NOT NULL,\n    \"stream_topology\" VARCHAR(128) NOT NULL,\n    \"epoch\" BIGINT NOT NULL,\n    \"operator_id\" VARCHAR(96) NOT NULL,\n    \"in_flight_count\" BIGINT NOT NULL,\n    \"cut_digest_sha256_hex\" CHAR(64) NOT NULL,\n    \"state_blob_uri\" VARCHAR(512) NOT NULL,\n    \"completed_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_distributed_snapshots_topology_epoch\" ON \"linda_distributed_snapshots\" (\"stream_topology\", \"epoch\" DESC) INCLUDE (\"cut_digest_sha256_hex\", \"state_blob_uri\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Chandy-Lamport Consistent Distributed Global Snapshot & Stream Barrier DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_distributed_snapshots` (\n    `cut_id` VARCHAR(160) PRIMARY KEY NOT NULL,\n    `stream_topology` VARCHAR(128) NOT NULL,\n    `epoch` BIGINT NOT NULL,\n    `operator_id` VARCHAR(96) NOT NULL,\n    `in_flight_count` BIGINT NOT NULL,\n    `cut_digest_sha256_hex` CHAR(64) NOT NULL,\n    `state_blob_uri` VARCHAR(512) NOT NULL,\n    `completed_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_distributed_snapshots_topology_epoch` (`stream_topology`, `epoch` DESC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Chandy-Lamport Consistent Distributed Global Snapshot & Stream Barrier DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_distributed_snapshots', N'U') IS NULL\nCREATE TABLE [dbo].[linda_distributed_snapshots] (\n    [cut_id] NVARCHAR(160) NOT NULL PRIMARY KEY,\n    [stream_topology] NVARCHAR(128) NOT NULL,\n    [epoch] BIGINT NOT NULL,\n    [operator_id] NVARCHAR(96) NOT NULL,\n    [in_flight_count] BIGINT NOT NULL,\n    [cut_digest_sha256_hex] CHAR(64) NOT NULL,\n    [state_blob_uri] NVARCHAR(512) NOT NULL,\n    [completed_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_distributed_snapshots_topology_epoch] NONCLUSTERED ([stream_topology], [epoch] DESC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Chandy-Lamport Consistent Distributed Global Snapshot & Stream Barrier DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_distributed_snapshots\" (\n    \"cut_id\" VARCHAR2(160 CHAR) PRIMARY KEY NOT NULL,\n    \"stream_topology\" VARCHAR2(128 CHAR) NOT NULL,\n    \"epoch\" NUMBER(19) NOT NULL,\n    \"operator_id\" VARCHAR2(96 CHAR) NOT NULL,\n    \"in_flight_count\" NUMBER(19) NOT NULL,\n    \"cut_digest_sha256_hex\" CHAR(64) NOT NULL,\n    \"state_blob_uri\" VARCHAR2(512 CHAR) NOT NULL,\n    \"completed_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_distributed_snapshots_topology_epoch\" ON \"linda_distributed_snapshots\" (\"stream_topology\", \"epoch\" DESC);\n".to_owned(),
        },
        MigrationTemplate::CraqVersions => match backend {
            DatabaseBackend::Sqlite => "-- CRAQ Chain Replication with Apportioned Queries Version Slots DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_craq_versions\" (\n    \"slot_id\" TEXT PRIMARY KEY NOT NULL,\n    \"object_key\" TEXT NOT NULL,\n    \"version\" INTEGER NOT NULL,\n    \"is_clean\" INTEGER NOT NULL,\n    \"replica_node\" TEXT NOT NULL,\n    \"payload_sha256_hex\" TEXT NOT NULL,\n    \"payload_uri\" TEXT NOT NULL,\n    \"updated_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_craq_versions_key_clean_ver\" ON \"linda_craq_versions\" (\"object_key\", \"is_clean\", \"version\" DESC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- CRAQ Chain Replication with Apportioned Queries Version Slots DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_craq_versions\" (\n    \"slot_id\" VARCHAR(160) PRIMARY KEY NOT NULL,\n    \"object_key\" VARCHAR(128) NOT NULL,\n    \"version\" BIGINT NOT NULL,\n    \"is_clean\" SMALLINT NOT NULL,\n    \"replica_node\" VARCHAR(96) NOT NULL,\n    \"payload_sha256_hex\" CHAR(64) NOT NULL,\n    \"payload_uri\" VARCHAR(512) NOT NULL,\n    \"updated_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_craq_versions_key_clean_ver\" ON \"linda_craq_versions\" (\"object_key\", \"is_clean\", \"version\" DESC) INCLUDE (\"payload_sha256_hex\", \"payload_uri\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- CRAQ Chain Replication with Apportioned Queries Version Slots DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_craq_versions` (\n    `slot_id` VARCHAR(160) PRIMARY KEY NOT NULL,\n    `object_key` VARCHAR(128) NOT NULL,\n    `version` BIGINT NOT NULL,\n    `is_clean` TINYINT NOT NULL,\n    `replica_node` VARCHAR(96) NOT NULL,\n    `payload_sha256_hex` CHAR(64) NOT NULL,\n    `payload_uri` VARCHAR(512) NOT NULL,\n    `updated_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_craq_versions_key_clean_ver` (`object_key`, `is_clean`, `version` DESC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- CRAQ Chain Replication with Apportioned Queries Version Slots DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_craq_versions', N'U') IS NULL\nCREATE TABLE [dbo].[linda_craq_versions] (\n    [slot_id] NVARCHAR(160) NOT NULL PRIMARY KEY,\n    [object_key] NVARCHAR(128) NOT NULL,\n    [version] BIGINT NOT NULL,\n    [is_clean] SMALLINT NOT NULL,\n    [replica_node] NVARCHAR(96) NOT NULL,\n    [payload_sha256_hex] CHAR(64) NOT NULL,\n    [payload_uri] NVARCHAR(512) NOT NULL,\n    [updated_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_craq_versions_key_clean_ver] NONCLUSTERED ([object_key], [is_clean], [version] DESC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- CRAQ Chain Replication with Apportioned Queries Version Slots DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_craq_versions\" (\n    \"slot_id\" VARCHAR2(160 CHAR) PRIMARY KEY NOT NULL,\n    \"object_key\" VARCHAR2(128 CHAR) NOT NULL,\n    \"version\" NUMBER(19) NOT NULL,\n    \"is_clean\" NUMBER(1) NOT NULL,\n    \"replica_node\" VARCHAR2(96 CHAR) NOT NULL,\n    \"payload_sha256_hex\" CHAR(64) NOT NULL,\n    \"payload_uri\" VARCHAR2(512 CHAR) NOT NULL,\n    \"updated_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_craq_versions_key_clean_ver\" ON \"linda_craq_versions\" (\"object_key\", \"is_clean\", \"version\" DESC);\n".to_owned(),
        },
        MigrationTemplate::CorfuSharedLog => match backend {
            DatabaseBackend::Sqlite => "-- CORFU Shared Flash Log Sequencer & Hole-Fill Slots DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_corfu_shared_log\" (\n    \"log_offset\" INTEGER PRIMARY KEY NOT NULL,\n    \"stripe_id\" INTEGER NOT NULL,\n    \"stream_id\" TEXT NOT NULL,\n    \"slot_state\" TEXT NOT NULL,\n    \"payload_sha256_hex\" TEXT NOT NULL,\n    \"flash_unit_uri\" TEXT NOT NULL,\n    \"sequenced_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_corfu_shared_log_stream_offset\" ON \"linda_corfu_shared_log\" (\"stream_id\", \"log_offset\" ASC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- CORFU Shared Flash Log Sequencer & Hole-Fill Slots DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_corfu_shared_log\" (\n    \"log_offset\" BIGINT PRIMARY KEY NOT NULL,\n    \"stripe_id\" BIGINT NOT NULL,\n    \"stream_id\" VARCHAR(128) NOT NULL,\n    \"slot_state\" VARCHAR(24) NOT NULL,\n    \"payload_sha256_hex\" CHAR(64) NOT NULL,\n    \"flash_unit_uri\" VARCHAR(512) NOT NULL,\n    \"sequenced_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_corfu_shared_log_stream_offset\" ON \"linda_corfu_shared_log\" (\"stream_id\", \"log_offset\" ASC) INCLUDE (\"slot_state\", \"payload_sha256_hex\", \"flash_unit_uri\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- CORFU Shared Flash Log Sequencer & Hole-Fill Slots DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_corfu_shared_log` (\n    `log_offset` BIGINT PRIMARY KEY NOT NULL,\n    `stripe_id` BIGINT NOT NULL,\n    `stream_id` VARCHAR(128) NOT NULL,\n    `slot_state` VARCHAR(24) NOT NULL,\n    `payload_sha256_hex` CHAR(64) NOT NULL,\n    `flash_unit_uri` VARCHAR(512) NOT NULL,\n    `sequenced_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_corfu_shared_log_stream_offset` (`stream_id`, `log_offset` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- CORFU Shared Flash Log Sequencer & Hole-Fill Slots DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_corfu_shared_log', N'U') IS NULL\nCREATE TABLE [dbo].[linda_corfu_shared_log] (\n    [log_offset] BIGINT NOT NULL PRIMARY KEY,\n    [stripe_id] BIGINT NOT NULL,\n    [stream_id] NVARCHAR(128) NOT NULL,\n    [slot_state] NVARCHAR(24) NOT NULL,\n    [payload_sha256_hex] CHAR(64) NOT NULL,\n    [flash_unit_uri] NVARCHAR(512) NOT NULL,\n    [sequenced_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_corfu_shared_log_stream_offset] NONCLUSTERED ([stream_id], [log_offset] ASC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- CORFU Shared Flash Log Sequencer & Hole-Fill Slots DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_corfu_shared_log\" (\n    \"log_offset\" NUMBER(19) PRIMARY KEY NOT NULL,\n    \"stripe_id\" NUMBER(19) NOT NULL,\n    \"stream_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"slot_state\" VARCHAR2(24 CHAR) NOT NULL,\n    \"payload_sha256_hex\" CHAR(64) NOT NULL,\n    \"flash_unit_uri\" VARCHAR2(512 CHAR) NOT NULL,\n    \"sequenced_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_corfu_shared_log_stream_offset\" ON \"linda_corfu_shared_log\" (\"stream_id\", \"log_offset\" ASC);\n".to_owned(),
        },
        MigrationTemplate::FasterCheckpoints => match backend {
            DatabaseBackend::Sqlite => "-- FASTER Concurrent Prefix Recovery (CPR) Fuzzy Checkpoints DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_faster_checkpoints\" (\n    \"cpr_token_uuid\" TEXT PRIMARY KEY NOT NULL,\n    \"namespace\" TEXT NOT NULL,\n    \"epoch_id\" INTEGER NOT NULL,\n    \"head_address\" INTEGER NOT NULL,\n    \"readonly_address\" INTEGER NOT NULL,\n    \"tail_address\" INTEGER NOT NULL,\n    \"cpr_phase\" TEXT NOT NULL,\n    \"snapshot_uri\" TEXT NOT NULL,\n    \"completed_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_faster_checkpoints_ns_epoch\" ON \"linda_faster_checkpoints\" (\"namespace\", \"cpr_phase\", \"epoch_id\" DESC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- FASTER Concurrent Prefix Recovery (CPR) Fuzzy Checkpoints DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_faster_checkpoints\" (\n    \"cpr_token_uuid\" VARCHAR(64) PRIMARY KEY NOT NULL,\n    \"namespace\" VARCHAR(128) NOT NULL,\n    \"epoch_id\" BIGINT NOT NULL,\n    \"head_address\" BIGINT NOT NULL,\n    \"readonly_address\" BIGINT NOT NULL,\n    \"tail_address\" BIGINT NOT NULL,\n    \"cpr_phase\" VARCHAR(24) NOT NULL,\n    \"snapshot_uri\" VARCHAR(512) NOT NULL,\n    \"completed_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_faster_checkpoints_ns_epoch\" ON \"linda_faster_checkpoints\" (\"namespace\", \"cpr_phase\", \"epoch_id\" DESC) INCLUDE (\"head_address\", \"readonly_address\", \"tail_address\", \"snapshot_uri\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- FASTER Concurrent Prefix Recovery (CPR) Fuzzy Checkpoints DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_faster_checkpoints` (\n    `cpr_token_uuid` VARCHAR(64) PRIMARY KEY NOT NULL,\n    `namespace` VARCHAR(128) NOT NULL,\n    `epoch_id` BIGINT NOT NULL,\n    `head_address` BIGINT NOT NULL,\n    `readonly_address` BIGINT NOT NULL,\n    `tail_address` BIGINT NOT NULL,\n    `cpr_phase` VARCHAR(24) NOT NULL,\n    `snapshot_uri` VARCHAR(512) NOT NULL,\n    `completed_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_faster_checkpoints_ns_epoch` (`namespace`, `cpr_phase`, `epoch_id` DESC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- FASTER Concurrent Prefix Recovery (CPR) Fuzzy Checkpoints DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_faster_checkpoints', N'U') IS NULL\nCREATE TABLE [dbo].[linda_faster_checkpoints] (\n    [cpr_token_uuid] NVARCHAR(64) NOT NULL PRIMARY KEY,\n    [namespace] NVARCHAR(128) NOT NULL,\n    [epoch_id] BIGINT NOT NULL,\n    [head_address] BIGINT NOT NULL,\n    [readonly_address] BIGINT NOT NULL,\n    [tail_address] BIGINT NOT NULL,\n    [cpr_phase] NVARCHAR(24) NOT NULL,\n    [snapshot_uri] NVARCHAR(512) NOT NULL,\n    [completed_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_faster_checkpoints_ns_epoch] NONCLUSTERED ([namespace], [cpr_phase], [epoch_id] DESC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- FASTER Concurrent Prefix Recovery (CPR) Fuzzy Checkpoints DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_faster_checkpoints\" (\n    \"cpr_token_uuid\" VARCHAR2(64 CHAR) PRIMARY KEY NOT NULL,\n    \"namespace\" VARCHAR2(128 CHAR) NOT NULL,\n    \"epoch_id\" NUMBER(19) NOT NULL,\n    \"head_address\" NUMBER(19) NOT NULL,\n    \"readonly_address\" NUMBER(19) NOT NULL,\n    \"tail_address\" NUMBER(19) NOT NULL,\n    \"cpr_phase\" VARCHAR2(24 CHAR) NOT NULL,\n    \"snapshot_uri\" VARCHAR2(512 CHAR) NOT NULL,\n    \"completed_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_faster_checkpoints_ns_epoch\" ON \"linda_faster_checkpoints\" (\"namespace\", \"cpr_phase\", \"epoch_id\" DESC);\n".to_owned(),
        },
        MigrationTemplate::BatchCheckpoints => match backend {
            DatabaseBackend::Sqlite => "-- Lock-Free Chunk-Batch Step Cursor Checkpoints DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_batch_step_executions\" (\n    \"execution_key\" TEXT PRIMARY KEY NOT NULL,\n    \"job_name\" TEXT NOT NULL,\n    \"step_name\" TEXT NOT NULL,\n    \"partition_key\" TEXT NOT NULL,\n    \"read_offset\" INTEGER NOT NULL,\n    \"write_count\" INTEGER NOT NULL,\n    \"skip_count\" INTEGER NOT NULL,\n    \"commit_count\" INTEGER NOT NULL,\n    \"step_status\" TEXT NOT NULL,\n    \"optimistic_version\" INTEGER NOT NULL,\n    \"checkpoint_sha256\" TEXT NOT NULL,\n    \"updated_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_batch_step_executions_job_resume\" ON \"linda_batch_step_executions\" (\"job_name\", \"step_status\", \"partition_key\" ASC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Lock-Free Chunk-Batch Step Cursor Checkpoints DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_batch_step_executions\" (\n    \"execution_key\" VARCHAR(192) PRIMARY KEY NOT NULL,\n    \"job_name\" VARCHAR(128) NOT NULL,\n    \"step_name\" VARCHAR(128) NOT NULL,\n    \"partition_key\" VARCHAR(64) NOT NULL,\n    \"read_offset\" BIGINT NOT NULL,\n    \"write_count\" BIGINT NOT NULL,\n    \"skip_count\" BIGINT NOT NULL,\n    \"commit_count\" BIGINT NOT NULL,\n    \"step_status\" VARCHAR(24) NOT NULL,\n    \"optimistic_version\" BIGINT NOT NULL,\n    \"checkpoint_sha256\" CHAR(64) NOT NULL,\n    \"updated_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_batch_step_executions_job_resume\" ON \"linda_batch_step_executions\" (\"job_name\", \"step_status\", \"partition_key\" ASC) INCLUDE (\"read_offset\", \"optimistic_version\", \"checkpoint_sha256\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Lock-Free Chunk-Batch Step Cursor Checkpoints DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_batch_step_executions` (\n    `execution_key` VARCHAR(192) PRIMARY KEY NOT NULL,\n    `job_name` VARCHAR(128) NOT NULL,\n    `step_name` VARCHAR(128) NOT NULL,\n    `partition_key` VARCHAR(64) NOT NULL,\n    `read_offset` BIGINT NOT NULL,\n    `write_count` BIGINT NOT NULL,\n    `skip_count` BIGINT NOT NULL,\n    `commit_count` BIGINT NOT NULL,\n    `step_status` VARCHAR(24) NOT NULL,\n    `optimistic_version` BIGINT NOT NULL,\n    `checkpoint_sha256` CHAR(64) NOT NULL,\n    `updated_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_batch_step_executions_job_resume` (`job_name`, `step_status`, `partition_key` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Lock-Free Chunk-Batch Step Cursor Checkpoints DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_batch_step_executions', N'U') IS NULL\nCREATE TABLE [dbo].[linda_batch_step_executions] (\n    [execution_key] NVARCHAR(192) NOT NULL PRIMARY KEY,\n    [job_name] NVARCHAR(128) NOT NULL,\n    [step_name] NVARCHAR(128) NOT NULL,\n    [partition_key] NVARCHAR(64) NOT NULL,\n    [read_offset] BIGINT NOT NULL,\n    [write_count] BIGINT NOT NULL,\n    [skip_count] BIGINT NOT NULL,\n    [commit_count] BIGINT NOT NULL,\n    [step_status] NVARCHAR(24) NOT NULL,\n    [optimistic_version] BIGINT NOT NULL,\n    [checkpoint_sha256] NCHAR(64) NOT NULL,\n    [updated_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_batch_step_executions_job_resume] NONCLUSTERED ([job_name], [step_status], [partition_key] ASC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Lock-Free Chunk-Batch Step Cursor Checkpoints DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_batch_step_executions\" (\n    \"execution_key\" VARCHAR2(192 CHAR) PRIMARY KEY NOT NULL,\n    \"job_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"step_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"partition_key\" VARCHAR2(64 CHAR) NOT NULL,\n    \"read_offset\" NUMBER(19) NOT NULL,\n    \"write_count\" NUMBER(19) NOT NULL,\n    \"skip_count\" NUMBER(19) NOT NULL,\n    \"commit_count\" NUMBER(19) NOT NULL,\n    \"step_status\" VARCHAR2(24 CHAR) NOT NULL,\n    \"optimistic_version\" NUMBER(19) NOT NULL,\n    \"checkpoint_sha256\" CHAR(64) NOT NULL,\n    \"updated_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_batch_step_executions_job_resume\" ON \"linda_batch_step_executions\" (\"job_name\", \"step_status\", \"partition_key\" ASC);\n".to_owned(),
        },
        MigrationTemplate::StateMachineInstances => match backend {
            DatabaseBackend::Sqlite => "-- Optimistic-CAS Guarded State Machine Instances DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_state_machine_instances\" (\n    \"machine_id\" TEXT PRIMARY KEY NOT NULL,\n    \"machine_def\" TEXT NOT NULL,\n    \"current_state\" TEXT NOT NULL,\n    \"state_version\" INTEGER NOT NULL CHECK (\"state_version\" >= 0),\n    \"is_terminal\" INTEGER NOT NULL CHECK (\"is_terminal\" IN (0, 1)),\n    \"chain_digest_hex\" TEXT NOT NULL,\n    \"context_json\" TEXT NOT NULL,\n    \"deadline_epoch_secs\" INTEGER NOT NULL,\n    \"updated_at_secs\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_fsm_instances_stalled\" ON \"linda_state_machine_instances\" (\"machine_def\", \"is_terminal\", \"deadline_epoch_secs\" ASC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Optimistic-CAS Guarded State Machine Instances DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_state_machine_instances\" (\n    \"machine_id\" VARCHAR(191) PRIMARY KEY NOT NULL,\n    \"machine_def\" VARCHAR(128) NOT NULL,\n    \"current_state\" VARCHAR(128) NOT NULL,\n    \"state_version\" BIGINT NOT NULL CHECK (\"state_version\" >= 0),\n    \"is_terminal\" SMALLINT NOT NULL CHECK (\"is_terminal\" IN (0, 1)),\n    \"chain_digest_hex\" VARCHAR(64) NOT NULL,\n    \"context_json\" TEXT NOT NULL,\n    \"deadline_epoch_secs\" BIGINT NOT NULL,\n    \"updated_at_secs\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_fsm_instances_stalled\" ON \"linda_state_machine_instances\" (\"machine_def\", \"is_terminal\", \"deadline_epoch_secs\" ASC) INCLUDE (\"current_state\", \"state_version\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Optimistic-CAS Guarded State Machine Instances DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_state_machine_instances` (\n    `machine_id` VARCHAR(191) PRIMARY KEY NOT NULL,\n    `machine_def` VARCHAR(128) NOT NULL,\n    `current_state` VARCHAR(128) NOT NULL,\n    `state_version` BIGINT NOT NULL,\n    `is_terminal` TINYINT NOT NULL,\n    `chain_digest_hex` VARCHAR(64) NOT NULL,\n    `context_json` LONGTEXT NOT NULL,\n    `deadline_epoch_secs` BIGINT NOT NULL,\n    `updated_at_secs` BIGINT NOT NULL,\n    INDEX `idx_linda_fsm_instances_stalled` (`machine_def`, `is_terminal`, `deadline_epoch_secs` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Optimistic-CAS Guarded State Machine Instances DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_state_machine_instances', N'U') IS NULL\nCREATE TABLE [dbo].[linda_state_machine_instances] (\n    [machine_id] NVARCHAR(191) NOT NULL PRIMARY KEY,\n    [machine_def] NVARCHAR(128) NOT NULL,\n    [current_state] NVARCHAR(128) NOT NULL,\n    [state_version] BIGINT NOT NULL CHECK ([state_version] >= 0),\n    [is_terminal] TINYINT NOT NULL CHECK ([is_terminal] IN (0, 1)),\n    [chain_digest_hex] NVARCHAR(64) NOT NULL,\n    [context_json] NVARCHAR(MAX) NOT NULL,\n    [deadline_epoch_secs] BIGINT NOT NULL,\n    [updated_at_secs] BIGINT NOT NULL,\n    INDEX [idx_linda_fsm_instances_stalled] NONCLUSTERED ([machine_def], [is_terminal], [deadline_epoch_secs] ASC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Optimistic-CAS Guarded State Machine Instances DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_state_machine_instances\" (\n    \"machine_id\" VARCHAR2(191 CHAR) PRIMARY KEY NOT NULL,\n    \"machine_def\" VARCHAR2(128 CHAR) NOT NULL,\n    \"current_state\" VARCHAR2(128 CHAR) NOT NULL,\n    \"state_version\" NUMBER(19) NOT NULL CHECK (\"state_version\" >= 0),\n    \"is_terminal\" NUMBER(1) NOT NULL CHECK (\"is_terminal\" IN (0, 1)),\n    \"chain_digest_hex\" VARCHAR2(64 CHAR) NOT NULL,\n    \"context_json\" CLOB NOT NULL,\n    \"deadline_epoch_secs\" NUMBER(19) NOT NULL,\n    \"updated_at_secs\" NUMBER(19) NOT NULL\n);\nCREATE INDEX \"idx_linda_fsm_instances_stalled\" ON \"linda_state_machine_instances\" (\"machine_def\", \"is_terminal\", \"deadline_epoch_secs\" ASC);\n".to_owned(),
        },
        MigrationTemplate::DistributedSessions => match backend {
            DatabaseBackend::Sqlite => "-- Zero-Join Fixation-Safe Distributed Sessions DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_distributed_sessions\" (\n    \"session_id\" TEXT PRIMARY KEY NOT NULL,\n    \"principal_id\" TEXT NOT NULL,\n    \"client_fingerprint_hex\" TEXT NOT NULL,\n    \"rotation_generation\" INTEGER NOT NULL CHECK (\"rotation_generation\" >= 0),\n    \"issued_at_secs\" INTEGER NOT NULL,\n    \"last_touched_secs\" INTEGER NOT NULL,\n    \"idle_expires_secs\" INTEGER NOT NULL,\n    \"abs_expires_secs\" INTEGER NOT NULL,\n    \"attributes_json\" TEXT NOT NULL,\n    \"revoked\" INTEGER NOT NULL CHECK (\"revoked\" IN (0, 1))\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_sessions_principal_exp\" ON \"linda_distributed_sessions\" (\"principal_id\", \"revoked\", \"abs_expires_secs\" ASC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Zero-Join Fixation-Safe Distributed Sessions DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_distributed_sessions\" (\n    \"session_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"principal_id\" VARCHAR(128) NOT NULL,\n    \"client_fingerprint_hex\" VARCHAR(64) NOT NULL,\n    \"rotation_generation\" BIGINT NOT NULL CHECK (\"rotation_generation\" >= 0),\n    \"issued_at_secs\" BIGINT NOT NULL,\n    \"last_touched_secs\" BIGINT NOT NULL,\n    \"idle_expires_secs\" BIGINT NOT NULL,\n    \"abs_expires_secs\" BIGINT NOT NULL,\n    \"attributes_json\" JSONB NOT NULL,\n    \"revoked\" SMALLINT NOT NULL CHECK (\"revoked\" IN (0, 1))\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_sessions_principal_exp\" ON \"linda_distributed_sessions\" (\"principal_id\", \"revoked\", \"abs_expires_secs\" ASC) INCLUDE (\"last_touched_secs\", \"rotation_generation\");\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Zero-Join Fixation-Safe Distributed Sessions DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_distributed_sessions` (\n    `session_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `principal_id` VARCHAR(128) NOT NULL,\n    `client_fingerprint_hex` VARCHAR(64) NOT NULL,\n    `rotation_generation` BIGINT NOT NULL,\n    `issued_at_secs` BIGINT NOT NULL,\n    `last_touched_secs` BIGINT NOT NULL,\n    `idle_expires_secs` BIGINT NOT NULL,\n    `abs_expires_secs` BIGINT NOT NULL,\n    `attributes_json` JSON NOT NULL,\n    `revoked` TINYINT NOT NULL,\n    INDEX `idx_linda_sessions_principal_exp` (`principal_id`, `revoked`, `abs_expires_secs` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Zero-Join Fixation-Safe Distributed Sessions DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_distributed_sessions', N'U') IS NULL\nCREATE TABLE [dbo].[linda_distributed_sessions] (\n    [session_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [principal_id] NVARCHAR(128) NOT NULL,\n    [client_fingerprint_hex] NVARCHAR(64) NOT NULL,\n    [rotation_generation] BIGINT NOT NULL CHECK ([rotation_generation] >= 0),\n    [issued_at_secs] BIGINT NOT NULL,\n    [last_touched_secs] BIGINT NOT NULL,\n    [idle_expires_secs] BIGINT NOT NULL,\n    [abs_expires_secs] BIGINT NOT NULL,\n    [attributes_json] NVARCHAR(MAX) NOT NULL,\n    [revoked] TINYINT NOT NULL CHECK ([revoked] IN (0, 1)),\n    INDEX [idx_linda_sessions_principal_exp] NONCLUSTERED ([principal_id], [revoked], [abs_expires_secs] ASC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Zero-Join Fixation-Safe Distributed Sessions DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_distributed_sessions\" (\n    \"session_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"principal_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"client_fingerprint_hex\" VARCHAR2(64 CHAR) NOT NULL,\n    \"rotation_generation\" NUMBER(19) NOT NULL CHECK (\"rotation_generation\" >= 0),\n    \"issued_at_secs\" NUMBER(19) NOT NULL,\n    \"last_touched_secs\" NUMBER(19) NOT NULL,\n    \"idle_expires_secs\" NUMBER(19) NOT NULL,\n    \"abs_expires_secs\" NUMBER(19) NOT NULL,\n    \"attributes_json\" CLOB NOT NULL,\n    \"revoked\" NUMBER(1) NOT NULL CHECK (\"revoked\" IN (0, 1))\n);\nCREATE INDEX \"idx_linda_sessions_principal_exp\" ON \"linda_distributed_sessions\" (\"principal_id\", \"revoked\", \"abs_expires_secs\" ASC);\n".to_owned(),
        },
        MigrationTemplate::EventPublications => match backend {
            DatabaseBackend::Sqlite => "-- Transactional Modulith Event Publications & Stalled-Listener Recovery DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_event_publications\" (\n    \"publication_id\" TEXT PRIMARY KEY NOT NULL,\n    \"source_module\" TEXT NOT NULL,\n    \"target_listener\" TEXT NOT NULL,\n    \"event_type\" TEXT NOT NULL,\n    \"payload_json\" TEXT NOT NULL,\n    \"payload_digest_hex\" TEXT NOT NULL,\n    \"published_at_secs\" INTEGER NOT NULL,\n    \"last_attempt_secs\" INTEGER NOT NULL,\n    \"completed_at_secs\" INTEGER NULL,\n    \"attempt_count\" INTEGER NOT NULL CHECK (\"attempt_count\" >= 1)\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_event_publications_incomplete\" ON \"linda_event_publications\" (\"completed_at_secs\", \"last_attempt_secs\" ASC);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Transactional Modulith Event Publications & Stalled-Listener Recovery DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_event_publications\" (\n    \"publication_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"source_module\" VARCHAR(128) NOT NULL,\n    \"target_listener\" VARCHAR(192) NOT NULL,\n    \"event_type\" VARCHAR(192) NOT NULL,\n    \"payload_json\" JSONB NOT NULL,\n    \"payload_digest_hex\" VARCHAR(32) NOT NULL,\n    \"published_at_secs\" BIGINT NOT NULL,\n    \"last_attempt_secs\" BIGINT NOT NULL,\n    \"completed_at_secs\" BIGINT NULL,\n    \"attempt_count\" INTEGER NOT NULL CHECK (\"attempt_count\" >= 1)\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_event_publications_incomplete\" ON \"linda_event_publications\" (\"last_attempt_secs\" ASC) WHERE \"completed_at_secs\" IS NULL;\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Transactional Modulith Event Publications & Stalled-Listener Recovery DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_event_publications` (\n    `publication_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `source_module` VARCHAR(128) NOT NULL,\n    `target_listener` VARCHAR(192) NOT NULL,\n    `event_type` VARCHAR(192) NOT NULL,\n    `payload_json` JSON NOT NULL,\n    `payload_digest_hex` VARCHAR(32) NOT NULL,\n    `published_at_secs` BIGINT NOT NULL,\n    `last_attempt_secs` BIGINT NOT NULL,\n    `completed_at_secs` BIGINT NULL,\n    `attempt_count` INT NOT NULL,\n    INDEX `idx_linda_event_publications_incomplete` (`completed_at_secs`, `last_attempt_secs` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Transactional Modulith Event Publications & Stalled-Listener Recovery DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_event_publications', N'U') IS NULL\nCREATE TABLE [dbo].[linda_event_publications] (\n    [publication_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [source_module] NVARCHAR(128) NOT NULL,\n    [target_listener] NVARCHAR(192) NOT NULL,\n    [event_type] NVARCHAR(192) NOT NULL,\n    [payload_json] NVARCHAR(MAX) NOT NULL,\n    [payload_digest_hex] NVARCHAR(32) NOT NULL,\n    [published_at_secs] BIGINT NOT NULL,\n    [last_attempt_secs] BIGINT NOT NULL,\n    [completed_at_secs] BIGINT NULL,\n    [attempt_count] INT NOT NULL CHECK ([attempt_count] >= 1),\n    INDEX [idx_linda_event_publications_incomplete] NONCLUSTERED ([completed_at_secs], [last_attempt_secs] ASC)\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Transactional Modulith Event Publications & Stalled-Listener Recovery DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_event_publications\" (\n    \"publication_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"source_module\" VARCHAR2(128 CHAR) NOT NULL,\n    \"target_listener\" VARCHAR2(192 CHAR) NOT NULL,\n    \"event_type\" VARCHAR2(192 CHAR) NOT NULL,\n    \"payload_json\" CLOB NOT NULL,\n    \"payload_digest_hex\" VARCHAR2(32 CHAR) NOT NULL,\n    \"published_at_secs\" NUMBER(19) NOT NULL,\n    \"last_attempt_secs\" NUMBER(19) NOT NULL,\n    \"completed_at_secs\" NUMBER(19) NULL,\n    \"attempt_count\" NUMBER(10) NOT NULL CHECK (\"attempt_count\" >= 1)\n);\nCREATE INDEX \"idx_linda_event_publications_incomplete\" ON \"linda_event_publications\" (\"completed_at_secs\", \"last_attempt_secs\" ASC);\n".to_owned(),
        },
        MigrationTemplate::DurableInboxAcl => match backend {
            DatabaseBackend::Sqlite => "-- Durable Workflow Replay Journal, Transactional Inbox Dedup & Object Bitmask ACL DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_durable_journal\" (\n    \"workflow_id\" TEXT NOT NULL,\n    \"step_seq\" INTEGER NOT NULL CHECK (\"step_seq\" >= 0),\n    \"entry_kind\" TEXT NOT NULL,\n    \"step_name\" TEXT NOT NULL,\n    \"output_or_timer_json\" TEXT NOT NULL,\n    \"wake_at_ms\" INTEGER NULL,\n    \"recorded_at_ms\" INTEGER NOT NULL,\n    PRIMARY KEY (\"workflow_id\", \"step_seq\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_durable_journal_wake\" ON \"linda_durable_journal\" (\"wake_at_ms\" ASC);\nCREATE TABLE IF NOT EXISTS \"linda_inbox_dedup\" (\n    \"message_id\" TEXT PRIMARY KEY NOT NULL,\n    \"payload_digest_hex\" TEXT NOT NULL,\n    \"expires_at_ms\" INTEGER NOT NULL\n);\nCREATE TABLE IF NOT EXISTS \"linda_object_acl_entries\" (\n    \"object_type\" TEXT NOT NULL,\n    \"object_id\" TEXT NOT NULL,\n    \"ace_order\" INTEGER NOT NULL,\n    \"sid\" TEXT NOT NULL,\n    \"perm_mask\" INTEGER NOT NULL,\n    \"granting\" INTEGER NOT NULL,\n    \"parent_object_key\" TEXT NULL,\n    PRIMARY KEY (\"object_type\", \"object_id\", \"ace_order\")\n);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Durable Workflow Replay Journal, Transactional Inbox Dedup & Object Bitmask ACL DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_durable_journal\" (\n    \"workflow_id\" VARCHAR(128) NOT NULL,\n    \"step_seq\" BIGINT NOT NULL CHECK (\"step_seq\" >= 0),\n    \"entry_kind\" VARCHAR(32) NOT NULL,\n    \"step_name\" VARCHAR(128) NOT NULL,\n    \"output_or_timer_json\" JSONB NOT NULL,\n    \"wake_at_ms\" BIGINT NULL,\n    \"recorded_at_ms\" BIGINT NOT NULL,\n    PRIMARY KEY (\"workflow_id\", \"step_seq\")\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_durable_journal_wake\" ON \"linda_durable_journal\" (\"wake_at_ms\" ASC) WHERE \"wake_at_ms\" IS NOT NULL;\nCREATE TABLE IF NOT EXISTS \"linda_inbox_dedup\" (\n    \"message_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"payload_digest_hex\" VARCHAR(32) NOT NULL,\n    \"expires_at_ms\" BIGINT NOT NULL\n);\nCREATE TABLE IF NOT EXISTS \"linda_object_acl_entries\" (\n    \"object_type\" VARCHAR(96) NOT NULL,\n    \"object_id\" VARCHAR(128) NOT NULL,\n    \"ace_order\" INTEGER NOT NULL,\n    \"sid\" VARCHAR(192) NOT NULL,\n    \"perm_mask\" BIGINT NOT NULL,\n    \"granting\" BOOLEAN NOT NULL,\n    \"parent_object_key\" VARCHAR(256) NULL,\n    PRIMARY KEY (\"object_type\", \"object_id\", \"ace_order\")\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Durable Workflow Replay Journal, Transactional Inbox Dedup & Object Bitmask ACL DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_durable_journal` (\n    `workflow_id` VARCHAR(128) NOT NULL,\n    `step_seq` BIGINT NOT NULL,\n    `entry_kind` VARCHAR(32) NOT NULL,\n    `step_name` VARCHAR(128) NOT NULL,\n    `output_or_timer_json` JSON NOT NULL,\n    `wake_at_ms` BIGINT NULL,\n    `recorded_at_ms` BIGINT NOT NULL,\n    PRIMARY KEY (`workflow_id`, `step_seq`),\n    INDEX `idx_linda_durable_journal_wake` (`wake_at_ms` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_inbox_dedup` (\n    `message_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `payload_digest_hex` VARCHAR(32) NOT NULL,\n    `expires_at_ms` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_object_acl_entries` (\n    `object_type` VARCHAR(96) NOT NULL,\n    `object_id` VARCHAR(128) NOT NULL,\n    `ace_order` INT NOT NULL,\n    `sid` VARCHAR(192) NOT NULL,\n    `perm_mask` BIGINT NOT NULL,\n    `granting` TINYINT(1) NOT NULL,\n    `parent_object_key` VARCHAR(256) NULL,\n    PRIMARY KEY (`object_type`, `object_id`, `ace_order`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Durable Workflow Replay Journal, Transactional Inbox Dedup & Object Bitmask ACL DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_durable_journal', N'U') IS NULL\nCREATE TABLE [dbo].[linda_durable_journal] (\n    [workflow_id] NVARCHAR(128) NOT NULL,\n    [step_seq] BIGINT NOT NULL CHECK ([step_seq] >= 0),\n    [entry_kind] NVARCHAR(32) NOT NULL,\n    [step_name] NVARCHAR(128) NOT NULL,\n    [output_or_timer_json] NVARCHAR(MAX) NOT NULL,\n    [wake_at_ms] BIGINT NULL,\n    [recorded_at_ms] BIGINT NOT NULL,\n    CONSTRAINT [pk_linda_durable_journal] PRIMARY KEY CLUSTERED ([workflow_id], [step_seq])\n);\nIF OBJECT_ID(N'dbo.linda_inbox_dedup', N'U') IS NULL\nCREATE TABLE [dbo].[linda_inbox_dedup] (\n    [message_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [payload_digest_hex] NVARCHAR(32) NOT NULL,\n    [expires_at_ms] BIGINT NOT NULL\n);\nIF OBJECT_ID(N'dbo.linda_object_acl_entries', N'U') IS NULL\nCREATE TABLE [dbo].[linda_object_acl_entries] (\n    [object_type] NVARCHAR(96) NOT NULL,\n    [object_id] NVARCHAR(128) NOT NULL,\n    [ace_order] INT NOT NULL,\n    [sid] NVARCHAR(192) NOT NULL,\n    [perm_mask] BIGINT NOT NULL,\n    [granting] BIT NOT NULL,\n    [parent_object_key] NVARCHAR(256) NULL,\n    CONSTRAINT [pk_linda_object_acl_entries] PRIMARY KEY CLUSTERED ([object_type], [object_id], [ace_order])\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Durable Workflow Replay Journal, Transactional Inbox Dedup & Object Bitmask ACL DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_durable_journal\" (\n    \"workflow_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"step_seq\" NUMBER(19) NOT NULL CHECK (\"step_seq\" >= 0),\n    \"entry_kind\" VARCHAR2(32 CHAR) NOT NULL,\n    \"step_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"output_or_timer_json\" CLOB NOT NULL,\n    \"wake_at_ms\" NUMBER(19) NULL,\n    \"recorded_at_ms\" NUMBER(19) NOT NULL,\n    CONSTRAINT \"pk_linda_durable_journal\" PRIMARY KEY (\"workflow_id\", \"step_seq\")\n);\nCREATE TABLE \"linda_inbox_dedup\" (\n    \"message_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"payload_digest_hex\" VARCHAR2(32 CHAR) NOT NULL,\n    \"expires_at_ms\" NUMBER(19) NOT NULL\n);\nCREATE TABLE \"linda_object_acl_entries\" (\n    \"object_type\" VARCHAR2(96 CHAR) NOT NULL,\n    \"object_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"ace_order\" NUMBER(10) NOT NULL,\n    \"sid\" VARCHAR2(192 CHAR) NOT NULL,\n    \"perm_mask\" NUMBER(19) NOT NULL,\n    \"granting\" NUMBER(1) NOT NULL,\n    \"parent_object_key\" VARCHAR2(256 CHAR) NULL,\n    CONSTRAINT \"pk_linda_object_acl_entries\" PRIMARY KEY (\"object_type\", \"object_id\", \"ace_order\")\n);\n".to_owned(),
        },
        MigrationTemplate::SchedulerLocksJwk => match backend {
            DatabaseBackend::Sqlite => "-- Fenced ShedLock Task Leases, OIDC JWK Rotation Cache & GraphQL APQ Vault DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_shedlock_fenced\" (\n    \"task_name\" TEXT PRIMARY KEY NOT NULL,\n    \"locked_by\" TEXT NOT NULL,\n    \"fencing_token\" INTEGER NOT NULL CHECK (\"fencing_token\" > 0),\n    \"locked_at_ms\" INTEGER NOT NULL,\n    \"lock_until_ms\" INTEGER NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_shedlock_fenced_until\" ON \"linda_shedlock_fenced\" (\"lock_until_ms\" ASC);\nCREATE TABLE IF NOT EXISTS \"linda_oidc_jwk_cache\" (\n    \"issuer_url\" TEXT NOT NULL,\n    \"kid\" TEXT NOT NULL,\n    \"public_jwk_json\" TEXT NOT NULL,\n    \"is_current\" INTEGER NOT NULL,\n    \"rotated_at_secs\" INTEGER NOT NULL,\n    PRIMARY KEY (\"issuer_url\", \"kid\")\n);\nCREATE TABLE IF NOT EXISTS \"linda_graphql_apq_vault\" (\n    \"query_hash\" TEXT PRIMARY KEY NOT NULL,\n    \"operation_name\" TEXT NOT NULL,\n    \"graphql_document\" TEXT NOT NULL,\n    \"registered_at_secs\" INTEGER NOT NULL\n);\n".to_owned(),
            DatabaseBackend::Postgres => "-- Fenced ShedLock Task Leases, OIDC JWK Rotation Cache & GraphQL APQ Vault DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_shedlock_fenced\" (\n    \"task_name\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"locked_by\" VARCHAR(128) NOT NULL,\n    \"fencing_token\" BIGINT NOT NULL CHECK (\"fencing_token\" > 0),\n    \"locked_at_ms\" BIGINT NOT NULL,\n    \"lock_until_ms\" BIGINT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS \"idx_linda_shedlock_fenced_until\" ON \"linda_shedlock_fenced\" (\"lock_until_ms\" ASC);\nCREATE TABLE IF NOT EXISTS \"linda_oidc_jwk_cache\" (\n    \"issuer_url\" VARCHAR(256) NOT NULL,\n    \"kid\" VARCHAR(128) NOT NULL,\n    \"public_jwk_json\" JSONB NOT NULL,\n    \"is_current\" BOOLEAN NOT NULL,\n    \"rotated_at_secs\" BIGINT NOT NULL,\n    PRIMARY KEY (\"issuer_url\", \"kid\")\n);\nCREATE TABLE IF NOT EXISTS \"linda_graphql_apq_vault\" (\n    \"query_hash\" VARCHAR(64) PRIMARY KEY NOT NULL,\n    \"operation_name\" VARCHAR(128) NOT NULL,\n    \"graphql_document\" TEXT NOT NULL,\n    \"registered_at_secs\" BIGINT NOT NULL\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- Fenced ShedLock Task Leases, OIDC JWK Rotation Cache & GraphQL APQ Vault DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_shedlock_fenced` (\n    `task_name` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `locked_by` VARCHAR(128) NOT NULL,\n    `fencing_token` BIGINT NOT NULL,\n    `locked_at_ms` BIGINT NOT NULL,\n    `lock_until_ms` BIGINT NOT NULL,\n    INDEX `idx_linda_shedlock_fenced_until` (`lock_until_ms` ASC)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_oidc_jwk_cache` (\n    `issuer_url` VARCHAR(256) NOT NULL,\n    `kid` VARCHAR(128) NOT NULL,\n    `public_jwk_json` JSON NOT NULL,\n    `is_current` TINYINT(1) NOT NULL,\n    `rotated_at_secs` BIGINT NOT NULL,\n    PRIMARY KEY (`issuer_url`, `kid`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_graphql_apq_vault` (\n    `query_hash` VARCHAR(64) PRIMARY KEY NOT NULL,\n    `operation_name` VARCHAR(128) NOT NULL,\n    `graphql_document` LONGTEXT NOT NULL,\n    `registered_at_secs` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- Fenced ShedLock Task Leases, OIDC JWK Rotation Cache & GraphQL APQ Vault DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_shedlock_fenced', N'U') IS NULL\nCREATE TABLE [dbo].[linda_shedlock_fenced] (\n    [task_name] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [locked_by] NVARCHAR(128) NOT NULL,\n    [fencing_token] BIGINT NOT NULL CHECK ([fencing_token] > 0),\n    [locked_at_ms] BIGINT NOT NULL,\n    [lock_until_ms] BIGINT NOT NULL,\n    INDEX [idx_linda_shedlock_fenced_until] NONCLUSTERED ([lock_until_ms] ASC)\n);\nIF OBJECT_ID(N'dbo.linda_oidc_jwk_cache', N'U') IS NULL\nCREATE TABLE [dbo].[linda_oidc_jwk_cache] (\n    [issuer_url] NVARCHAR(256) NOT NULL,\n    [kid] NVARCHAR(128) NOT NULL,\n    [public_jwk_json] NVARCHAR(MAX) NOT NULL,\n    [is_current] BIT NOT NULL,\n    [rotated_at_secs] BIGINT NOT NULL,\n    CONSTRAINT [pk_linda_oidc_jwk_cache] PRIMARY KEY CLUSTERED ([issuer_url], [kid])\n);\nIF OBJECT_ID(N'dbo.linda_graphql_apq_vault', N'U') IS NULL\nCREATE TABLE [dbo].[linda_graphql_apq_vault] (\n    [query_hash] NVARCHAR(64) NOT NULL PRIMARY KEY,\n    [operation_name] NVARCHAR(128) NOT NULL,\n    [graphql_document] NVARCHAR(MAX) NOT NULL,\n    [registered_at_secs] BIGINT NOT NULL\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- Fenced ShedLock Task Leases, OIDC JWK Rotation Cache & GraphQL APQ Vault DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_shedlock_fenced\" (\n    \"task_name\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"locked_by\" VARCHAR2(128 CHAR) NOT NULL,\n    \"fencing_token\" NUMBER(19) NOT NULL CHECK (\"fencing_token\" > 0),\n    \"locked_at_ms\" NUMBER(19) NOT NULL,\n    \"lock_until_ms\" NUMBER(19) NOT NULL\n);\nCREATE TABLE \"linda_oidc_jwk_cache\" (\n    \"issuer_url\" VARCHAR2(256 CHAR) NOT NULL,\n    \"kid\" VARCHAR2(128 CHAR) NOT NULL,\n    \"public_jwk_json\" CLOB NOT NULL,\n    \"is_current\" NUMBER(1) NOT NULL,\n    \"rotated_at_secs\" NUMBER(19) NOT NULL,\n    CONSTRAINT \"pk_linda_oidc_jwk_cache\" PRIMARY KEY (\"issuer_url\", \"kid\")\n);\nCREATE TABLE \"linda_graphql_apq_vault\" (\n    \"query_hash\" VARCHAR2(64 CHAR) PRIMARY KEY NOT NULL,\n    \"operation_name\" VARCHAR2(128 CHAR) NOT NULL,\n    \"graphql_document\" CLOB NOT NULL,\n    \"registered_at_secs\" NUMBER(19) NOT NULL\n);\n".to_owned(),
        },
        MigrationTemplate::ConfigEpochsDmn => match backend {
            DatabaseBackend::Sqlite => "-- MVCC {cipher} Config Epochs, STOMP ACK Journal & OMG DMN 1.4 Audit DDL (SQLite)\nCREATE TABLE IF NOT EXISTS \"linda_config_epoch_revisions\" (\n    \"epoch_no\" INTEGER PRIMARY KEY NOT NULL CHECK (\"epoch_no\" > 0),\n    \"revision_author\" TEXT NOT NULL,\n    \"cipher_key_version\" INTEGER NOT NULL CHECK (\"cipher_key_version\" > 0),\n    \"raw_properties_json\" TEXT NOT NULL,\n    \"checksum_hex\" TEXT NOT NULL,\n    \"committed_at_ms\" INTEGER NOT NULL\n);\nCREATE TABLE IF NOT EXISTS \"linda_stomp_ack_journal\" (\n    \"ack_id\" TEXT PRIMARY KEY NOT NULL,\n    \"destination\" TEXT NOT NULL,\n    \"subscriber_id\" TEXT NOT NULL,\n    \"delivery_attempt\" INTEGER NOT NULL,\n    \"dlq_routed\" INTEGER NOT NULL DEFAULT 0,\n    \"ack_deadline_ms\" INTEGER NOT NULL\n);\nCREATE TABLE IF NOT EXISTS \"linda_dmn_decision_audit\" (\n    \"audit_id\" TEXT PRIMARY KEY NOT NULL,\n    \"decision_id\" TEXT NOT NULL,\n    \"hit_policy\" TEXT NOT NULL,\n    \"matched_rules_csv\" TEXT NOT NULL,\n    \"selected_label\" TEXT NOT NULL,\n    \"aggregated_numeric\" INTEGER NOT NULL,\n    \"evaluated_at_ms\" INTEGER NOT NULL\n);\n".to_owned(),
            DatabaseBackend::Postgres => "-- MVCC {cipher} Config Epochs, STOMP ACK Journal & OMG DMN 1.4 Audit DDL (PostgreSQL)\nCREATE TABLE IF NOT EXISTS \"linda_config_epoch_revisions\" (\n    \"epoch_no\" BIGINT PRIMARY KEY NOT NULL CHECK (\"epoch_no\" > 0),\n    \"revision_author\" VARCHAR(128) NOT NULL,\n    \"cipher_key_version\" INTEGER NOT NULL CHECK (\"cipher_key_version\" > 0),\n    \"raw_properties_json\" JSONB NOT NULL,\n    \"checksum_hex\" VARCHAR(64) NOT NULL,\n    \"committed_at_ms\" BIGINT NOT NULL\n);\nCREATE TABLE IF NOT EXISTS \"linda_stomp_ack_journal\" (\n    \"ack_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"destination\" VARCHAR(255) NOT NULL,\n    \"subscriber_id\" VARCHAR(128) NOT NULL,\n    \"delivery_attempt\" INTEGER NOT NULL,\n    \"dlq_routed\" BOOLEAN NOT NULL DEFAULT FALSE,\n    \"ack_deadline_ms\" BIGINT NOT NULL\n);\nCREATE TABLE IF NOT EXISTS \"linda_dmn_decision_audit\" (\n    \"audit_id\" VARCHAR(128) PRIMARY KEY NOT NULL,\n    \"decision_id\" VARCHAR(128) NOT NULL,\n    \"hit_policy\" VARCHAR(32) NOT NULL,\n    \"matched_rules_csv\" TEXT NOT NULL,\n    \"selected_label\" VARCHAR(128) NOT NULL,\n    \"aggregated_numeric\" BIGINT NOT NULL,\n    \"evaluated_at_ms\" BIGINT NOT NULL\n);\n".to_owned(),
            DatabaseBackend::MySql | DatabaseBackend::MariaDb => "-- MVCC {cipher} Config Epochs, STOMP ACK Journal & OMG DMN 1.4 Audit DDL (MySQL / MariaDB)\nCREATE TABLE IF NOT EXISTS `linda_config_epoch_revisions` (\n    `epoch_no` BIGINT PRIMARY KEY NOT NULL,\n    `revision_author` VARCHAR(128) NOT NULL,\n    `cipher_key_version` INT NOT NULL,\n    `raw_properties_json` JSON NOT NULL,\n    `checksum_hex` VARCHAR(64) NOT NULL,\n    `committed_at_ms` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_stomp_ack_journal` (\n    `ack_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `destination` VARCHAR(255) NOT NULL,\n    `subscriber_id` VARCHAR(128) NOT NULL,\n    `delivery_attempt` INT NOT NULL,\n    `dlq_routed` TINYINT(1) NOT NULL DEFAULT 0,\n    `ack_deadline_ms` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\nCREATE TABLE IF NOT EXISTS `linda_dmn_decision_audit` (\n    `audit_id` VARCHAR(128) PRIMARY KEY NOT NULL,\n    `decision_id` VARCHAR(128) NOT NULL,\n    `hit_policy` VARCHAR(32) NOT NULL,\n    `matched_rules_csv` TEXT NOT NULL,\n    `selected_label` VARCHAR(128) NOT NULL,\n    `aggregated_numeric` BIGINT NOT NULL,\n    `evaluated_at_ms` BIGINT NOT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n".to_owned(),
            DatabaseBackend::Mssql => "-- MVCC {cipher} Config Epochs, STOMP ACK Journal & OMG DMN 1.4 Audit DDL (SQL Server)\nIF OBJECT_ID(N'dbo.linda_config_epoch_revisions', N'U') IS NULL\nCREATE TABLE [dbo].[linda_config_epoch_revisions] (\n    [epoch_no] BIGINT NOT NULL PRIMARY KEY CHECK ([epoch_no] > 0),\n    [revision_author] NVARCHAR(128) NOT NULL,\n    [cipher_key_version] INT NOT NULL CHECK ([cipher_key_version] > 0),\n    [raw_properties_json] NVARCHAR(MAX) NOT NULL,\n    [checksum_hex] NVARCHAR(64) NOT NULL,\n    [committed_at_ms] BIGINT NOT NULL\n);\nIF OBJECT_ID(N'dbo.linda_stomp_ack_journal', N'U') IS NULL\nCREATE TABLE [dbo].[linda_stomp_ack_journal] (\n    [ack_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [destination] NVARCHAR(255) NOT NULL,\n    [subscriber_id] NVARCHAR(128) NOT NULL,\n    [delivery_attempt] INT NOT NULL,\n    [dlq_routed] BIT NOT NULL DEFAULT 0,\n    [ack_deadline_ms] BIGINT NOT NULL\n);\nIF OBJECT_ID(N'dbo.linda_dmn_decision_audit', N'U') IS NULL\nCREATE TABLE [dbo].[linda_dmn_decision_audit] (\n    [audit_id] NVARCHAR(128) NOT NULL PRIMARY KEY,\n    [decision_id] NVARCHAR(128) NOT NULL,\n    [hit_policy] NVARCHAR(32) NOT NULL,\n    [matched_rules_csv] NVARCHAR(MAX) NOT NULL,\n    [selected_label] NVARCHAR(128) NOT NULL,\n    [aggregated_numeric] BIGINT NOT NULL,\n    [evaluated_at_ms] BIGINT NOT NULL\n);\n".to_owned(),
            DatabaseBackend::Oracle => "-- MVCC {cipher} Config Epochs, STOMP ACK Journal & OMG DMN 1.4 Audit DDL (Oracle Database 19c / 23ai)\nCREATE TABLE \"linda_config_epoch_revisions\" (\n    \"epoch_no\" NUMBER(19) PRIMARY KEY NOT NULL CHECK (\"epoch_no\" > 0),\n    \"revision_author\" VARCHAR2(128 CHAR) NOT NULL,\n    \"cipher_key_version\" NUMBER(10) NOT NULL CHECK (\"cipher_key_version\" > 0),\n    \"raw_properties_json\" CLOB NOT NULL,\n    \"checksum_hex\" VARCHAR2(64 CHAR) NOT NULL,\n    \"committed_at_ms\" NUMBER(19) NOT NULL\n);\nCREATE TABLE \"linda_stomp_ack_journal\" (\n    \"ack_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"destination\" VARCHAR2(255 CHAR) NOT NULL,\n    \"subscriber_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"delivery_attempt\" NUMBER(10) NOT NULL,\n    \"dlq_routed\" NUMBER(1) DEFAULT 0 NOT NULL,\n    \"ack_deadline_ms\" NUMBER(19) NOT NULL\n);\nCREATE TABLE \"linda_dmn_decision_audit\" (\n    \"audit_id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL,\n    \"decision_id\" VARCHAR2(128 CHAR) NOT NULL,\n    \"hit_policy\" VARCHAR2(32 CHAR) NOT NULL,\n    \"matched_rules_csv\" CLOB NOT NULL,\n    \"selected_label\" VARCHAR2(128 CHAR) NOT NULL,\n    \"aggregated_numeric\" NUMBER(19) NOT NULL,\n    \"evaluated_at_ms\" NUMBER(19) NOT NULL\n);\n".to_owned(),
        },
    }
}

fn next_migration_version(directory: &Path, timestamp: u128) -> io::Result<u128> {
    let mut next_version = timestamp;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() || path.extension().and_then(OsStr::to_str) != Some("sql")
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
            continue;
        };
        let Some((version, _)) = stem.split_once('_') else {
            continue;
        };
        let Ok(version) = version.parse::<u128>() else {
            continue;
        };
        let following_version = version.checked_add(1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "migration version space exhausted",
            )
        })?;
        next_version = next_version.max(following_version);
    }
    Ok(next_version)
}
