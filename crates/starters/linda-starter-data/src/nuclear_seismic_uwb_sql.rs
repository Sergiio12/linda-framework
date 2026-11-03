// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Nuclear Instrumentation & Particle Accelerator Control (`IEC 61513` `2oo4` RPS Voter /
//! `EPICS v7 pvAccess` / `ICRP 103` Dosimetry), Earthquake Early Warning, Bridge SHM & DART Tsunami
//! (`Allen STA/LTA` / `Eurocode 8 PGA` / `NOAA DART BPR`), and LPWAN, FiRa UWB & Smartcard APDU
//! (`LoRaWAN TS001` / `IEEE 802.15.4z STS` / `ISO 7816-4`) SQL Catalog #58
//! (`linda_nuclear_rps_epics_dosimetry`, `linda_seismic_shms_dart_events`, and
//! `linda_lorawan_uwb_apdu_sessions`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for IEC 61513 RPS 2oo4 trips, EPICS pvAccess interlocks & ICRP 103 dosimetry.
pub const DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE: &str = "linda_nuclear_rps_epics_dosimetry";
/// Default SQL table for Eurocode 8 Seismic EEW, Bridge SHM eigenfrequencies & NOAA DART BPR events.
pub const DEFAULT_SEISMIC_SHMS_DART_EVENTS_TABLE: &str = "linda_seismic_shms_dart_events";
/// Default SQL table for LoRaWAN TS001 uplinks, FiRa UWB STS ToF ranging & ISO 7816-4 APDU sessions.
pub const DEFAULT_LORAWAN_UWB_APDU_SESSIONS_TABLE: &str = "linda_lorawan_uwb_apdu_sessions";

/// Persistent row model for `linda_nuclear_rps_epics_dosimetry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedNuclearRpsDosimetryRow {
    pub event_id: String,
    pub reactor_unit_id: String,
    pub tripped_divisions: i64,
    pub peak_flux_deci_pct: i64,
    pub cumulative_dose_usv: i64,
    pub rps_verdict: String,
}

/// Persistent row model for `linda_seismic_shms_dart_events`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSeismicShmsDartRow {
    pub event_id: String,
    pub station_or_span_id: String,
    pub sta_lta_centi_ratio: i64,
    pub pga_milli_g: i64,
    pub stiffness_loss_bps: i64,
    pub dart_tsunami_confirmed: i64,
}

/// Persistent row model for `linda_lorawan_uwb_apdu_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedLorawanUwbApduRow {
    pub session_id: String,
    pub dev_or_reader_id: String,
    pub lorawan_fcnt_up: i64,
    pub uwb_distance_mm: i64,
    pub uwb_sts_fom_pct: i64,
    pub apdu_sw_status: i64,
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
            reason: "nuclear_seismic_uwb SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog (#58) for Nuclear RPS/EPICS/ICRP103, Seismic EEW/SHM/DART, and LoRaWAN/UWB/APDU.
pub struct NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog;

impl NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog {
    /// Emits idempotent DDL for `linda_nuclear_rps_epics_dosimetry` across all 6 SQL engines.
    pub fn create_nuclear_rps_epics_dosimetry_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_unit_flux"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 reactor_unit_id TEXT NOT NULL,\n\
                 tripped_divisions INTEGER NOT NULL,\n\
                 peak_flux_deci_pct INTEGER NOT NULL,\n\
                 cumulative_dose_usv INTEGER NOT NULL,\n\
                 rps_verdict TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (reactor_unit_id, peak_flux_deci_pct);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 reactor_unit_id VARCHAR(64) NOT NULL,\n\
                 tripped_divisions BIGINT NOT NULL,\n\
                 peak_flux_deci_pct BIGINT NOT NULL,\n\
                 cumulative_dose_usv BIGINT NOT NULL,\n\
                 rps_verdict VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (reactor_unit_id, peak_flux_deci_pct);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 reactor_unit_id VARCHAR(64) NOT NULL,\n\
                 tripped_divisions BIGINT NOT NULL,\n\
                 peak_flux_deci_pct BIGINT NOT NULL,\n\
                 cumulative_dose_usv BIGINT NOT NULL,\n\
                 rps_verdict VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (reactor_unit_id, peak_flux_deci_pct)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(96) PRIMARY KEY,\n\
                 reactor_unit_id NVARCHAR(64) NOT NULL,\n\
                 tripped_divisions BIGINT NOT NULL,\n\
                 peak_flux_deci_pct BIGINT NOT NULL,\n\
                 cumulative_dose_usv BIGINT NOT NULL,\n\
                 rps_verdict NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 reactor_unit_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 tripped_divisions NUMBER(5) NOT NULL,\n\
                 peak_flux_deci_pct NUMBER(10) NOT NULL,\n\
                 cumulative_dose_usv NUMBER(19) NOT NULL,\n\
                 rps_verdict VARCHAR2(48 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_seismic_shms_dart_events` across all 6 SQL engines.
    pub fn create_seismic_shms_dart_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_station_pga"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 station_or_span_id TEXT NOT NULL,\n\
                 sta_lta_centi_ratio INTEGER NOT NULL,\n\
                 pga_milli_g INTEGER NOT NULL,\n\
                 stiffness_loss_bps INTEGER NOT NULL,\n\
                 dart_tsunami_confirmed INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (station_or_span_id, pga_milli_g);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 station_or_span_id VARCHAR(64) NOT NULL,\n\
                 sta_lta_centi_ratio BIGINT NOT NULL,\n\
                 pga_milli_g BIGINT NOT NULL,\n\
                 stiffness_loss_bps BIGINT NOT NULL,\n\
                 dart_tsunami_confirmed BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (station_or_span_id, pga_milli_g);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 station_or_span_id VARCHAR(64) NOT NULL,\n\
                 sta_lta_centi_ratio BIGINT NOT NULL,\n\
                 pga_milli_g BIGINT NOT NULL,\n\
                 stiffness_loss_bps BIGINT NOT NULL,\n\
                 dart_tsunami_confirmed BIGINT NOT NULL,\n\
                 INDEX {idx} (station_or_span_id, pga_milli_g)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(96) PRIMARY KEY,\n\
                 station_or_span_id NVARCHAR(64) NOT NULL,\n\
                 sta_lta_centi_ratio BIGINT NOT NULL,\n\
                 pga_milli_g BIGINT NOT NULL,\n\
                 stiffness_loss_bps BIGINT NOT NULL,\n\
                 dart_tsunami_confirmed BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 station_or_span_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 sta_lta_centi_ratio NUMBER(19) NOT NULL,\n\
                 pga_milli_g NUMBER(19) NOT NULL,\n\
                 stiffness_loss_bps NUMBER(10) NOT NULL,\n\
                 dart_tsunami_confirmed NUMBER(5) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_lorawan_uwb_apdu_sessions` across all 6 SQL engines.
    pub fn create_lorawan_uwb_apdu_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_dev_dist"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id TEXT PRIMARY KEY,\n\
                 dev_or_reader_id TEXT NOT NULL,\n\
                 lorawan_fcnt_up INTEGER NOT NULL,\n\
                 uwb_distance_mm INTEGER NOT NULL,\n\
                 uwb_sts_fom_pct INTEGER NOT NULL,\n\
                 apdu_sw_status INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (dev_or_reader_id, uwb_distance_mm);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 dev_or_reader_id VARCHAR(64) NOT NULL,\n\
                 lorawan_fcnt_up BIGINT NOT NULL,\n\
                 uwb_distance_mm BIGINT NOT NULL,\n\
                 uwb_sts_fom_pct BIGINT NOT NULL,\n\
                 apdu_sw_status BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (dev_or_reader_id, uwb_distance_mm);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 dev_or_reader_id VARCHAR(64) NOT NULL,\n\
                 lorawan_fcnt_up BIGINT NOT NULL,\n\
                 uwb_distance_mm BIGINT NOT NULL,\n\
                 uwb_sts_fom_pct BIGINT NOT NULL,\n\
                 apdu_sw_status BIGINT NOT NULL,\n\
                 INDEX {idx} (dev_or_reader_id, uwb_distance_mm)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 session_id NVARCHAR(96) PRIMARY KEY,\n\
                 dev_or_reader_id NVARCHAR(64) NOT NULL,\n\
                 lorawan_fcnt_up BIGINT NOT NULL,\n\
                 uwb_distance_mm BIGINT NOT NULL,\n\
                 uwb_sts_fom_pct BIGINT NOT NULL,\n\
                 apdu_sw_status BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 session_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 dev_or_reader_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 lorawan_fcnt_up NUMBER(19) NOT NULL,\n\
                 uwb_distance_mm NUMBER(19) NOT NULL,\n\
                 uwb_sts_fom_pct NUMBER(5) NOT NULL,\n\
                 apdu_sw_status NUMBER(10) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an IEC 61513 RPS / EPICS / ICRP 103 dosimetry audit row.
    pub fn insert_nuclear_rps_dosimetry_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedNuclearRpsDosimetryRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "reactor_unit_id", &row.reactor_unit_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "reactor_unit_id",
                "tripped_divisions",
                "peak_flux_deci_pct",
                "cumulative_dose_usv",
                "rps_verdict",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.reactor_unit_id.clone()),
                SqlValue::Int64(row.tripped_divisions),
                SqlValue::Int64(row.peak_flux_deci_pct),
                SqlValue::Int64(row.cumulative_dose_usv),
                SqlValue::Text(row.rps_verdict.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a Seismic EEW, Bridge SHM & NOAA DART tsunami telemetry row.
    pub fn insert_seismic_shms_dart_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSeismicShmsDartRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "station_or_span_id", &row.station_or_span_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "station_or_span_id",
                "sta_lta_centi_ratio",
                "pga_milli_g",
                "stiffness_loss_bps",
                "dart_tsunami_confirmed",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.station_or_span_id.clone()),
                SqlValue::Int64(row.sta_lta_centi_ratio),
                SqlValue::Int64(row.pga_milli_g),
                SqlValue::Int64(row.stiffness_loss_bps),
                SqlValue::Int64(row.dart_tsunami_confirmed),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a LoRaWAN TS001 / FiRa UWB STS / ISO 7816-4 APDU session row.
    pub fn insert_lorawan_uwb_apdu_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedLorawanUwbApduRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_id", &row.session_id)?;
        require_non_empty(dialect, "dev_or_reader_id", &row.dev_or_reader_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "session_id",
                "dev_or_reader_id",
                "lorawan_fcnt_up",
                "uwb_distance_mm",
                "uwb_sts_fom_pct",
                "apdu_sw_status",
            ])
            .row([
                SqlValue::Text(row.session_id.clone()),
                SqlValue::Text(row.dev_or_reader_id.clone()),
                SqlValue::Int64(row.lorawan_fcnt_up),
                SqlValue::Int64(row.uwb_distance_mm),
                SqlValue::Int64(row.uwb_sts_fom_pct),
                SqlValue::Int64(row.apdu_sw_status),
            ])
            .build()
    }

    /// Parameterized query selecting reactor protection events on `reactor_unit_id` with `>= min_tripped_divisions`.
    pub fn select_reactor_scram_events_query(
        dialect: SqlDialect,
        table_name: &str,
        reactor_unit_id: &str,
        min_tripped_divisions: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "reactor_unit_id", reactor_unit_id)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict \
                 FROM {qt} WHERE reactor_unit_id = {p1} AND tripped_divisions >= {p2} \
                 ORDER BY peak_flux_deci_pct DESC"
            ),
            params: vec![
                SqlValue::Text(reactor_unit_id.to_owned()),
                SqlValue::Int64(min_tripped_divisions),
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
    fn generates_idempotent_nuclear_seismic_and_lorawan_uwb_ddl_for_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let d1 =
                NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::create_nuclear_rps_epics_dosimetry_ddl(
                    dialect,
                    DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
                )
                .expect("d1");
            let d2 =
                NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::create_seismic_shms_dart_events_ddl(
                    dialect,
                    DEFAULT_SEISMIC_SHMS_DART_EVENTS_TABLE,
                )
                .expect("d2");
            let d3 =
                NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::create_lorawan_uwb_apdu_sessions_ddl(
                    dialect,
                    DEFAULT_LORAWAN_UWB_APDU_SESSIONS_TABLE,
                )
                .expect("d3");
            assert!(d1.contains("tripped_divisions") && d2.contains("stiffness_loss_bps"));
            assert!(d3.contains("uwb_sts_fom_pct"));
        }
    }

    #[test]
    fn parameterizes_nuclear_seismic_and_lorawan_uwb_queries_across_postgres_mssql_and_oracle() {
        let rps_row = PersistedNuclearRpsDosimetryRow {
            event_id: "rps-evt-2026-0060".to_owned(),
            reactor_unit_id: "ALMARAZ-PWR-UNIT01".to_owned(),
            tripped_divisions: 2,
            peak_flux_deci_pct: 1_112,
            cumulative_dose_usv: 850,
            rps_verdict: "ReactorScramControlRodDrop".to_owned(),
        };
        let q_pg =
            NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::insert_nuclear_rps_dosimetry_query(
                SqlDialect::Postgres,
                DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
                &rps_row,
            )
            .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let seis_row = PersistedSeismicShmsDartRow {
            event_id: "seis-evt-60-0001".to_owned(),
            station_or_span_id: "ALCANTARA-VIADUCT-SPAN04".to_owned(),
            sta_lta_centi_ratio: 620,
            pga_milli_g: 285,
            stiffness_loss_bps: 420,
            dart_tsunami_confirmed: 1,
        };
        let q_ms =
            NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::insert_seismic_shms_dart_event_query(
                SqlDialect::Mssql,
                DEFAULT_SEISMIC_SHMS_DART_EVENTS_TABLE,
                &seis_row,
            )
            .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora =
            NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::select_reactor_scram_events_query(
                SqlDialect::Oracle,
                DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
                "ALMARAZ-PWR-UNIT01",
                2,
            )
            .expect("oracle select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_nuclear_seismic_uwb_fields() {
        assert!(
            NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::create_nuclear_rps_epics_dosimetry_ddl(
                SqlDialect::Postgres,
                "linda_rps; DROP TABLE reactor;--"
            )
            .is_err()
        );
        assert!(
            NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::select_reactor_scram_events_query(
                SqlDialect::Sqlite,
                DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
                "   ",
                2,
            )
            .is_err()
        );
    }
}
