// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Aviation Surveillance & Collision Avoidance (`DO-260B 1090ES ADS-B CRC-24` /
//! `DO-185B TCAS II v7.1` / `ICAO Doc 9574 RVSM`), Class III Medical Device Safety
//! (`IEC 60601-2-24 DERS` / `ISO 80601-2-12 ARDSNet` Ventilator / `FDA iCGM AID` `IOB`/`PLGS`),
//! and Automotive Diagnostics & Calibration (`ISO 13400-2 DoIP` / `ISO 14229-1 UDS` /
//! `ASAM MCD-1 XCP v1.5`) SQL Catalog #59
//! (`linda_adsb_tcas_rvsm_surveillance`, `linda_medical_iec60601_aid_safety`, and
//! `linda_uds_doip_xcp_sessions`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `1090ES ADS-B` squitters, `TCAS II v7.1` RAs & `RVSM` flight levels.
pub const DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE: &str = "linda_adsb_tcas_rvsm_surveillance";
/// Default SQL table for `IEC 60601-2-24 DERS` pumps, `ARDSNet` ventilators & `AID` insulin telemetry.
pub const DEFAULT_MEDICAL_IEC60601_AID_SAFETY_TABLE: &str = "linda_medical_iec60601_aid_safety";
/// Default SQL table for `ISO 13400-2 DoIP`, `ISO 14229-1 UDS` flash & `ASAM XCP v1.5` calibration sessions.
pub const DEFAULT_UDS_DOIP_XCP_SESSIONS_TABLE: &str = "linda_uds_doip_xcp_sessions";

/// Persistent row model for `linda_adsb_tcas_rvsm_surveillance`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedAdsbTcasRvsmRow {
    pub encounter_id: String,
    pub icao_hex_addr: String,
    pub nic_integrity: i64,
    pub slant_range_m: i64,
    pub flight_level: i64,
    pub tcas_advisory: String,
}

/// Persistent row model for `linda_medical_iec60601_aid_safety`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedMedicalIec60601AidRow {
    pub event_id: String,
    pub patient_device_id: String,
    pub ders_dose_ng_kg_min: i64,
    pub driving_pressure_cm_h2o: i64,
    pub predicted_cgm_mg_dl: i64,
    pub safety_verdict: String,
}

/// Persistent row model for `linda_uds_doip_xcp_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedUdsDoipXcpRow {
    pub session_id: String,
    pub ecu_logical_addr: String,
    pub uds_active_session: i64,
    pub bytes_flashed: i64,
    pub xcp_daq_bytes_per_s: i64,
    pub security_status: String,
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
            reason: "aviation_medical_uds SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog (#59) for Aviation ADS-B/TCAS/RVSM, Medical IEC 60601/AID, and Automotive DoIP/UDS/XCP.
pub struct AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog;

impl AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog {
    /// Emits idempotent DDL for `linda_adsb_tcas_rvsm_surveillance` across all 6 SQL engines.
    pub fn create_adsb_tcas_rvsm_surveillance_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_icao_fl"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 encounter_id TEXT PRIMARY KEY,\n\
                 icao_hex_addr TEXT NOT NULL,\n\
                 nic_integrity INTEGER NOT NULL,\n\
                 slant_range_m INTEGER NOT NULL,\n\
                 flight_level INTEGER NOT NULL,\n\
                 tcas_advisory TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (icao_hex_addr, flight_level);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 encounter_id VARCHAR(96) PRIMARY KEY,\n\
                 icao_hex_addr VARCHAR(32) NOT NULL,\n\
                 nic_integrity BIGINT NOT NULL,\n\
                 slant_range_m BIGINT NOT NULL,\n\
                 flight_level BIGINT NOT NULL,\n\
                 tcas_advisory VARCHAR(64) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (icao_hex_addr, flight_level);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 encounter_id VARCHAR(96) PRIMARY KEY,\n\
                 icao_hex_addr VARCHAR(32) NOT NULL,\n\
                 nic_integrity BIGINT NOT NULL,\n\
                 slant_range_m BIGINT NOT NULL,\n\
                 flight_level BIGINT NOT NULL,\n\
                 tcas_advisory VARCHAR(64) NOT NULL,\n\
                 INDEX {idx} (icao_hex_addr, flight_level)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 encounter_id NVARCHAR(96) PRIMARY KEY,\n\
                 icao_hex_addr NVARCHAR(32) NOT NULL,\n\
                 nic_integrity BIGINT NOT NULL,\n\
                 slant_range_m BIGINT NOT NULL,\n\
                 flight_level BIGINT NOT NULL,\n\
                 tcas_advisory NVARCHAR(64) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 encounter_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 icao_hex_addr VARCHAR2(32 CHAR) NOT NULL,\n\
                 nic_integrity NUMBER(5) NOT NULL,\n\
                 slant_range_m NUMBER(12) NOT NULL,\n\
                 flight_level NUMBER(6) NOT NULL,\n\
                 tcas_advisory VARCHAR2(64 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_medical_iec60601_aid_safety` across all 6 SQL engines.
    pub fn create_medical_iec60601_aid_safety_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_dev_cgm"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 patient_device_id TEXT NOT NULL,\n\
                 ders_dose_ng_kg_min INTEGER NOT NULL,\n\
                 driving_pressure_cm_h2o INTEGER NOT NULL,\n\
                 predicted_cgm_mg_dl INTEGER NOT NULL,\n\
                 safety_verdict TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (patient_device_id, predicted_cgm_mg_dl);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 patient_device_id VARCHAR(64) NOT NULL,\n\
                 ders_dose_ng_kg_min BIGINT NOT NULL,\n\
                 driving_pressure_cm_h2o BIGINT NOT NULL,\n\
                 predicted_cgm_mg_dl BIGINT NOT NULL,\n\
                 safety_verdict VARCHAR(64) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (patient_device_id, predicted_cgm_mg_dl);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 patient_device_id VARCHAR(64) NOT NULL,\n\
                 ders_dose_ng_kg_min BIGINT NOT NULL,\n\
                 driving_pressure_cm_h2o BIGINT NOT NULL,\n\
                 predicted_cgm_mg_dl BIGINT NOT NULL,\n\
                 safety_verdict VARCHAR(64) NOT NULL,\n\
                 INDEX {idx} (patient_device_id, predicted_cgm_mg_dl)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(96) PRIMARY KEY,\n\
                 patient_device_id NVARCHAR(64) NOT NULL,\n\
                 ders_dose_ng_kg_min BIGINT NOT NULL,\n\
                 driving_pressure_cm_h2o BIGINT NOT NULL,\n\
                 predicted_cgm_mg_dl BIGINT NOT NULL,\n\
                 safety_verdict NVARCHAR(64) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 patient_device_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 ders_dose_ng_kg_min NUMBER(12) NOT NULL,\n\
                 driving_pressure_cm_h2o NUMBER(6) NOT NULL,\n\
                 predicted_cgm_mg_dl NUMBER(6) NOT NULL,\n\
                 safety_verdict VARCHAR2(64 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_uds_doip_xcp_sessions` across all 6 SQL engines.
    pub fn create_uds_doip_xcp_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_ecu_flashed"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id TEXT PRIMARY KEY,\n\
                 ecu_logical_addr TEXT NOT NULL,\n\
                 uds_active_session INTEGER NOT NULL,\n\
                 bytes_flashed INTEGER NOT NULL,\n\
                 xcp_daq_bytes_per_s INTEGER NOT NULL,\n\
                 security_status TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (ecu_logical_addr, bytes_flashed);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 ecu_logical_addr VARCHAR(48) NOT NULL,\n\
                 uds_active_session BIGINT NOT NULL,\n\
                 bytes_flashed BIGINT NOT NULL,\n\
                 xcp_daq_bytes_per_s BIGINT NOT NULL,\n\
                 security_status VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (ecu_logical_addr, bytes_flashed);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_id VARCHAR(96) PRIMARY KEY,\n\
                 ecu_logical_addr VARCHAR(48) NOT NULL,\n\
                 uds_active_session BIGINT NOT NULL,\n\
                 bytes_flashed BIGINT NOT NULL,\n\
                 xcp_daq_bytes_per_s BIGINT NOT NULL,\n\
                 security_status VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (ecu_logical_addr, bytes_flashed)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 session_id NVARCHAR(96) PRIMARY KEY,\n\
                 ecu_logical_addr NVARCHAR(48) NOT NULL,\n\
                 uds_active_session BIGINT NOT NULL,\n\
                 bytes_flashed BIGINT NOT NULL,\n\
                 xcp_daq_bytes_per_s BIGINT NOT NULL,\n\
                 security_status NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 session_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 ecu_logical_addr VARCHAR2(48 CHAR) NOT NULL,\n\
                 uds_active_session NUMBER(5) NOT NULL,\n\
                 bytes_flashed NUMBER(19) NOT NULL,\n\
                 xcp_daq_bytes_per_s NUMBER(19) NOT NULL,\n\
                 security_status VARCHAR2(48 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an `ADS-B` / `TCAS II v7.1` / `RVSM` surveillance audit row.
    pub fn insert_adsb_tcas_rvsm_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedAdsbTcasRvsmRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "encounter_id", &row.encounter_id)?;
        require_non_empty(dialect, "icao_hex_addr", &row.icao_hex_addr)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "encounter_id",
                "icao_hex_addr",
                "nic_integrity",
                "slant_range_m",
                "flight_level",
                "tcas_advisory",
            ])
            .row([
                SqlValue::Text(row.encounter_id.clone()),
                SqlValue::Text(row.icao_hex_addr.clone()),
                SqlValue::Int64(row.nic_integrity),
                SqlValue::Int64(row.slant_range_m),
                SqlValue::Int64(row.flight_level),
                SqlValue::Text(row.tcas_advisory.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an `IEC 60601-2-24 DERS` / `ARDSNet` Ventilator / `AID` safety row.
    pub fn insert_medical_iec60601_aid_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedMedicalIec60601AidRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "patient_device_id", &row.patient_device_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "patient_device_id",
                "ders_dose_ng_kg_min",
                "driving_pressure_cm_h2o",
                "predicted_cgm_mg_dl",
                "safety_verdict",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.patient_device_id.clone()),
                SqlValue::Int64(row.ders_dose_ng_kg_min),
                SqlValue::Int64(row.driving_pressure_cm_h2o),
                SqlValue::Int64(row.predicted_cgm_mg_dl),
                SqlValue::Text(row.safety_verdict.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an `ISO 13400-2 DoIP` / `ISO 14229-1 UDS` / `ASAM XCP v1.5` session row.
    pub fn insert_uds_doip_xcp_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedUdsDoipXcpRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_id", &row.session_id)?;
        require_non_empty(dialect, "ecu_logical_addr", &row.ecu_logical_addr)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "session_id",
                "ecu_logical_addr",
                "uds_active_session",
                "bytes_flashed",
                "xcp_daq_bytes_per_s",
                "security_status",
            ])
            .row([
                SqlValue::Text(row.session_id.clone()),
                SqlValue::Text(row.ecu_logical_addr.clone()),
                SqlValue::Int64(row.uds_active_session),
                SqlValue::Int64(row.bytes_flashed),
                SqlValue::Int64(row.xcp_daq_bytes_per_s),
                SqlValue::Text(row.security_status.clone()),
            ])
            .build()
    }

    /// Parameterized query selecting `TCAS II v7.1` encounters on `icao_hex_addr` within `<= max_slant_range_m`.
    pub fn select_tcas_resolution_advisories_query(
        dialect: SqlDialect,
        table_name: &str,
        icao_hex_addr: &str,
        max_slant_range_m: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "icao_hex_addr", icao_hex_addr)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory \
                 FROM {qt} WHERE icao_hex_addr = {p1} AND slant_range_m <= {p2} \
                 ORDER BY slant_range_m ASC"
            ),
            params: vec![
                SqlValue::Text(icao_hex_addr.to_owned()),
                SqlValue::Int64(max_slant_range_m),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_idempotent_aviation_medical_and_uds_ddl_across_all_six_sql_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let d1 = AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::create_adsb_tcas_rvsm_surveillance_ddl(
                dialect,
                DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE,
            )
            .expect("d1");
            let d2 = AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::create_medical_iec60601_aid_safety_ddl(
                dialect,
                DEFAULT_MEDICAL_IEC60601_AID_SAFETY_TABLE,
            )
            .expect("d2");
            let d3 =
                AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::create_uds_doip_xcp_sessions_ddl(
                    dialect,
                    DEFAULT_UDS_DOIP_XCP_SESSIONS_TABLE,
                )
                .expect("d3");
            assert!(d1.contains("nic_integrity") && d2.contains("driving_pressure_cm_h2o"));
            assert!(d3.contains("xcp_daq_bytes_per_s"));
        }
    }

    #[test]
    fn parameterizes_aviation_medical_and_uds_queries_across_postgres_mssql_and_oracle() {
        let adsb_row = PersistedAdsbTcasRvsmRow {
            encounter_id: "tcas-ra-2026-0061".to_owned(),
            icao_hex_addr: "3460B1".to_owned(),
            nic_integrity: 8,
            slant_range_m: 4_200,
            flight_level: 350,
            tcas_advisory: "ResolutionAdvisoryClimb1500Fpm".to_owned(),
        };
        let q_pg = AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::insert_adsb_tcas_rvsm_query(
            SqlDialect::Postgres,
            DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE,
            &adsb_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let med_row = PersistedMedicalIec60601AidRow {
            event_id: "med-icu-61-0001".to_owned(),
            patient_device_id: "ICU-BED08-INFUSION-A".to_owned(),
            ders_dose_ng_kg_min: 180,
            driving_pressure_cm_h2o: 13,
            predicted_cgm_mg_dl: 65,
            safety_verdict: "PredictiveLowGlucoseSuspendZeroBasal".to_owned(),
        };
        let q_ms =
            AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::insert_medical_iec60601_aid_query(
                SqlDialect::Mssql,
                DEFAULT_MEDICAL_IEC60601_AID_SAFETY_TABLE,
                &med_row,
            )
            .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora =
            AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::select_tcas_resolution_advisories_query(
                SqlDialect::Oracle,
                DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE,
                "3460B1",
                8_000,
            )
            .expect("oracle select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_aviation_medical_uds_fields() {
        assert!(
            AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::create_adsb_tcas_rvsm_surveillance_ddl(
                SqlDialect::Postgres,
                "linda_adsb; DROP TABLE radar;--"
            )
            .is_err()
        );
        assert!(
            AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::select_tcas_resolution_advisories_query(
                SqlDialect::Sqlite,
                DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE,
                "   ",
                5_000,
            )
            .is_err()
        );
    }
}
