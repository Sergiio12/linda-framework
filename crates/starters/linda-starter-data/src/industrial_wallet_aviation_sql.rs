// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Industrial Fieldbus (`IEC 61158 EtherCAT` + `PROFINET IO RT` + `IEEE 802.1Qbv TSN`),
//! Self-Sovereign / eIDAS 2.0 EUDI Wallet (`W3C DID Core` + `Bitstring Status List` + `OpenID4VP`),
//! and Aviation / Maritime Telemetry (`IATA ONE Order` + `ARINC Type-B` + `ITU-R M.1371 AIS`)
//! SQL Catalog (`linda_ethercat_tsn_cycles` + `linda_oid4vp_credential_audits` + `linda_ndc_ais_telemetry_events`).
//!
//! Surpasses **Eclipse Milo / Apache PLC4X JDBC Historians**, **Walt.id / Keycloak OID4VCI Stores**,
//! and **Amadeus / AIS Vessel Tracking JDBC Engines** with parameterized multi-engine SQL across
//! SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`),
//! with zero production panics.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `EtherCAT LRW`, `PROFINET RT`, and `IEEE 802.1Qbv` TSN cycle telemetry.
pub const DEFAULT_ETHERCAT_TSN_CYCLES_TABLE: &str = "linda_ethercat_tsn_cycles";
/// Default SQL table for `W3C DID` & `OpenID4VP` EUDI Wallet presentation audits.
pub const DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE: &str = "linda_oid4vp_credential_audits";
/// Default SQL table for `IATA ONE Order` & `ITU-R M.1371 AIS` maritime position telemetry.
pub const DEFAULT_NDC_AIS_TELEMETRY_EVENTS_TABLE: &str = "linda_ndc_ais_telemetry_events";

/// Persistent row model for `linda_ethercat_tsn_cycles`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedEtherCatTsnCycleRow {
    pub cycle_event_id: String,
    pub master_line_id: String,
    pub logical_address: i64,
    pub expected_wkc: i64,
    pub actual_wkc: i64,
    pub tsn_cycle_ns: i64,
}

/// Persistent row model for `linda_oid4vp_credential_audits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedOid4VpAuditRow {
    pub presentation_id: String,
    pub holder_did: String,
    pub verifier_client_id: String,
    pub status_list_index: i64,
    pub verification_verdict: String,
    pub verified_at_ms: i64,
}

/// Persistent row model for `linda_ndc_ais_telemetry_events`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedNdcAisTelemetryRow {
    pub event_id: String,
    pub order_or_vessel_key: String,
    pub coupon_or_nav_status: String,
    pub mmsi_code: i64,
    pub longitude_micro_deg: i64,
    pub latitude_micro_deg: i64,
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
            reason: "industrial_wallet_aviation SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for EtherCAT/TSN cycles, OID4VP presentations, and IATA NDC / AIS telemetry.
pub struct IndustrialWalletAndAviationSqlCatalog;

impl IndustrialWalletAndAviationSqlCatalog {
    /// Emits idempotent DDL for `linda_ethercat_tsn_cycles` across all 6 SQL engines.
    pub fn create_ethercat_tsn_cycles_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_line_wkc"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 cycle_event_id TEXT PRIMARY KEY,\n\
                 master_line_id TEXT NOT NULL,\n\
                 logical_address INTEGER NOT NULL,\n\
                 expected_wkc INTEGER NOT NULL,\n\
                 actual_wkc INTEGER NOT NULL,\n\
                 tsn_cycle_ns INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (master_line_id, actual_wkc);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 cycle_event_id VARCHAR(64) PRIMARY KEY,\n\
                 master_line_id VARCHAR(128) NOT NULL,\n\
                 logical_address BIGINT NOT NULL,\n\
                 expected_wkc BIGINT NOT NULL,\n\
                 actual_wkc BIGINT NOT NULL,\n\
                 tsn_cycle_ns BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (master_line_id, actual_wkc);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 cycle_event_id VARCHAR(64) PRIMARY KEY,\n\
                 master_line_id VARCHAR(128) NOT NULL,\n\
                 logical_address BIGINT NOT NULL,\n\
                 expected_wkc BIGINT NOT NULL,\n\
                 actual_wkc BIGINT NOT NULL,\n\
                 tsn_cycle_ns BIGINT NOT NULL,\n\
                 INDEX {idx} (master_line_id, actual_wkc)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 cycle_event_id NVARCHAR(64) PRIMARY KEY,\n\
                 master_line_id NVARCHAR(128) NOT NULL,\n\
                 logical_address BIGINT NOT NULL,\n\
                 expected_wkc BIGINT NOT NULL,\n\
                 actual_wkc BIGINT NOT NULL,\n\
                 tsn_cycle_ns BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 cycle_event_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 master_line_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 logical_address NUMBER(19) NOT NULL,\n\
                 expected_wkc NUMBER(19) NOT NULL,\n\
                 actual_wkc NUMBER(19) NOT NULL,\n\
                 tsn_cycle_ns NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_oid4vp_credential_audits` across all 6 SQL engines.
    pub fn create_oid4vp_credential_audits_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 presentation_id TEXT PRIMARY KEY,\n\
                 holder_did TEXT NOT NULL,\n\
                 verifier_client_id TEXT NOT NULL,\n\
                 status_list_index INTEGER NOT NULL,\n\
                 verification_verdict TEXT NOT NULL,\n\
                 verified_at_ms INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 presentation_id VARCHAR(64) PRIMARY KEY,\n\
                 holder_did VARCHAR(256) NOT NULL,\n\
                 verifier_client_id VARCHAR(256) NOT NULL,\n\
                 status_list_index BIGINT NOT NULL,\n\
                 verification_verdict VARCHAR(32) NOT NULL,\n\
                 verified_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 presentation_id VARCHAR(64) PRIMARY KEY,\n\
                 holder_did VARCHAR(256) NOT NULL,\n\
                 verifier_client_id VARCHAR(256) NOT NULL,\n\
                 status_list_index BIGINT NOT NULL,\n\
                 verification_verdict VARCHAR(32) NOT NULL,\n\
                 verified_at_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 presentation_id NVARCHAR(64) PRIMARY KEY,\n\
                 holder_did NVARCHAR(256) NOT NULL,\n\
                 verifier_client_id NVARCHAR(256) NOT NULL,\n\
                 status_list_index BIGINT NOT NULL,\n\
                 verification_verdict NVARCHAR(32) NOT NULL,\n\
                 verified_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 presentation_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 holder_did VARCHAR2(256 CHAR) NOT NULL,\n\
                 verifier_client_id VARCHAR2(256 CHAR) NOT NULL,\n\
                 status_list_index NUMBER(19) NOT NULL,\n\
                 verification_verdict VARCHAR2(32 CHAR) NOT NULL,\n\
                 verified_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_ndc_ais_telemetry_events` across all 6 SQL engines.
    pub fn create_ndc_ais_telemetry_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 order_or_vessel_key TEXT NOT NULL,\n\
                 coupon_or_nav_status TEXT NOT NULL,\n\
                 mmsi_code INTEGER NOT NULL,\n\
                 longitude_micro_deg INTEGER NOT NULL,\n\
                 latitude_micro_deg INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(64) PRIMARY KEY,\n\
                 order_or_vessel_key VARCHAR(128) NOT NULL,\n\
                 coupon_or_nav_status VARCHAR(32) NOT NULL,\n\
                 mmsi_code BIGINT NOT NULL,\n\
                 longitude_micro_deg BIGINT NOT NULL,\n\
                 latitude_micro_deg BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(64) PRIMARY KEY,\n\
                 order_or_vessel_key VARCHAR(128) NOT NULL,\n\
                 coupon_or_nav_status VARCHAR(32) NOT NULL,\n\
                 mmsi_code BIGINT NOT NULL,\n\
                 longitude_micro_deg BIGINT NOT NULL,\n\
                 latitude_micro_deg BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(64) PRIMARY KEY,\n\
                 order_or_vessel_key NVARCHAR(128) NOT NULL,\n\
                 coupon_or_nav_status NVARCHAR(32) NOT NULL,\n\
                 mmsi_code BIGINT NOT NULL,\n\
                 longitude_micro_deg BIGINT NOT NULL,\n\
                 latitude_micro_deg BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 order_or_vessel_key VARCHAR2(128 CHAR) NOT NULL,\n\
                 coupon_or_nav_status VARCHAR2(32 CHAR) NOT NULL,\n\
                 mmsi_code NUMBER(19) NOT NULL,\n\
                 longitude_micro_deg NUMBER(19) NOT NULL,\n\
                 latitude_micro_deg NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an EtherCAT / PROFINET / IEEE 802.1Qbv TSN cycle record.
    pub fn insert_ethercat_tsn_cycle_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedEtherCatTsnCycleRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "cycle_event_id", &row.cycle_event_id)?;
        require_non_empty(dialect, "master_line_id", &row.master_line_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "cycle_event_id",
                "master_line_id",
                "logical_address",
                "expected_wkc",
                "actual_wkc",
                "tsn_cycle_ns",
            ])
            .row([
                SqlValue::Text(row.cycle_event_id.clone()),
                SqlValue::Text(row.master_line_id.clone()),
                SqlValue::Int64(row.logical_address),
                SqlValue::Int64(row.expected_wkc),
                SqlValue::Int64(row.actual_wkc),
                SqlValue::Int64(row.tsn_cycle_ns),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an OpenID4VP / EUDI Wallet presentation audit record.
    pub fn insert_oid4vp_credential_audit_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedOid4VpAuditRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "presentation_id", &row.presentation_id)?;
        require_non_empty(dialect, "holder_did", &row.holder_did)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "presentation_id",
                "holder_did",
                "verifier_client_id",
                "status_list_index",
                "verification_verdict",
                "verified_at_ms",
            ])
            .row([
                SqlValue::Text(row.presentation_id.clone()),
                SqlValue::Text(row.holder_did.clone()),
                SqlValue::Text(row.verifier_client_id.clone()),
                SqlValue::Int64(row.status_list_index),
                SqlValue::Text(row.verification_verdict.clone()),
                SqlValue::Int64(row.verified_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an IATA ONE Order / ITU-R M.1371 AIS telemetry event.
    pub fn insert_ndc_ais_telemetry_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedNdcAisTelemetryRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "order_or_vessel_key", &row.order_or_vessel_key)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "order_or_vessel_key",
                "coupon_or_nav_status",
                "mmsi_code",
                "longitude_micro_deg",
                "latitude_micro_deg",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.order_or_vessel_key.clone()),
                SqlValue::Text(row.coupon_or_nav_status.clone()),
                SqlValue::Int64(row.mmsi_code),
                SqlValue::Int64(row.longitude_micro_deg),
                SqlValue::Int64(row.latitude_micro_deg),
            ])
            .build()
    }

    /// Parameterized `SELECT` scanning verified OpenID4VP presentations by `verifier_client_id` and `verification_verdict`.
    pub fn select_oid4vp_audits_by_verifier_query(
        dialect: SqlDialect,
        table_name: &str,
        verifier_client_id: &str,
        verdict: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "verifier_client_id", verifier_client_id)?;
        require_non_empty(dialect, "verification_verdict", verdict)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT presentation_id, holder_did, verifier_client_id, status_list_index, verification_verdict, verified_at_ms \
                 FROM {qt} WHERE verifier_client_id = {p1} AND verification_verdict = {p2} \
                 ORDER BY verified_at_ms DESC"
            ),
            params: vec![
                SqlValue::Text(verifier_client_id.trim().to_owned()),
                SqlValue::Text(verdict.trim().to_owned()),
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
    fn generates_idempotent_ethercat_tsn_oid4vp_and_ndc_ais_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = IndustrialWalletAndAviationSqlCatalog::create_ethercat_tsn_cycles_ddl(
                dialect,
                DEFAULT_ETHERCAT_TSN_CYCLES_TABLE,
            )
            .expect("d1");
            let d2 = IndustrialWalletAndAviationSqlCatalog::create_oid4vp_credential_audits_ddl(
                dialect,
                DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
            )
            .expect("d2");
            let d3 = IndustrialWalletAndAviationSqlCatalog::create_ndc_ais_telemetry_events_ddl(
                dialect,
                DEFAULT_NDC_AIS_TELEMETRY_EVENTS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("linda_ethercat_tsn_cycles"));
            assert!(d2.contains("linda_oid4vp_credential_audits"));
            assert!(d3.contains("linda_ndc_ais_telemetry_events"));
        }
    }

    #[test]
    fn builds_parameterized_inserts_and_selects_across_postgres_mssql_and_oracle() {
        let cycle_row = PersistedEtherCatTsnCycleRow {
            cycle_event_id: "cyc-51-01".to_owned(),
            master_line_id: "cnc-cell-01".to_owned(),
            logical_address: 65_536,
            expected_wkc: 12,
            actual_wkc: 12,
            tsn_cycle_ns: 1_000_000,
        };
        let q_pg = IndustrialWalletAndAviationSqlCatalog::insert_ethercat_tsn_cycle_query(
            SqlDialect::Postgres,
            DEFAULT_ETHERCAT_TSN_CYCLES_TABLE,
            &cycle_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let oid_row = PersistedOid4VpAuditRow {
            presentation_id: "vp-51-01".to_owned(),
            holder_did: "did:key:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK".to_owned(),
            verifier_client_id: "https://rp.salud.es/oid4vp".to_owned(),
            status_list_index: 42,
            verification_verdict: "VERIFIED".to_owned(),
            verified_at_ms: 1_762_000_000_000,
        };
        let q_ms = IndustrialWalletAndAviationSqlCatalog::insert_oid4vp_credential_audit_query(
            SqlDialect::Mssql,
            DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
            &oid_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let ais_row = PersistedNdcAisTelemetryRow {
            event_id: "ais-51-01".to_owned(),
            order_or_vessel_key: "IB-ORDER-991".to_owned(),
            coupon_or_nav_status: "FLOWN".to_owned(),
            mmsi_code: 224_551_000,
            longitude_micro_deg: -5_435_000,
            latitude_micro_deg: 36_140_000,
        };
        let q_ora = IndustrialWalletAndAviationSqlCatalog::insert_ndc_ais_telemetry_event_query(
            SqlDialect::Oracle,
            DEFAULT_NDC_AIS_TELEMETRY_EVENTS_TABLE,
            &ais_row,
        )
        .expect("oracle insert");
        assert!(q_ora.sql.contains(":1") && q_ora.sql.contains(":6"));

        let sel = IndustrialWalletAndAviationSqlCatalog::select_oid4vp_audits_by_verifier_query(
            SqlDialect::Oracle,
            DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
            "https://rp.salud.es/oid4vp",
            "VERIFIED",
        )
        .expect("oracle select");
        assert!(sel.sql.contains(":1") && sel.sql.contains(":2"));
    }

    #[test]
    fn rejects_sql_injection_table_names_and_empty_mandatory_fields() {
        assert!(
            IndustrialWalletAndAviationSqlCatalog::create_ethercat_tsn_cycles_ddl(
                SqlDialect::Postgres,
                "bad; DROP TABLE users;--"
            )
            .is_err()
        );
        assert!(
            IndustrialWalletAndAviationSqlCatalog::select_oid4vp_audits_by_verifier_query(
                SqlDialect::Postgres,
                DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
                "   ",
                "VERIFIED"
            )
            .is_err()
        );
    }
}
