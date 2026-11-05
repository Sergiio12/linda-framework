// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine High-Speed Rail ERTMS/ETCS & CBTC Vital Interlocking (`UNISIG SUBSET-026/036/037` /
//! `IEEE 1474.1`), Fault-Tolerant Quantum QEC, QKD & OpenQASM 3.0 (`Surface Code` / `ETSI GS QKD 014`
//! `BB84`), and Subsea & Core Optical Transport (`ITU-T G.709 OTN` / `G.694.1 Flex-Grid DWDM` /
//! `G.8264 SyncE`) SQL Catalog (`linda_rail_etcs_cbtc_ma_events`,
//! `linda_quantum_qkd_qec_sessions`, and `linda_optical_otn_dwdm_channels`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for ERTMS/ETCS Level 2/3 & CBTC Movement Authority / ATP events.
pub const DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE: &str = "linda_rail_etcs_cbtc_ma_events";
/// Default SQL table for Quantum Surface-Code QEC & ETSI QKD 014 BB84 key-distillation sessions.
pub const DEFAULT_QUANTUM_QKD_QEC_SESSIONS_TABLE: &str = "linda_quantum_qkd_qec_sessions";
/// Default SQL table for ITU-T G.709 OTU4, G.694.1 Flex-Grid DWDM & SyncE optical channels.
pub const DEFAULT_OPTICAL_OTN_DWDM_CHANNELS_TABLE: &str = "linda_optical_otn_dwdm_channels";

/// Persistent row model for `linda_rail_etcs_cbtc_ma_events`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedRailEtcsCbtcRow {
    pub event_id: String,
    pub rbc_corridor_id: String,
    pub nid_bg_balise: i64,
    pub euroradio_seq: i64,
    pub eoa_margin_mm: i64,
    pub atp_verdict: String,
}

/// Persistent row model for `linda_quantum_qkd_qec_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedQuantumQkdQecRow {
    pub session_id: String,
    pub kme_link_id: String,
    pub surface_code_distance: i64,
    pub qber_bps: i64,
    pub distillable_secret_bits: i64,
    pub t2_slack_ns: i64,
}

/// Persistent row model for `linda_optical_otn_dwdm_channels`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedOpticalOtnDwdmRow {
    pub channel_id: String,
    pub cable_span_id: String,
    pub central_freq_mhz: i64,
    pub width_ghz_milli: i64,
    pub osnr_margin_cdb: i64,
    pub synce_ssm_ql: i64,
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
            reason: "rail_quantum_otn SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog (#57) for ERTMS/CBTC ATP events, Quantum QKD/QEC sessions, and OTN/DWDM channels.
pub struct RailEtcsQuantumQkdAndOpticalOtnSqlCatalog;

impl RailEtcsQuantumQkdAndOpticalOtnSqlCatalog {
    /// Emits idempotent DDL for `linda_rail_etcs_cbtc_ma_events` across all 6 SQL engines.
    pub fn create_rail_etcs_cbtc_ma_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_corridor_margin"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 rbc_corridor_id TEXT NOT NULL,\n\
                 nid_bg_balise INTEGER NOT NULL,\n\
                 euroradio_seq INTEGER NOT NULL,\n\
                 eoa_margin_mm INTEGER NOT NULL,\n\
                 atp_verdict TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rbc_corridor_id, eoa_margin_mm);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 rbc_corridor_id VARCHAR(64) NOT NULL,\n\
                 nid_bg_balise BIGINT NOT NULL,\n\
                 euroradio_seq BIGINT NOT NULL,\n\
                 eoa_margin_mm BIGINT NOT NULL,\n\
                 atp_verdict VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rbc_corridor_id, eoa_margin_mm);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 rbc_corridor_id VARCHAR(64) NOT NULL,\n\
                 nid_bg_balise BIGINT NOT NULL,\n\
                 euroradio_seq BIGINT NOT NULL,\n\
                 eoa_margin_mm BIGINT NOT NULL,\n\
                 atp_verdict VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (rbc_corridor_id, eoa_margin_mm)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(96) PRIMARY KEY,\n\
                 rbc_corridor_id NVARCHAR(64) NOT NULL,\n\
                 nid_bg_balise BIGINT NOT NULL,\n\
                 euroradio_seq BIGINT NOT NULL,\n\
                 eoa_margin_mm BIGINT NOT NULL,\n\
                 atp_verdict NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 rbc_corridor_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 nid_bg_balise NUMBER(10) NOT NULL,\n\
                 euroradio_seq NUMBER(19) NOT NULL,\n\
                 eoa_margin_mm NUMBER(19) NOT NULL,\n\
                 atp_verdict VARCHAR2(48 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_quantum_qkd_qec_sessions` across all 6 SQL engines.
    pub fn create_quantum_qkd_qec_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_kme_qber"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id TEXT PRIMARY KEY,\n\
                 kme_link_id TEXT NOT NULL,\n\
                 surface_code_distance INTEGER NOT NULL,\n\
                 qber_bps INTEGER NOT NULL,\n\
                 distillable_secret_bits INTEGER NOT NULL,\n\
                 t2_slack_ns INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (kme_link_id, qber_bps);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 kme_link_id VARCHAR(64) NOT NULL,\n\
                 surface_code_distance BIGINT NOT NULL,\n\
                 qber_bps BIGINT NOT NULL,\n\
                 distillable_secret_bits BIGINT NOT NULL,\n\
                 t2_slack_ns BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (kme_link_id, qber_bps);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 kme_link_id VARCHAR(64) NOT NULL,\n\
                 surface_code_distance BIGINT NOT NULL,\n\
                 qber_bps BIGINT NOT NULL,\n\
                 distillable_secret_bits BIGINT NOT NULL,\n\
                 t2_slack_ns BIGINT NOT NULL,\n\
                 INDEX {idx} (kme_link_id, qber_bps)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 session_id NVARCHAR(96) PRIMARY KEY,\n\
                 kme_link_id NVARCHAR(64) NOT NULL,\n\
                 surface_code_distance BIGINT NOT NULL,\n\
                 qber_bps BIGINT NOT NULL,\n\
                 distillable_secret_bits BIGINT NOT NULL,\n\
                 t2_slack_ns BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 session_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 kme_link_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 surface_code_distance NUMBER(10) NOT NULL,\n\
                 qber_bps NUMBER(10) NOT NULL,\n\
                 distillable_secret_bits NUMBER(19) NOT NULL,\n\
                 t2_slack_ns NUMBER(19) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_optical_otn_dwdm_channels` across all 6 SQL engines.
    pub fn create_optical_otn_dwdm_channels_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_span_freq"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 channel_id TEXT PRIMARY KEY,\n\
                 cable_span_id TEXT NOT NULL,\n\
                 central_freq_mhz INTEGER NOT NULL,\n\
                 width_ghz_milli INTEGER NOT NULL,\n\
                 osnr_margin_cdb INTEGER NOT NULL,\n\
                 synce_ssm_ql INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (cable_span_id, central_freq_mhz);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 channel_id VARCHAR(96) PRIMARY KEY,\n\
                 cable_span_id VARCHAR(64) NOT NULL,\n\
                 central_freq_mhz BIGINT NOT NULL,\n\
                 width_ghz_milli BIGINT NOT NULL,\n\
                 osnr_margin_cdb BIGINT NOT NULL,\n\
                 synce_ssm_ql BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (cable_span_id, central_freq_mhz);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 channel_id VARCHAR(96) PRIMARY KEY,\n\
                 cable_span_id VARCHAR(64) NOT NULL,\n\
                 central_freq_mhz BIGINT NOT NULL,\n\
                 width_ghz_milli BIGINT NOT NULL,\n\
                 osnr_margin_cdb BIGINT NOT NULL,\n\
                 synce_ssm_ql BIGINT NOT NULL,\n\
                 INDEX {idx} (cable_span_id, central_freq_mhz)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 channel_id NVARCHAR(96) PRIMARY KEY,\n\
                 cable_span_id NVARCHAR(64) NOT NULL,\n\
                 central_freq_mhz BIGINT NOT NULL,\n\
                 width_ghz_milli BIGINT NOT NULL,\n\
                 osnr_margin_cdb BIGINT NOT NULL,\n\
                 synce_ssm_ql BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 channel_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 cable_span_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 central_freq_mhz NUMBER(19) NOT NULL,\n\
                 width_ghz_milli NUMBER(10) NOT NULL,\n\
                 osnr_margin_cdb NUMBER(10) NOT NULL,\n\
                 synce_ssm_ql NUMBER(5) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an ERTMS/ETCS Level 2/3 & CBTC Movement Authority event row.
    pub fn insert_rail_etcs_cbtc_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedRailEtcsCbtcRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "rbc_corridor_id", &row.rbc_corridor_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "rbc_corridor_id",
                "nid_bg_balise",
                "euroradio_seq",
                "eoa_margin_mm",
                "atp_verdict",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.rbc_corridor_id.clone()),
                SqlValue::Int64(row.nid_bg_balise),
                SqlValue::Int64(row.euroradio_seq),
                SqlValue::Int64(row.eoa_margin_mm),
                SqlValue::Text(row.atp_verdict.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a Quantum QKD BB84 & Surface-Code QEC session row.
    pub fn insert_quantum_qkd_qec_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedQuantumQkdQecRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_id", &row.session_id)?;
        require_non_empty(dialect, "kme_link_id", &row.kme_link_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "session_id",
                "kme_link_id",
                "surface_code_distance",
                "qber_bps",
                "distillable_secret_bits",
                "t2_slack_ns",
            ])
            .row([
                SqlValue::Text(row.session_id.clone()),
                SqlValue::Text(row.kme_link_id.clone()),
                SqlValue::Int64(row.surface_code_distance),
                SqlValue::Int64(row.qber_bps),
                SqlValue::Int64(row.distillable_secret_bits),
                SqlValue::Int64(row.t2_slack_ns),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an ITU-T G.709 OTU4 / G.694.1 Flex-Grid DWDM channel row.
    pub fn insert_optical_otn_dwdm_channel_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedOpticalOtnDwdmRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "channel_id", &row.channel_id)?;
        require_non_empty(dialect, "cable_span_id", &row.cable_span_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "channel_id",
                "cable_span_id",
                "central_freq_mhz",
                "width_ghz_milli",
                "osnr_margin_cdb",
                "synce_ssm_ql",
            ])
            .row([
                SqlValue::Text(row.channel_id.clone()),
                SqlValue::Text(row.cable_span_id.clone()),
                SqlValue::Int64(row.central_freq_mhz),
                SqlValue::Int64(row.width_ghz_milli),
                SqlValue::Int64(row.osnr_margin_cdb),
                SqlValue::Int64(row.synce_ssm_ql),
            ])
            .build()
    }

    /// Parameterized query selecting ATP events on `rbc_corridor_id` whose EOA braking margin fell below `max_margin_mm`.
    pub fn select_cbtc_emergency_brake_interventions_query(
        dialect: SqlDialect,
        table_name: &str,
        rbc_corridor_id: &str,
        max_margin_mm: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "rbc_corridor_id", rbc_corridor_id)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict \
                 FROM {qt} WHERE rbc_corridor_id = {p1} AND eoa_margin_mm <= {p2} \
                 ORDER BY euroradio_seq DESC"
            ),
            params: vec![
                SqlValue::Text(rbc_corridor_id.to_owned()),
                SqlValue::Int64(max_margin_mm),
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
    fn generates_idempotent_rail_etcs_quantum_qkd_and_optical_otn_ddl_for_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let d1 =
                RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::create_rail_etcs_cbtc_ma_events_ddl(
                    dialect,
                    DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
                )
                .expect("d1");
            let d2 =
                RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::create_quantum_qkd_qec_sessions_ddl(
                    dialect,
                    DEFAULT_QUANTUM_QKD_QEC_SESSIONS_TABLE,
                )
                .expect("d2");
            let d3 =
                RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::create_optical_otn_dwdm_channels_ddl(
                    dialect,
                    DEFAULT_OPTICAL_OTN_DWDM_CHANNELS_TABLE,
                )
                .expect("d3");
            assert!(d1.contains("eoa_margin_mm") && d2.contains("distillable_secret_bits"));
            assert!(d3.contains("central_freq_mhz"));
        }
    }

    #[test]
    fn parameterizes_rail_quantum_and_optical_queries_across_postgres_mssql_and_oracle() {
        let rail_row = PersistedRailEtcsCbtcRow {
            event_id: "etcs-evt-2026-0059".to_owned(),
            rbc_corridor_id: "LAV-MADRID-CACERES-RBC01".to_owned(),
            nid_bg_balise: 4_091,
            euroradio_seq: 88,
            eoa_margin_mm: -12_400,
            atp_verdict: "EmergencyBrakeIntervention".to_owned(),
        };
        let q_pg = RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::insert_rail_etcs_cbtc_event_query(
            SqlDialect::Postgres,
            DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
            &rail_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let qkd_row = PersistedQuantumQkdQecRow {
            session_id: "qkd-sess-59-0001".to_owned(),
            kme_link_id: "MAD-LIS-QKD-SPAN01".to_owned(),
            surface_code_distance: 9,
            qber_bps: 380,
            distillable_secret_bits: 2_048,
            t2_slack_ns: 95_000,
        };
        let q_ms = RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::insert_quantum_qkd_qec_session_query(
            SqlDialect::Mssql,
            DEFAULT_QUANTUM_QKD_QEC_SESSIONS_TABLE,
            &qkd_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora =
            RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::select_cbtc_emergency_brake_interventions_query(
                SqlDialect::Oracle,
                DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
                "LAV-MADRID-CACERES-RBC01",
                0,
            )
            .expect("oracle select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_rail_quantum_otn_fields() {
        assert!(
            RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::create_rail_etcs_cbtc_ma_events_ddl(
                SqlDialect::Postgres,
                "linda_rail; DROP TABLE interlocking;--"
            )
            .is_err()
        );
        assert!(
            RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::select_cbtc_emergency_brake_interventions_query(
                SqlDialect::Sqlite,
                DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
                "   ",
                0,
            )
            .is_err()
        );
    }
}
