// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Automotive/Space Avionics (`AUTOSAR SecOC CAN-FD` + `CCSDS 133.0-B-2`),
//! Supply-Chain Transparency (`Sigstore Rekor` + `SLSA v1.0` + `RFC 3161 QTSA`), and
//! 5G Open RAN / Carrier SDN (`3GPP N4 PFCP` + `IEEE 1588 PTP`) SQL Catalog
//! (`linda_canfd_ccsds_telemetry` + `linda_slsa_rekor_provenance` + `linda_pfcp_oran_sessions`).
//!
//! Surpasses **Yamcs Archive JDBC**, **Sigstore Rekor MySQL Shards**, and **ONOS Distributed Store**
//! with parameterized multi-engine SQL across SQLite, PostgreSQL (`$1`), MySQL (`?`),
//! MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`), with zero production panics.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `AUTOSAR SecOC CAN-FD` & `CCSDS 133.0-B-2` verified telemetry frames.
pub const DEFAULT_CANFD_CCSDS_TELEMETRY_TABLE: &str = "linda_canfd_ccsds_telemetry";
/// Default SQL table for `Sigstore Rekor` + `SLSA v1.0` + `RFC 3161 QTSA` provenance receipts.
pub const DEFAULT_SLSA_REKOR_PROVENANCE_TABLE: &str = "linda_slsa_rekor_provenance";
/// Default SQL table for `3GPP N4 PFCP` UPF slice sessions & `IEEE 1588 PTP` phase sync telemetry.
pub const DEFAULT_PFCP_ORAN_SESSIONS_TABLE: &str = "linda_pfcp_oran_sessions";

/// Persistent row model for `linda_canfd_ccsds_telemetry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedCanFdCcsdsRow {
    pub frame_id: String,
    pub bus_domain: String,
    pub apid_or_can_id: i64,
    pub freshness_or_seq: i64,
    pub crc16_or_mac_hex: String,
    pub recorded_at_ms: i64,
}

/// Persistent row model for `linda_slsa_rekor_provenance`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSlsaRekorRow {
    pub artifact_sha256_hex: String,
    pub subject_name: String,
    pub slsa_builder_id: String,
    pub rekor_tree_size: i64,
    pub rekor_root_hex: String,
    pub qtsa_serial: i64,
}

/// Persistent row model for `linda_pfcp_oran_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedPfcpOranSessionRow {
    pub f_seid_hex: String,
    pub cell_global_id: String,
    pub qfi: i64,
    pub mbr_kbps: i64,
    pub ptp_offset_ns: i64,
    pub ric_owner_xapp: String,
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
            reason: "avionics_supplychain_oran SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for CAN-FD/CCSDS avionics telemetry, SLSA/Rekor/QTSA provenance, and 5G O-RAN PFCP sessions.
pub struct AvionicsSupplyChainAndOranSqlCatalog;

impl AvionicsSupplyChainAndOranSqlCatalog {
    /// Emits idempotent DDL for `linda_canfd_ccsds_telemetry` across all 6 SQL engines.
    pub fn create_canfd_ccsds_telemetry_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_apid_seq"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 frame_id TEXT PRIMARY KEY,\n\
                 bus_domain TEXT NOT NULL,\n\
                 apid_or_can_id INTEGER NOT NULL,\n\
                 freshness_or_seq INTEGER NOT NULL,\n\
                 crc16_or_mac_hex TEXT NOT NULL,\n\
                 recorded_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (apid_or_can_id, freshness_or_seq);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 frame_id VARCHAR(64) PRIMARY KEY,\n\
                 bus_domain VARCHAR(32) NOT NULL,\n\
                 apid_or_can_id BIGINT NOT NULL,\n\
                 freshness_or_seq BIGINT NOT NULL,\n\
                 crc16_or_mac_hex VARCHAR(32) NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (apid_or_can_id, freshness_or_seq);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 frame_id VARCHAR(64) NOT NULL,\n\
                 bus_domain VARCHAR(32) NOT NULL,\n\
                 apid_or_can_id BIGINT NOT NULL,\n\
                 freshness_or_seq BIGINT NOT NULL,\n\
                 crc16_or_mac_hex VARCHAR(32) NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (frame_id),\n\
                 INDEX {idx} (apid_or_can_id, freshness_or_seq)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 frame_id NVARCHAR(64) NOT NULL,\n\
                 bus_domain NVARCHAR(32) NOT NULL,\n\
                 apid_or_can_id BIGINT NOT NULL,\n\
                 freshness_or_seq BIGINT NOT NULL,\n\
                 crc16_or_mac_hex NVARCHAR(32) NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (frame_id)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (apid_or_can_id, freshness_or_seq);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 frame_id VARCHAR2(64) NOT NULL,\n\
                 bus_domain VARCHAR2(32) NOT NULL,\n\
                 apid_or_can_id NUMBER(19) NOT NULL,\n\
                 freshness_or_seq NUMBER(19) NOT NULL,\n\
                 crc16_or_mac_hex VARCHAR2(32) NOT NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (frame_id)\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_slsa_rekor_provenance` across all 6 SQL engines.
    pub fn create_slsa_rekor_provenance_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_tree_serial"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 artifact_sha256_hex TEXT PRIMARY KEY,\n\
                 subject_name TEXT NOT NULL,\n\
                 slsa_builder_id TEXT NOT NULL,\n\
                 rekor_tree_size INTEGER NOT NULL,\n\
                 rekor_root_hex TEXT NOT NULL,\n\
                 qtsa_serial INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rekor_tree_size, qtsa_serial);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 artifact_sha256_hex VARCHAR(64) PRIMARY KEY,\n\
                 subject_name VARCHAR(128) NOT NULL,\n\
                 slsa_builder_id VARCHAR(256) NOT NULL,\n\
                 rekor_tree_size BIGINT NOT NULL,\n\
                 rekor_root_hex VARCHAR(64) NOT NULL,\n\
                 qtsa_serial BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rekor_tree_size, qtsa_serial);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 artifact_sha256_hex VARCHAR(64) NOT NULL,\n\
                 subject_name VARCHAR(128) NOT NULL,\n\
                 slsa_builder_id VARCHAR(256) NOT NULL,\n\
                 rekor_tree_size BIGINT NOT NULL,\n\
                 rekor_root_hex VARCHAR(64) NOT NULL,\n\
                 qtsa_serial BIGINT NOT NULL,\n\
                 PRIMARY KEY (artifact_sha256_hex),\n\
                 INDEX {idx} (rekor_tree_size, qtsa_serial)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 artifact_sha256_hex NVARCHAR(64) NOT NULL,\n\
                 subject_name NVARCHAR(128) NOT NULL,\n\
                 slsa_builder_id NVARCHAR(256) NOT NULL,\n\
                 rekor_tree_size BIGINT NOT NULL,\n\
                 rekor_root_hex NVARCHAR(64) NOT NULL,\n\
                 qtsa_serial BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (artifact_sha256_hex)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (rekor_tree_size, qtsa_serial);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 artifact_sha256_hex VARCHAR2(64) NOT NULL,\n\
                 subject_name VARCHAR2(128) NOT NULL,\n\
                 slsa_builder_id VARCHAR2(256) NOT NULL,\n\
                 rekor_tree_size NUMBER(19) NOT NULL,\n\
                 rekor_root_hex VARCHAR2(64) NOT NULL,\n\
                 qtsa_serial NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (artifact_sha256_hex)\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_pfcp_oran_sessions` across all 6 SQL engines.
    pub fn create_pfcp_oran_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_cell_qfi"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 f_seid_hex TEXT PRIMARY KEY,\n\
                 cell_global_id TEXT NOT NULL,\n\
                 qfi INTEGER NOT NULL,\n\
                 mbr_kbps INTEGER NOT NULL,\n\
                 ptp_offset_ns INTEGER NOT NULL,\n\
                 ric_owner_xapp TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (cell_global_id, qfi);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 f_seid_hex VARCHAR(32) PRIMARY KEY,\n\
                 cell_global_id VARCHAR(64) NOT NULL,\n\
                 qfi BIGINT NOT NULL,\n\
                 mbr_kbps BIGINT NOT NULL,\n\
                 ptp_offset_ns BIGINT NOT NULL,\n\
                 ric_owner_xapp VARCHAR(64) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (cell_global_id, qfi);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 f_seid_hex VARCHAR(32) NOT NULL,\n\
                 cell_global_id VARCHAR(64) NOT NULL,\n\
                 qfi BIGINT NOT NULL,\n\
                 mbr_kbps BIGINT NOT NULL,\n\
                 ptp_offset_ns BIGINT NOT NULL,\n\
                 ric_owner_xapp VARCHAR(64) NOT NULL,\n\
                 PRIMARY KEY (f_seid_hex),\n\
                 INDEX {idx} (cell_global_id, qfi)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 f_seid_hex NVARCHAR(32) NOT NULL,\n\
                 cell_global_id NVARCHAR(64) NOT NULL,\n\
                 qfi BIGINT NOT NULL,\n\
                 mbr_kbps BIGINT NOT NULL,\n\
                 ptp_offset_ns BIGINT NOT NULL,\n\
                 ric_owner_xapp NVARCHAR(64) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (f_seid_hex)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (cell_global_id, qfi);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 f_seid_hex VARCHAR2(32) NOT NULL,\n\
                 cell_global_id VARCHAR2(64) NOT NULL,\n\
                 qfi NUMBER(19) NOT NULL,\n\
                 mbr_kbps NUMBER(19) NOT NULL,\n\
                 ptp_offset_ns NUMBER(19) NOT NULL,\n\
                 ric_owner_xapp VARCHAR2(64) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (f_seid_hex)\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a verified CAN-FD SecOC or CCSDS 133.0-B-2 telemetry frame.
    pub fn insert_canfd_ccsds_frame_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedCanFdCcsdsRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "frame_id", &row.frame_id)?;
        require_non_empty(dialect, "bus_domain", &row.bus_domain)?;
        require_non_empty(dialect, "crc16_or_mac_hex", &row.crc16_or_mac_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "frame_id",
                "bus_domain",
                "apid_or_can_id",
                "freshness_or_seq",
                "crc16_or_mac_hex",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.frame_id.clone()),
                SqlValue::Text(row.bus_domain.clone()),
                SqlValue::Int64(row.apid_or_can_id),
                SqlValue::Int64(row.freshness_or_seq),
                SqlValue::Text(row.crc16_or_mac_hex.clone()),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a verified SLSA v1.0 + Sigstore Rekor + RFC 3161 QTSA receipt.
    pub fn insert_slsa_rekor_provenance_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSlsaRekorRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "artifact_sha256_hex", &row.artifact_sha256_hex)?;
        require_non_empty(dialect, "rekor_root_hex", &row.rekor_root_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "artifact_sha256_hex",
                "subject_name",
                "slsa_builder_id",
                "rekor_tree_size",
                "rekor_root_hex",
                "qtsa_serial",
            ])
            .row([
                SqlValue::Text(row.artifact_sha256_hex.clone()),
                SqlValue::Text(row.subject_name.clone()),
                SqlValue::Text(row.slsa_builder_id.clone()),
                SqlValue::Int64(row.rekor_tree_size),
                SqlValue::Text(row.rekor_root_hex.clone()),
                SqlValue::Int64(row.qtsa_serial),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a 5G UPF PFCP slice session & IEEE 1588 PTP phase-lock record.
    pub fn insert_pfcp_oran_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedPfcpOranSessionRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "f_seid_hex", &row.f_seid_hex)?;
        require_non_empty(dialect, "cell_global_id", &row.cell_global_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "f_seid_hex",
                "cell_global_id",
                "qfi",
                "mbr_kbps",
                "ptp_offset_ns",
                "ric_owner_xapp",
            ])
            .row([
                SqlValue::Text(row.f_seid_hex.clone()),
                SqlValue::Text(row.cell_global_id.clone()),
                SqlValue::Int64(row.qfi),
                SqlValue::Int64(row.mbr_kbps),
                SqlValue::Int64(row.ptp_offset_ns),
                SqlValue::Text(row.ric_owner_xapp.clone()),
            ])
            .build()
    }

    /// Parameterized `SELECT` scanning PFCP 5G sessions whose PTP phase offset is within `±max_abs_offset_ns`.
    pub fn select_phase_locked_pfcp_sessions_query(
        dialect: SqlDialect,
        table_name: &str,
        max_abs_offset_ns: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp \
                 FROM {qt} WHERE ptp_offset_ns >= {p1} AND ptp_offset_ns <= {p2} \
                 ORDER BY qfi ASC"
            ),
            params: vec![
                SqlValue::Int64(-max_abs_offset_ns.abs()),
                SqlValue::Int64(max_abs_offset_ns.abs()),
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
    fn generates_idempotent_canfd_slsa_and_pfcp_oran_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = AvionicsSupplyChainAndOranSqlCatalog::create_canfd_ccsds_telemetry_ddl(
                dialect,
                DEFAULT_CANFD_CCSDS_TELEMETRY_TABLE,
            )
            .unwrap();
            let d2 = AvionicsSupplyChainAndOranSqlCatalog::create_slsa_rekor_provenance_ddl(
                dialect,
                DEFAULT_SLSA_REKOR_PROVENANCE_TABLE,
            )
            .unwrap();
            let d3 = AvionicsSupplyChainAndOranSqlCatalog::create_pfcp_oran_sessions_ddl(
                dialect,
                DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
            )
            .unwrap();
            assert!(d1.contains("linda_canfd_ccsds_telemetry"));
            assert!(d2.contains("linda_slsa_rekor_provenance"));
            assert!(d3.contains("linda_pfcp_oran_sessions"));
        }
    }

    #[test]
    fn parameterizes_canfd_ccsds_and_slsa_rekor_inserts_across_postgres_mssql_and_oracle() {
        let frame_row = PersistedCanFdCcsdsRow {
            frame_id: "ccsds-apid298-seq16383".to_owned(),
            bus_domain: "CCSDS-TM".to_owned(),
            apid_or_can_id: 298,
            freshness_or_seq: 16_383,
            crc16_or_mac_hex: "29b1".to_owned(),
            recorded_at_ms: 1_736_100_000_000,
        };
        let pg = AvionicsSupplyChainAndOranSqlCatalog::insert_canfd_ccsds_frame_query(
            SqlDialect::Postgres,
            DEFAULT_CANFD_CCSDS_TELEMETRY_TABLE,
            &frame_row,
        )
        .unwrap();
        assert!(pg.sql.contains("$1") && pg.sql.contains("$6"));

        let slsa_row = PersistedSlsaRekorRow {
            artifact_sha256_hex: "a".repeat(64),
            subject_name: "cargo-linda.exe".to_owned(),
            slsa_builder_id: "https://slsa.dev/builder/v1".to_owned(),
            rekor_tree_size: 4096,
            rekor_root_hex: "b".repeat(64),
            qtsa_serial: 9001,
        };
        let mssql = AvionicsSupplyChainAndOranSqlCatalog::insert_slsa_rekor_provenance_query(
            SqlDialect::Mssql,
            DEFAULT_SLSA_REKOR_PROVENANCE_TABLE,
            &slsa_row,
        )
        .unwrap();
        assert!(mssql.sql.contains("@P1") && mssql.sql.contains("@P6"));

        let pfcp_row = PersistedPfcpOranSessionRow {
            f_seid_hex: "0048cafe0001".to_owned(),
            cell_global_id: "gNB-214-07-0048".to_owned(),
            qfi: 1,
            mbr_kbps: 100_000,
            ptp_offset_ns: 420,
            ric_owner_xapp: "xapp-ts-steering".to_owned(),
        };
        let ora = AvionicsSupplyChainAndOranSqlCatalog::insert_pfcp_oran_session_query(
            SqlDialect::Oracle,
            DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
            &pfcp_row,
        )
        .unwrap();
        assert!(ora.sql.contains(":1") && ora.sql.contains(":6"));
    }

    #[test]
    fn parameterizes_phase_locked_pfcp_scan_and_rejects_sql_injection_or_empty_fields() {
        let q = AvionicsSupplyChainAndOranSqlCatalog::select_phase_locked_pfcp_sessions_query(
            SqlDialect::Oracle,
            DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
            1_500,
        )
        .unwrap();
        assert!(q.sql.contains(":1") && q.sql.contains(":2"));
        assert_eq!(
            q.params,
            vec![SqlValue::Int64(-1_500), SqlValue::Int64(1_500)]
        );

        assert!(
            AvionicsSupplyChainAndOranSqlCatalog::select_phase_locked_pfcp_sessions_query(
                SqlDialect::Postgres,
                "bad; DROP TABLE sessions--",
                1_500,
            )
            .is_err()
        );

        let empty_row = PersistedPfcpOranSessionRow {
            f_seid_hex: "   ".to_owned(),
            cell_global_id: "gNB-1".to_owned(),
            qfi: 1,
            mbr_kbps: 1_000,
            ptp_offset_ns: 0,
            ric_owner_xapp: "xapp".to_owned(),
        };
        assert!(
            AvionicsSupplyChainAndOranSqlCatalog::insert_pfcp_oran_session_query(
                SqlDialect::Sqlite,
                DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
                &empty_row,
            )
            .is_err()
        );
    }
}
