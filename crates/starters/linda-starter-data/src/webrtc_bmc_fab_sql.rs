// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Carrier WebRTC (`ICE` / `STUN` / `TURN` / `SRTP` / `DCEP`), Hyperscale Bare-Metal BMC
//! (`DMTF Redfish` / `SPDM v1.2` / Liquid-Cooling `CDU` `PUE`), and 300mm Semiconductor Fab
//! (`SEMI E37 HSMS` / `SEMI E30 GEM` / `SEMI E142` Wafer Yield + Western Electric `SPC`) SQL Catalog
//! (`linda_webrtc_ice_turn_sessions`, `linda_redfish_spdm_cdu_telemetry`, and
//! `linda_secs_gem_wafer_spc_lots`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for Carrier WebRTC ICE/TURN/SRTP/DCEP media & data-channel sessions.
pub const DEFAULT_WEBRTC_ICE_TURN_SESSIONS_TABLE: &str = "linda_webrtc_ice_turn_sessions";
/// Default SQL table for DMTF Redfish, SPDM v1.2 silicon attestation & Liquid-Cooling CDU PUE telemetry.
pub const DEFAULT_REDFISH_SPDM_CDU_TELEMETRY_TABLE: &str = "linda_redfish_spdm_cdu_telemetry";
/// Default SQL table for SEMI E37 HSMS / E30 GEM wafer lots & Western Electric SPC lithography metrics.
pub const DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE: &str = "linda_secs_gem_wafer_spc_lots";

/// Persistent row model for `linda_webrtc_ice_turn_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedWebRtcIceTurnRow {
    pub session_id: String,
    pub ice_ufrag: String,
    pub nominated_pair_kind: String,
    pub pair_priority_i64: i64,
    pub srtp_roc: i64,
    pub dcep_channel_label: String,
}

/// Persistent row model for `linda_redfish_spdm_cdu_telemetry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedRedfishSpdmCduRow {
    pub telemetry_id: String,
    pub bmc_system_id: String,
    pub spdm_verdict: String,
    pub ipmi_cipher_suite: i64,
    pub supply_coolant_decideg_c: i64,
    pub pue_milli: i64,
}

/// Persistent row model for `linda_secs_gem_wafer_spc_lots`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSecsGemWaferSpcRow {
    pub lot_id: String,
    pub chamber_id: String,
    pub gem_recipe_id: String,
    pub wafer_yield_bps: i64,
    pub cd_sample_pm: i64,
    pub spc_status: String,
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
            reason: "webrtc_bmc_fab SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog (#55) for WebRTC ICE/TURN sessions, Redfish/SPDM/CDU telemetry, and SECS/GEM/SPC wafer lots.
pub struct WebRtcRedfishBmcAndSecsGemFabSqlCatalog;

impl WebRtcRedfishBmcAndSecsGemFabSqlCatalog {
    /// Emits idempotent DDL for `linda_webrtc_ice_turn_sessions` across all 6 SQL engines.
    pub fn create_webrtc_ice_turn_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_ufrag_kind"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id TEXT PRIMARY KEY,\n\
                 ice_ufrag TEXT NOT NULL,\n\
                 nominated_pair_kind TEXT NOT NULL,\n\
                 pair_priority_i64 INTEGER NOT NULL,\n\
                 srtp_roc INTEGER NOT NULL,\n\
                 dcep_channel_label TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (ice_ufrag, nominated_pair_kind);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 ice_ufrag VARCHAR(64) NOT NULL,\n\
                 nominated_pair_kind VARCHAR(24) NOT NULL,\n\
                 pair_priority_i64 BIGINT NOT NULL,\n\
                 srtp_roc BIGINT NOT NULL,\n\
                 dcep_channel_label VARCHAR(64) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (ice_ufrag, nominated_pair_kind);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 ice_ufrag VARCHAR(64) NOT NULL,\n\
                 nominated_pair_kind VARCHAR(24) NOT NULL,\n\
                 pair_priority_i64 BIGINT NOT NULL,\n\
                 srtp_roc BIGINT NOT NULL,\n\
                 dcep_channel_label VARCHAR(64) NOT NULL,\n\
                 INDEX {idx} (ice_ufrag, nominated_pair_kind)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 session_id NVARCHAR(96) PRIMARY KEY,\n\
                 ice_ufrag NVARCHAR(64) NOT NULL,\n\
                 nominated_pair_kind NVARCHAR(24) NOT NULL,\n\
                 pair_priority_i64 BIGINT NOT NULL,\n\
                 srtp_roc BIGINT NOT NULL,\n\
                 dcep_channel_label NVARCHAR(64) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 session_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 ice_ufrag VARCHAR2(64 CHAR) NOT NULL,\n\
                 nominated_pair_kind VARCHAR2(24 CHAR) NOT NULL,\n\
                 pair_priority_i64 NUMBER(19) NOT NULL,\n\
                 srtp_roc NUMBER(19) NOT NULL,\n\
                 dcep_channel_label VARCHAR2(64 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_redfish_spdm_cdu_telemetry` across all 6 SQL engines.
    pub fn create_redfish_spdm_cdu_telemetry_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_bmc_pue"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 telemetry_id TEXT PRIMARY KEY,\n\
                 bmc_system_id TEXT NOT NULL,\n\
                 spdm_verdict TEXT NOT NULL,\n\
                 ipmi_cipher_suite INTEGER NOT NULL,\n\
                 supply_coolant_decideg_c INTEGER NOT NULL,\n\
                 pue_milli INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (bmc_system_id, pue_milli);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 telemetry_id VARCHAR(96) PRIMARY KEY,\n\
                 bmc_system_id VARCHAR(96) NOT NULL,\n\
                 spdm_verdict VARCHAR(48) NOT NULL,\n\
                 ipmi_cipher_suite BIGINT NOT NULL,\n\
                 supply_coolant_decideg_c BIGINT NOT NULL,\n\
                 pue_milli BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (bmc_system_id, pue_milli);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 telemetry_id VARCHAR(96) PRIMARY KEY,\n\
                 bmc_system_id VARCHAR(96) NOT NULL,\n\
                 spdm_verdict VARCHAR(48) NOT NULL,\n\
                 ipmi_cipher_suite BIGINT NOT NULL,\n\
                 supply_coolant_decideg_c BIGINT NOT NULL,\n\
                 pue_milli BIGINT NOT NULL,\n\
                 INDEX {idx} (bmc_system_id, pue_milli)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 telemetry_id NVARCHAR(96) PRIMARY KEY,\n\
                 bmc_system_id NVARCHAR(96) NOT NULL,\n\
                 spdm_verdict NVARCHAR(48) NOT NULL,\n\
                 ipmi_cipher_suite BIGINT NOT NULL,\n\
                 supply_coolant_decideg_c BIGINT NOT NULL,\n\
                 pue_milli BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 telemetry_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 bmc_system_id VARCHAR2(96 CHAR) NOT NULL,\n\
                 spdm_verdict VARCHAR2(48 CHAR) NOT NULL,\n\
                 ipmi_cipher_suite NUMBER(19) NOT NULL,\n\
                 supply_coolant_decideg_c NUMBER(19) NOT NULL,\n\
                 pue_milli NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_secs_gem_wafer_spc_lots` across all 6 SQL engines.
    pub fn create_secs_gem_wafer_spc_lots_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_chamber_spc"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 lot_id TEXT PRIMARY KEY,\n\
                 chamber_id TEXT NOT NULL,\n\
                 gem_recipe_id TEXT NOT NULL,\n\
                 wafer_yield_bps INTEGER NOT NULL,\n\
                 cd_sample_pm INTEGER NOT NULL,\n\
                 spc_status TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (chamber_id, spc_status);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 lot_id VARCHAR(96) PRIMARY KEY,\n\
                 chamber_id VARCHAR(64) NOT NULL,\n\
                 gem_recipe_id VARCHAR(96) NOT NULL,\n\
                 wafer_yield_bps BIGINT NOT NULL,\n\
                 cd_sample_pm BIGINT NOT NULL,\n\
                 spc_status VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (chamber_id, spc_status);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 lot_id VARCHAR(96) PRIMARY KEY,\n\
                 chamber_id VARCHAR(64) NOT NULL,\n\
                 gem_recipe_id VARCHAR(96) NOT NULL,\n\
                 wafer_yield_bps BIGINT NOT NULL,\n\
                 cd_sample_pm BIGINT NOT NULL,\n\
                 spc_status VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (chamber_id, spc_status)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 lot_id NVARCHAR(96) PRIMARY KEY,\n\
                 chamber_id NVARCHAR(64) NOT NULL,\n\
                 gem_recipe_id NVARCHAR(96) NOT NULL,\n\
                 wafer_yield_bps BIGINT NOT NULL,\n\
                 cd_sample_pm BIGINT NOT NULL,\n\
                 spc_status NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 lot_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 chamber_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 gem_recipe_id VARCHAR2(96 CHAR) NOT NULL,\n\
                 wafer_yield_bps NUMBER(19) NOT NULL,\n\
                 cd_sample_pm NUMBER(19) NOT NULL,\n\
                 spc_status VARCHAR2(48 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a Carrier WebRTC ICE/TURN/SRTP/DCEP session row.
    pub fn insert_webrtc_ice_turn_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedWebRtcIceTurnRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_id", &row.session_id)?;
        require_non_empty(dialect, "ice_ufrag", &row.ice_ufrag)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "session_id",
                "ice_ufrag",
                "nominated_pair_kind",
                "pair_priority_i64",
                "srtp_roc",
                "dcep_channel_label",
            ])
            .row([
                SqlValue::Text(row.session_id.clone()),
                SqlValue::Text(row.ice_ufrag.clone()),
                SqlValue::Text(row.nominated_pair_kind.clone()),
                SqlValue::Int64(row.pair_priority_i64),
                SqlValue::Int64(row.srtp_roc),
                SqlValue::Text(row.dcep_channel_label.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a DMTF Redfish, SPDM v1.2 & Liquid-Cooling CDU PUE telemetry row.
    pub fn insert_redfish_spdm_cdu_telemetry_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedRedfishSpdmCduRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "telemetry_id", &row.telemetry_id)?;
        require_non_empty(dialect, "bmc_system_id", &row.bmc_system_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "telemetry_id",
                "bmc_system_id",
                "spdm_verdict",
                "ipmi_cipher_suite",
                "supply_coolant_decideg_c",
                "pue_milli",
            ])
            .row([
                SqlValue::Text(row.telemetry_id.clone()),
                SqlValue::Text(row.bmc_system_id.clone()),
                SqlValue::Text(row.spdm_verdict.clone()),
                SqlValue::Int64(row.ipmi_cipher_suite),
                SqlValue::Int64(row.supply_coolant_decideg_c),
                SqlValue::Int64(row.pue_milli),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a SEMI E37 HSMS / E30 GEM wafer lot & SPC critical-dimension row.
    pub fn insert_secs_gem_wafer_spc_lot_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSecsGemWaferSpcRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "lot_id", &row.lot_id)?;
        require_non_empty(dialect, "chamber_id", &row.chamber_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "lot_id",
                "chamber_id",
                "gem_recipe_id",
                "wafer_yield_bps",
                "cd_sample_pm",
                "spc_status",
            ])
            .row([
                SqlValue::Text(row.lot_id.clone()),
                SqlValue::Text(row.chamber_id.clone()),
                SqlValue::Text(row.gem_recipe_id.clone()),
                SqlValue::Int64(row.wafer_yield_bps),
                SqlValue::Int64(row.cd_sample_pm),
                SqlValue::Text(row.spc_status.clone()),
            ])
            .build()
    }

    /// Parameterized query selecting wafer lots on `chamber_id` whose yield fell below `min_yield_bps`.
    pub fn select_low_yield_wafer_lots_query(
        dialect: SqlDialect,
        table_name: &str,
        chamber_id: &str,
        min_yield_bps: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "chamber_id", chamber_id)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT lot_id, chamber_id, gem_recipe_id, wafer_yield_bps, cd_sample_pm, spc_status \
                 FROM {qt} WHERE chamber_id = {p1} AND wafer_yield_bps < {p2} \
                 ORDER BY wafer_yield_bps ASC"
            ),
            params: vec![
                SqlValue::Text(chamber_id.to_owned()),
                SqlValue::Int64(min_yield_bps),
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
    fn generates_idempotent_webrtc_redfish_spdm_and_secs_gem_spc_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = WebRtcRedfishBmcAndSecsGemFabSqlCatalog::create_webrtc_ice_turn_sessions_ddl(
                dialect,
                DEFAULT_WEBRTC_ICE_TURN_SESSIONS_TABLE,
            )
            .expect("d1");
            let d2 =
                WebRtcRedfishBmcAndSecsGemFabSqlCatalog::create_redfish_spdm_cdu_telemetry_ddl(
                    dialect,
                    DEFAULT_REDFISH_SPDM_CDU_TELEMETRY_TABLE,
                )
                .expect("d2");
            let d3 = WebRtcRedfishBmcAndSecsGemFabSqlCatalog::create_secs_gem_wafer_spc_lots_ddl(
                dialect,
                DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("dcep_channel_label") && d2.contains("pue_milli"));
            assert!(d3.contains("wafer_yield_bps"));
        }
    }

    #[test]
    fn parameterizes_webrtc_redfish_and_secs_gem_queries_across_postgres_mssql_and_oracle() {
        let rtc_row = PersistedWebRtcIceTurnRow {
            session_id: "rtc-sess-2026-0057".to_owned(),
            ice_ufrag: "lindaUfrag57".to_owned(),
            nominated_pair_kind: "ServerReflexive".to_owned(),
            pair_priority_i64: 7_205_759_403_792_793,
            srtp_roc: 1,
            dcep_channel_label: "fab-euv-telemetry".to_owned(),
        };
        let q_pg = WebRtcRedfishBmcAndSecsGemFabSqlCatalog::insert_webrtc_ice_turn_session_query(
            SqlDialect::Postgres,
            DEFAULT_WEBRTC_ICE_TURN_SESSIONS_TABLE,
            &rtc_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let bmc_row = PersistedRedfishSpdmCduRow {
            telemetry_id: "bmc-tel-57-0001".to_owned(),
            bmc_system_id: "hgx-b200-blade-57".to_owned(),
            spdm_verdict: "SPDM_V12_SHA384_ATTESTED".to_owned(),
            ipmi_cipher_suite: 17,
            supply_coolant_decideg_c: 280,
            pue_milli: 1_080,
        };
        let q_ms =
            WebRtcRedfishBmcAndSecsGemFabSqlCatalog::insert_redfish_spdm_cdu_telemetry_query(
                SqlDialect::Mssql,
                DEFAULT_REDFISH_SPDM_CDU_TELEMETRY_TABLE,
                &bmc_row,
            )
            .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora = WebRtcRedfishBmcAndSecsGemFabSqlCatalog::select_low_yield_wafer_lots_query(
            SqlDialect::Oracle,
            DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE,
            "EUV-CHAMBER-A2",
            9_200,
        )
        .expect("oracle select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_webrtc_bmc_fab_fields() {
        assert!(
            WebRtcRedfishBmcAndSecsGemFabSqlCatalog::create_webrtc_ice_turn_sessions_ddl(
                SqlDialect::Postgres,
                "linda_rtc; DROP TABLE users;--"
            )
            .is_err()
        );
        assert!(
            WebRtcRedfishBmcAndSecsGemFabSqlCatalog::select_low_yield_wafer_lots_query(
                SqlDialect::Sqlite,
                DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE,
                "   ",
                9_000,
            )
            .is_err()
        );
    }
}
