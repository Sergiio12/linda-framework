// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine IETF RFC 9000 `QUIC v1` / `HTTP/3 WebTransport` Session Ledger, LF AI & Data
//! `OpenLineage v2` / `ODCS v3.0` / `WAP` Data Quality Contract Audit, and `RTCM 10403.3`
//! `CRC-24Q` RTK GNSS / `RAIM FDE` Navigation Epoch SQL Catalog
//! (`linda_quic_webtransport_sessions`, `linda_openlineage_wap_contracts`, and
//! `linda_rtcm3_raim_gnss_epochs`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for RFC 9000 / RFC 9220 QUIC v1 & HTTP/3 WebTransport sessions.
pub const DEFAULT_QUIC_WEBTRANSPORT_SESSIONS_TABLE: &str = "linda_quic_webtransport_sessions";
/// Default SQL table for OpenLineage v2 column-level lineage, ODCS v3.0 contracts & WAP verdicts.
pub const DEFAULT_OPENLINEAGE_WAP_CONTRACTS_TABLE: &str = "linda_openlineage_wap_contracts";
/// Default SQL table for RTCM 10403.3 `CRC-24Q` RTK GNSS & RAIM FDE integrity epochs.
pub const DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE: &str = "linda_rtcm3_raim_gnss_epochs";

/// Persistent row model for `linda_quic_webtransport_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedQuicWebTransportRow {
    pub session_key: String,
    pub dcid_hex: String,
    pub alpn_protocol: String,
    pub qpack_table_bytes: i64,
    pub quarter_stream_id: i64,
    pub pto_micros: i64,
}

/// Persistent row model for `linda_openlineage_wap_contracts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedOpenLineageWapRow {
    pub run_id: String,
    pub dataset_urn: String,
    pub odcs_compatibility: String,
    pub null_rate_bps: i64,
    pub pii_unmasked_leaks: i64,
    pub wap_verdict: String,
}

/// Persistent row model for `linda_rtcm3_raim_gnss_epochs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedRtcm3RaimEpochRow {
    pub epoch_id: String,
    pub ntrip_mountpoint: String,
    pub rtcm_message_number: i64,
    pub crc24q_hex: String,
    pub hpl_mm: i64,
    pub raim_status: String,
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
            reason: "quic_lineage_gnss SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for QUIC/WebTransport sessions, OpenLineage/WAP contracts, and RTCM3/RAIM GNSS epochs.
pub struct QuicWebTransportLineageAndGnssSqlCatalog;

impl QuicWebTransportLineageAndGnssSqlCatalog {
    /// Emits idempotent DDL for `linda_quic_webtransport_sessions` across all 6 SQL engines.
    pub fn create_quic_webtransport_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_dcid_alpn"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_key TEXT PRIMARY KEY,\n\
                 dcid_hex TEXT NOT NULL,\n\
                 alpn_protocol TEXT NOT NULL,\n\
                 qpack_table_bytes INTEGER NOT NULL,\n\
                 quarter_stream_id INTEGER NOT NULL,\n\
                 pto_micros INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (dcid_hex, alpn_protocol);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_key VARCHAR(96) PRIMARY KEY,\n\
                 dcid_hex VARCHAR(48) NOT NULL,\n\
                 alpn_protocol VARCHAR(32) NOT NULL,\n\
                 qpack_table_bytes BIGINT NOT NULL,\n\
                 quarter_stream_id BIGINT NOT NULL,\n\
                 pto_micros BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (dcid_hex, alpn_protocol);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_key VARCHAR(96) PRIMARY KEY,\n\
                 dcid_hex VARCHAR(48) NOT NULL,\n\
                 alpn_protocol VARCHAR(32) NOT NULL,\n\
                 qpack_table_bytes BIGINT NOT NULL,\n\
                 quarter_stream_id BIGINT NOT NULL,\n\
                 pto_micros BIGINT NOT NULL,\n\
                 INDEX {idx} (dcid_hex, alpn_protocol)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 session_key NVARCHAR(96) PRIMARY KEY,\n\
                 dcid_hex NVARCHAR(48) NOT NULL,\n\
                 alpn_protocol NVARCHAR(32) NOT NULL,\n\
                 qpack_table_bytes BIGINT NOT NULL,\n\
                 quarter_stream_id BIGINT NOT NULL,\n\
                 pto_micros BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 session_key VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 dcid_hex VARCHAR2(48 CHAR) NOT NULL,\n\
                 alpn_protocol VARCHAR2(32 CHAR) NOT NULL,\n\
                 qpack_table_bytes NUMBER(19) NOT NULL,\n\
                 quarter_stream_id NUMBER(19) NOT NULL,\n\
                 pto_micros NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_openlineage_wap_contracts` across all 6 SQL engines.
    pub fn create_openlineage_wap_contracts_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_ds_verdict"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 run_id TEXT PRIMARY KEY,\n\
                 dataset_urn TEXT NOT NULL,\n\
                 odcs_compatibility TEXT NOT NULL,\n\
                 null_rate_bps INTEGER NOT NULL,\n\
                 pii_unmasked_leaks INTEGER NOT NULL,\n\
                 wap_verdict TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (dataset_urn, wap_verdict);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 run_id VARCHAR(96) PRIMARY KEY,\n\
                 dataset_urn VARCHAR(128) NOT NULL,\n\
                 odcs_compatibility VARCHAR(24) NOT NULL,\n\
                 null_rate_bps BIGINT NOT NULL,\n\
                 pii_unmasked_leaks BIGINT NOT NULL,\n\
                 wap_verdict VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (dataset_urn, wap_verdict);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 run_id VARCHAR(96) PRIMARY KEY,\n\
                 dataset_urn VARCHAR(128) NOT NULL,\n\
                 odcs_compatibility VARCHAR(24) NOT NULL,\n\
                 null_rate_bps BIGINT NOT NULL,\n\
                 pii_unmasked_leaks BIGINT NOT NULL,\n\
                 wap_verdict VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (dataset_urn, wap_verdict)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 run_id NVARCHAR(96) PRIMARY KEY,\n\
                 dataset_urn NVARCHAR(128) NOT NULL,\n\
                 odcs_compatibility NVARCHAR(24) NOT NULL,\n\
                 null_rate_bps BIGINT NOT NULL,\n\
                 pii_unmasked_leaks BIGINT NOT NULL,\n\
                 wap_verdict NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 run_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 dataset_urn VARCHAR2(128 CHAR) NOT NULL,\n\
                 odcs_compatibility VARCHAR2(24 CHAR) NOT NULL,\n\
                 null_rate_bps NUMBER(19) NOT NULL,\n\
                 pii_unmasked_leaks NUMBER(19) NOT NULL,\n\
                 wap_verdict VARCHAR2(48 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_rtcm3_raim_gnss_epochs` across all 6 SQL engines.
    pub fn create_rtcm3_raim_gnss_epochs_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_mnt_hpl"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 epoch_id TEXT PRIMARY KEY,\n\
                 ntrip_mountpoint TEXT NOT NULL,\n\
                 rtcm_message_number INTEGER NOT NULL,\n\
                 crc24q_hex TEXT NOT NULL,\n\
                 hpl_mm INTEGER NOT NULL,\n\
                 raim_status TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (ntrip_mountpoint, hpl_mm);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 epoch_id VARCHAR(96) PRIMARY KEY,\n\
                 ntrip_mountpoint VARCHAR(64) NOT NULL,\n\
                 rtcm_message_number BIGINT NOT NULL,\n\
                 crc24q_hex VARCHAR(16) NOT NULL,\n\
                 hpl_mm BIGINT NOT NULL,\n\
                 raim_status VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (ntrip_mountpoint, hpl_mm);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 epoch_id VARCHAR(96) PRIMARY KEY,\n\
                 ntrip_mountpoint VARCHAR(64) NOT NULL,\n\
                 rtcm_message_number BIGINT NOT NULL,\n\
                 crc24q_hex VARCHAR(16) NOT NULL,\n\
                 hpl_mm BIGINT NOT NULL,\n\
                 raim_status VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (ntrip_mountpoint, hpl_mm)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 epoch_id NVARCHAR(96) PRIMARY KEY,\n\
                 ntrip_mountpoint NVARCHAR(64) NOT NULL,\n\
                 rtcm_message_number BIGINT NOT NULL,\n\
                 crc24q_hex NVARCHAR(16) NOT NULL,\n\
                 hpl_mm BIGINT NOT NULL,\n\
                 raim_status NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 epoch_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 ntrip_mountpoint VARCHAR2(64 CHAR) NOT NULL,\n\
                 rtcm_message_number NUMBER(19) NOT NULL,\n\
                 crc24q_hex VARCHAR2(16 CHAR) NOT NULL,\n\
                 hpl_mm NUMBER(19) NOT NULL,\n\
                 raim_status VARCHAR2(48 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a QUIC v1 / HTTP/3 WebTransport session row.
    pub fn insert_quic_webtransport_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedQuicWebTransportRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_key", &row.session_key)?;
        require_non_empty(dialect, "dcid_hex", &row.dcid_hex)?;
        require_non_empty(dialect, "alpn_protocol", &row.alpn_protocol)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "session_key",
                "dcid_hex",
                "alpn_protocol",
                "qpack_table_bytes",
                "quarter_stream_id",
                "pto_micros",
            ])
            .row([
                SqlValue::Text(row.session_key.clone()),
                SqlValue::Text(row.dcid_hex.clone()),
                SqlValue::Text(row.alpn_protocol.clone()),
                SqlValue::Int64(row.qpack_table_bytes),
                SqlValue::Int64(row.quarter_stream_id),
                SqlValue::Int64(row.pto_micros),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an OpenLineage v2 / ODCS v3.0 / WAP quality audit row.
    pub fn insert_openlineage_wap_contract_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedOpenLineageWapRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "run_id", &row.run_id)?;
        require_non_empty(dialect, "dataset_urn", &row.dataset_urn)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "run_id",
                "dataset_urn",
                "odcs_compatibility",
                "null_rate_bps",
                "pii_unmasked_leaks",
                "wap_verdict",
            ])
            .row([
                SqlValue::Text(row.run_id.clone()),
                SqlValue::Text(row.dataset_urn.clone()),
                SqlValue::Text(row.odcs_compatibility.clone()),
                SqlValue::Int64(row.null_rate_bps),
                SqlValue::Int64(row.pii_unmasked_leaks),
                SqlValue::Text(row.wap_verdict.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an RTCM 10403.3 `CRC-24Q` RTK GNSS / RAIM FDE epoch row.
    pub fn insert_rtcm3_raim_epoch_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedRtcm3RaimEpochRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "epoch_id", &row.epoch_id)?;
        require_non_empty(dialect, "ntrip_mountpoint", &row.ntrip_mountpoint)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "epoch_id",
                "ntrip_mountpoint",
                "rtcm_message_number",
                "crc24q_hex",
                "hpl_mm",
                "raim_status",
            ])
            .row([
                SqlValue::Text(row.epoch_id.clone()),
                SqlValue::Text(row.ntrip_mountpoint.clone()),
                SqlValue::Int64(row.rtcm_message_number),
                SqlValue::Text(row.crc24q_hex.clone()),
                SqlValue::Int64(row.hpl_mm),
                SqlValue::Text(row.raim_status.clone()),
            ])
            .build()
    }

    /// Parameterized query selecting degraded RAIM GNSS epochs where `hpl_mm > hal_mm` on `ntrip_mountpoint`.
    pub fn select_degraded_raim_epochs_query(
        dialect: SqlDialect,
        table_name: &str,
        ntrip_mountpoint: &str,
        hal_limit_mm: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "ntrip_mountpoint", ntrip_mountpoint)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT epoch_id, ntrip_mountpoint, rtcm_message_number, crc24q_hex, hpl_mm, raim_status \
                 FROM {qt} WHERE ntrip_mountpoint = {p1} AND hpl_mm > {p2} \
                 ORDER BY hpl_mm DESC"
            ),
            params: vec![
                SqlValue::Text(ntrip_mountpoint.to_owned()),
                SqlValue::Int64(hal_limit_mm),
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
    fn generates_idempotent_quic_webtransport_openlineage_wap_and_rtcm3_raim_ddl_for_all_six_sql_engines(
    ) {
        for dialect in ALL_DIALECTS {
            let d1 =
                QuicWebTransportLineageAndGnssSqlCatalog::create_quic_webtransport_sessions_ddl(
                    dialect,
                    DEFAULT_QUIC_WEBTRANSPORT_SESSIONS_TABLE,
                )
                .expect("d1");
            let d2 =
                QuicWebTransportLineageAndGnssSqlCatalog::create_openlineage_wap_contracts_ddl(
                    dialect,
                    DEFAULT_OPENLINEAGE_WAP_CONTRACTS_TABLE,
                )
                .expect("d2");
            let d3 = QuicWebTransportLineageAndGnssSqlCatalog::create_rtcm3_raim_gnss_epochs_ddl(
                dialect,
                DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("qpack_table_bytes") && d2.contains("wap_verdict"));
            assert!(d3.contains("rtcm_message_number"));
        }
    }

    #[test]
    fn parameterizes_quic_openlineage_and_rtcm3_queries_across_postgres_mssql_and_oracle() {
        let quic_row = PersistedQuicWebTransportRow {
            session_key: "wt-sess-2026-0056".to_owned(),
            dcid_hex: "8394c8f03e515708".to_owned(),
            alpn_protocol: "h3".to_owned(),
            qpack_table_bytes: 4096,
            quarter_stream_id: 1,
            pto_micros: 260_000,
        };
        let q_pg =
            QuicWebTransportLineageAndGnssSqlCatalog::insert_quic_webtransport_session_query(
                SqlDialect::Postgres,
                DEFAULT_QUIC_WEBTRANSPORT_SESSIONS_TABLE,
                &quic_row,
            )
            .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let lin_row = PersistedOpenLineageWapRow {
            run_id: "ol-run-56-0001".to_owned(),
            dataset_urn: "iceberg://mart.public_kpis".to_owned(),
            odcs_compatibility: "BACKWARD".to_owned(),
            null_rate_bps: 12,
            pii_unmasked_leaks: 0,
            wap_verdict: "WAP_PROMOTE_TO_MAIN".to_owned(),
        };
        let q_ms = QuicWebTransportLineageAndGnssSqlCatalog::insert_openlineage_wap_contract_query(
            SqlDialect::Mssql,
            DEFAULT_OPENLINEAGE_WAP_CONTRACTS_TABLE,
            &lin_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora = QuicWebTransportLineageAndGnssSqlCatalog::select_degraded_raim_epochs_query(
            SqlDialect::Oracle,
            DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE,
            "CACERES-RTK-MSM7",
            1_500,
        )
        .expect("oracle select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_quic_lineage_gnss_fields() {
        assert!(
            QuicWebTransportLineageAndGnssSqlCatalog::create_quic_webtransport_sessions_ddl(
                SqlDialect::Postgres,
                "linda_quic; DROP TABLE users;--"
            )
            .is_err()
        );
        assert!(
            QuicWebTransportLineageAndGnssSqlCatalog::select_degraded_raim_epochs_query(
                SqlDialect::Sqlite,
                DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE,
                "   ",
                1_500,
            )
            .is_err()
        );
    }
}
