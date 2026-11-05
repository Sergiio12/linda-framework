// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Media Provenance (`C2PA v2.1` and `ISO/IEC 19566-5 JUMBF`), Ultra-Low-Latency IP Broadcast
//! (`SMPTE ST 2110-20/21`, `ANSI/SCTE 35`, and `RIST`), and Enterprise Groupware (`IETF RFC 8620 JMAP`,
//! `RFC 5545 CalDAV`, and `RFC 5228 Sieve`) SQL Catalog (`linda_c2pa_manifest_ledgers`,
//! `linda_scte35_splice_schedules`, and `linda_jmap_state_changes`).
//!
//! Surpasses **Adobe c2pa-java JDBC stores**, **AWS Elemental / Broadcast Traffic SQL schedules**,
//! and **Apache James Guice/JPA JMAP stores** with parameterized multi-engine SQL across
//! SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`),
//! with zero production panics.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `C2PA v2.1` Content Credentials & EU AI Act Art. 50 provenance ledgers.
pub const DEFAULT_C2PA_MANIFEST_LEDGERS_TABLE: &str = "linda_c2pa_manifest_ledgers";
/// Default SQL table for `ANSI/SCTE 35` frame-accurate broadcast splice schedules.
pub const DEFAULT_SCTE35_SPLICE_SCHEDULES_TABLE: &str = "linda_scte35_splice_schedules";
/// Default SQL table for `IETF RFC 8620 JMAP` monotonic state-change delta logs.
pub const DEFAULT_JMAP_STATE_CHANGES_TABLE: &str = "linda_jmap_state_changes";

/// Persistent row model for `linda_c2pa_manifest_ledgers`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedC2paManifestRow {
    pub asset_id: String,
    pub manifest_urn: String,
    pub hard_binding_sha256: String,
    pub ai_source_type: String,
    pub claim_status: String,
    pub signed_at_ms: i64,
}

/// Persistent row model for `linda_scte35_splice_schedules`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedScte35SpliceRow {
    pub splice_event_id: String,
    pub channel_slug: String,
    pub pts_ticks_90khz: i64,
    pub break_duration_ticks: i64,
    pub crc32_hex: String,
    pub scheduled_at_ms: i64,
}

/// Persistent row model for `linda_jmap_state_changes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedJmapChangeRow {
    pub change_id: String,
    pub account_id: String,
    pub type_name: String,
    pub state_seq: i64,
    pub object_id: String,
    pub change_kind: String,
}

fn require_non_empty(
    dialect: SqlDialect,
    field: &'static str,
    raw: &str,
) -> Result<(), QueryBuildError> {
    if raw.trim().is_empty() {
        return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
            dialect: dialect.as_str(),
            identifier: field.to_owned(),
            reason: "media_broadcast_jmap SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for C2PA manifests, SCTE-35 splice schedules, and JMAP state deltas.
pub struct MediaBroadcastAndJmapSqlCatalog;

impl MediaBroadcastAndJmapSqlCatalog {
    /// Emits idempotent DDL for `linda_c2pa_manifest_ledgers` across all 6 SQL engines.
    pub fn create_c2pa_manifest_ledgers_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_status_ts"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 asset_id TEXT PRIMARY KEY,\n\
                 manifest_urn TEXT NOT NULL,\n\
                 hard_binding_sha256 TEXT NOT NULL,\n\
                 ai_source_type TEXT NOT NULL,\n\
                 claim_status TEXT NOT NULL,\n\
                 signed_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (claim_status, signed_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 asset_id VARCHAR(64) PRIMARY KEY,\n\
                 manifest_urn VARCHAR(128) NOT NULL,\n\
                 hard_binding_sha256 VARCHAR(64) NOT NULL,\n\
                 ai_source_type VARCHAR(128) NOT NULL,\n\
                 claim_status VARCHAR(32) NOT NULL,\n\
                 signed_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (claim_status, signed_at_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 asset_id VARCHAR(64) PRIMARY KEY,\n\
                 manifest_urn VARCHAR(128) NOT NULL,\n\
                 hard_binding_sha256 VARCHAR(64) NOT NULL,\n\
                 ai_source_type VARCHAR(128) NOT NULL,\n\
                 claim_status VARCHAR(32) NOT NULL,\n\
                 signed_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (claim_status, signed_at_ms)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 asset_id NVARCHAR(64) PRIMARY KEY,\n\
                 manifest_urn NVARCHAR(128) NOT NULL,\n\
                 hard_binding_sha256 NVARCHAR(64) NOT NULL,\n\
                 ai_source_type NVARCHAR(128) NOT NULL,\n\
                 claim_status NVARCHAR(32) NOT NULL,\n\
                 signed_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 asset_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 manifest_urn VARCHAR2(128 CHAR) NOT NULL,\n\
                 hard_binding_sha256 VARCHAR2(64 CHAR) NOT NULL,\n\
                 ai_source_type VARCHAR2(128 CHAR) NOT NULL,\n\
                 claim_status VARCHAR2(32 CHAR) NOT NULL,\n\
                 signed_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_scte35_splice_schedules` across all 6 SQL engines.
    pub fn create_scte35_splice_schedules_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 splice_event_id TEXT PRIMARY KEY,\n\
                 channel_slug TEXT NOT NULL,\n\
                 pts_ticks_90khz INTEGER NOT NULL,\n\
                 break_duration_ticks INTEGER NOT NULL,\n\
                 crc32_hex TEXT NOT NULL,\n\
                 scheduled_at_ms INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 splice_event_id VARCHAR(64) PRIMARY KEY,\n\
                 channel_slug VARCHAR(128) NOT NULL,\n\
                 pts_ticks_90khz BIGINT NOT NULL,\n\
                 break_duration_ticks BIGINT NOT NULL,\n\
                 crc32_hex VARCHAR(16) NOT NULL,\n\
                 scheduled_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 splice_event_id VARCHAR(64) PRIMARY KEY,\n\
                 channel_slug VARCHAR(128) NOT NULL,\n\
                 pts_ticks_90khz BIGINT NOT NULL,\n\
                 break_duration_ticks BIGINT NOT NULL,\n\
                 crc32_hex VARCHAR(16) NOT NULL,\n\
                 scheduled_at_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 splice_event_id NVARCHAR(64) PRIMARY KEY,\n\
                 channel_slug NVARCHAR(128) NOT NULL,\n\
                 pts_ticks_90khz BIGINT NOT NULL,\n\
                 break_duration_ticks BIGINT NOT NULL,\n\
                 crc32_hex NVARCHAR(16) NOT NULL,\n\
                 scheduled_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 splice_event_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 channel_slug VARCHAR2(128 CHAR) NOT NULL,\n\
                 pts_ticks_90khz NUMBER(19) NOT NULL,\n\
                 break_duration_ticks NUMBER(19) NOT NULL,\n\
                 crc32_hex VARCHAR2(16 CHAR) NOT NULL,\n\
                 scheduled_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_jmap_state_changes` across all 6 SQL engines.
    pub fn create_jmap_state_changes_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 change_id TEXT PRIMARY KEY,\n\
                 account_id TEXT NOT NULL,\n\
                 type_name TEXT NOT NULL,\n\
                 state_seq INTEGER NOT NULL,\n\
                 object_id TEXT NOT NULL,\n\
                 change_kind TEXT NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 change_id VARCHAR(64) PRIMARY KEY,\n\
                 account_id VARCHAR(128) NOT NULL,\n\
                 type_name VARCHAR(64) NOT NULL,\n\
                 state_seq BIGINT NOT NULL,\n\
                 object_id VARCHAR(128) NOT NULL,\n\
                 change_kind VARCHAR(32) NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 change_id VARCHAR(64) PRIMARY KEY,\n\
                 account_id VARCHAR(128) NOT NULL,\n\
                 type_name VARCHAR(64) NOT NULL,\n\
                 state_seq BIGINT NOT NULL,\n\
                 object_id VARCHAR(128) NOT NULL,\n\
                 change_kind VARCHAR(32) NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 change_id NVARCHAR(64) PRIMARY KEY,\n\
                 account_id NVARCHAR(128) NOT NULL,\n\
                 type_name NVARCHAR(64) NOT NULL,\n\
                 state_seq BIGINT NOT NULL,\n\
                 object_id NVARCHAR(128) NOT NULL,\n\
                 change_kind NVARCHAR(32) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 change_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 account_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 type_name VARCHAR2(64 CHAR) NOT NULL,\n\
                 state_seq NUMBER(19) NOT NULL,\n\
                 object_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 change_kind VARCHAR2(32 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a C2PA manifest provenance entry.
    pub fn insert_c2pa_manifest_ledger_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedC2paManifestRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "asset_id", &row.asset_id)?;
        require_non_empty(dialect, "manifest_urn", &row.manifest_urn)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "asset_id",
                "manifest_urn",
                "hard_binding_sha256",
                "ai_source_type",
                "claim_status",
                "signed_at_ms",
            ])
            .row([
                SqlValue::Text(row.asset_id.clone()),
                SqlValue::Text(row.manifest_urn.clone()),
                SqlValue::Text(row.hard_binding_sha256.clone()),
                SqlValue::Text(row.ai_source_type.clone()),
                SqlValue::Text(row.claim_status.clone()),
                SqlValue::Int64(row.signed_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an ANSI/SCTE 35 ad-splice schedule row.
    pub fn insert_scte35_splice_schedule_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedScte35SpliceRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "splice_event_id", &row.splice_event_id)?;
        require_non_empty(dialect, "channel_slug", &row.channel_slug)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "splice_event_id",
                "channel_slug",
                "pts_ticks_90khz",
                "break_duration_ticks",
                "crc32_hex",
                "scheduled_at_ms",
            ])
            .row([
                SqlValue::Text(row.splice_event_id.clone()),
                SqlValue::Text(row.channel_slug.clone()),
                SqlValue::Int64(row.pts_ticks_90khz),
                SqlValue::Int64(row.break_duration_ticks),
                SqlValue::Text(row.crc32_hex.clone()),
                SqlValue::Int64(row.scheduled_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an IETF RFC 8620 JMAP state-change log entry.
    pub fn insert_jmap_state_change_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedJmapChangeRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "change_id", &row.change_id)?;
        require_non_empty(dialect, "account_id", &row.account_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "change_id",
                "account_id",
                "type_name",
                "state_seq",
                "object_id",
                "change_kind",
            ])
            .row([
                SqlValue::Text(row.change_id.clone()),
                SqlValue::Text(row.account_id.clone()),
                SqlValue::Text(row.type_name.clone()),
                SqlValue::Int64(row.state_seq),
                SqlValue::Text(row.object_id.clone()),
                SqlValue::Text(row.change_kind.clone()),
            ])
            .build()
    }

    /// Parameterized `SELECT` retrieving JMAP state changes newer than `since_seq` for `(account_id, type_name)`.
    pub fn select_jmap_changes_since_query(
        dialect: SqlDialect,
        table_name: &str,
        account_id: &str,
        type_name: &str,
        since_seq: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "account_id", account_id)?;
        require_non_empty(dialect, "type_name", type_name)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT change_id, account_id, type_name, state_seq, object_id, change_kind \
                 FROM {qt} WHERE account_id = {p1} AND type_name = {p2} AND state_seq > {p3} \
                 ORDER BY state_seq ASC"
            ),
            params: vec![
                SqlValue::Text(account_id.trim().to_owned()),
                SqlValue::Text(type_name.trim().to_owned()),
                SqlValue::Int64(since_seq),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_DIALECTS: [SqlDialect; 6] = [
        SqlDialect::Sqlite,
        SqlDialect::Postgres,
        SqlDialect::MySql,
        SqlDialect::MariaDb,
        SqlDialect::Mssql,
        SqlDialect::Oracle,
    ];

    #[test]
    fn generates_idempotent_c2pa_scte35_and_jmap_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = MediaBroadcastAndJmapSqlCatalog::create_c2pa_manifest_ledgers_ddl(
                dialect,
                DEFAULT_C2PA_MANIFEST_LEDGERS_TABLE,
            )
            .expect("d1");
            let d2 = MediaBroadcastAndJmapSqlCatalog::create_scte35_splice_schedules_ddl(
                dialect,
                DEFAULT_SCTE35_SPLICE_SCHEDULES_TABLE,
            )
            .expect("d2");
            let d3 = MediaBroadcastAndJmapSqlCatalog::create_jmap_state_changes_ddl(
                dialect,
                DEFAULT_JMAP_STATE_CHANGES_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("linda_c2pa_manifest_ledgers"));
            assert!(d2.contains("linda_scte35_splice_schedules"));
            assert!(d3.contains("linda_jmap_state_changes"));
        }
    }

    #[test]
    fn builds_parameterized_inserts_and_selects_across_postgres_mssql_and_oracle() {
        let c2pa_row = PersistedC2paManifestRow {
            asset_id: "asset-52-01".to_owned(),
            manifest_urn: "urn:uuid:52-c2pa".to_owned(),
            hard_binding_sha256: "e3b0c44298fc1c149afbf4c8996fb924".to_owned(),
            ai_source_type: "trainedAlgorithmicMedia".to_owned(),
            claim_status: "VERIFIED".to_owned(),
            signed_at_ms: 1_762_050_000_000,
        };
        let q_pg = MediaBroadcastAndJmapSqlCatalog::insert_c2pa_manifest_ledger_query(
            SqlDialect::Postgres,
            DEFAULT_C2PA_MANIFEST_LEDGERS_TABLE,
            &c2pa_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let scte_row = PersistedScte35SpliceRow {
            splice_event_id: "scte-52-01".to_owned(),
            channel_slug: "uhd-es-01".to_owned(),
            pts_ticks_90khz: 8_100_000,
            break_duration_ticks: 2_700_000,
            crc32_hex: "A1B2C3D4".to_owned(),
            scheduled_at_ms: 1_762_050_000_000,
        };
        let q_ms = MediaBroadcastAndJmapSqlCatalog::insert_scte35_splice_schedule_query(
            SqlDialect::Mssql,
            DEFAULT_SCTE35_SPLICE_SCHEDULES_TABLE,
            &scte_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let jmap_row = PersistedJmapChangeRow {
            change_id: "chg-52-01".to_owned(),
            account_id: "acct-es-01".to_owned(),
            type_name: "Email".to_owned(),
            state_seq: 42,
            object_id: "M88192".to_owned(),
            change_kind: "CREATED".to_owned(),
        };
        let q_ora = MediaBroadcastAndJmapSqlCatalog::insert_jmap_state_change_query(
            SqlDialect::Oracle,
            DEFAULT_JMAP_STATE_CHANGES_TABLE,
            &jmap_row,
        )
        .expect("oracle insert");
        assert!(q_ora.sql.contains(":1") && q_ora.sql.contains(":6"));

        let sel = MediaBroadcastAndJmapSqlCatalog::select_jmap_changes_since_query(
            SqlDialect::Oracle,
            DEFAULT_JMAP_STATE_CHANGES_TABLE,
            "acct-es-01",
            "Email",
            10,
        )
        .expect("oracle select");
        assert!(sel.sql.contains(":1") && sel.sql.contains(":3"));
    }

    #[test]
    fn rejects_sql_injection_table_names_and_empty_mandatory_fields() {
        assert!(
            MediaBroadcastAndJmapSqlCatalog::create_c2pa_manifest_ledgers_ddl(
                SqlDialect::Postgres,
                "bad; DROP TABLE users;--"
            )
            .is_err()
        );
        assert!(
            MediaBroadcastAndJmapSqlCatalog::select_jmap_changes_since_query(
                SqlDialect::Postgres,
                DEFAULT_JMAP_STATE_CHANGES_TABLE,
                "   ",
                "Email",
                0
            )
            .is_err()
        );
    }
}
