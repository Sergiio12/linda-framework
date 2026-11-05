// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine 3GPP 5G Standalone (`S-NSSAI` / `NAS-5GS` / `CAMARA QoD`), OGC `WKB` + Hilbert
//! Spatial Geofencing + `ISO 11783 ISOBUS`, and Zero-Knowledge Pedersen Confidential Nullifier
//! SQL Catalog (`linda_5g_snssai_slice_sessions`, `linda_spatial_hilbert_geofences`, and
//! `linda_zk_confidential_nullifiers`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for 3GPP `S-NSSAI` network slice PDU sessions & `CAMARA QoD` states.
pub const DEFAULT_5G_SNSSAI_SLICE_SESSIONS_TABLE: &str = "linda_5g_snssai_slice_sessions";
/// Default SQL table for OGC `WKB` / Order-16 Hilbert spatial geofences & `ISOBUS` VRA logs.
pub const DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE: &str = "linda_spatial_hilbert_geofences";
/// Default SQL table for Zero-Knowledge Pedersen commitments & spent confidential nullifiers.
pub const DEFAULT_ZK_CONFIDENTIAL_NULLIFIERS_TABLE: &str = "linda_zk_confidential_nullifiers";

/// Persistent row model for `linda_5g_snssai_slice_sessions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Persisted5gSliceSessionRow {
    pub pdu_session_id: String,
    pub snssai_urn: String,
    pub ue_suci: String,
    pub five_qi: i64,
    pub allocated_gbr_kbps: i64,
    pub camara_qod_status: String,
}

/// Persistent row model for `linda_spatial_hilbert_geofences`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSpatialGeofenceRow {
    pub parcel_id: String,
    pub hilbert_key_u32: i64,
    pub wkb_hex: String,
    pub isobus_pgn: i64,
    pub vra_rate_ml_ha: i64,
    pub recorded_at_ms: i64,
}

/// Persistent row model for `linda_zk_confidential_nullifiers`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedZkNullifierRow {
    pub nullifier_hex: String,
    pub note_commitment_str: String,
    pub fee_commitment_str: String,
    pub ivms101_audit_tag_hex: String,
    pub range_proof_bits: i64,
    pub settled_at_ms: i64,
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
            reason: "telco_spatial_zk SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for 5G SA S-NSSAI slices, Hilbert spatial geofences, and ZK nullifiers.
pub struct Telco5gSpatialAndZkLedgerSqlCatalog;

impl Telco5gSpatialAndZkLedgerSqlCatalog {
    /// Emits idempotent DDL for `linda_5g_snssai_slice_sessions` across all 6 SQL engines.
    pub fn create_5g_snssai_slice_sessions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_slice_qod"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 pdu_session_id TEXT PRIMARY KEY,\n\
                 snssai_urn TEXT NOT NULL,\n\
                 ue_suci TEXT NOT NULL,\n\
                 five_qi INTEGER NOT NULL,\n\
                 allocated_gbr_kbps INTEGER NOT NULL,\n\
                 camara_qod_status TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (snssai_urn, camara_qod_status);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 pdu_session_id VARCHAR(64) PRIMARY KEY,\n\
                 snssai_urn VARCHAR(32) NOT NULL,\n\
                 ue_suci VARCHAR(128) NOT NULL,\n\
                 five_qi BIGINT NOT NULL,\n\
                 allocated_gbr_kbps BIGINT NOT NULL,\n\
                 camara_qod_status VARCHAR(32) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (snssai_urn, camara_qod_status);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 pdu_session_id VARCHAR(64) PRIMARY KEY,\n\
                 snssai_urn VARCHAR(32) NOT NULL,\n\
                 ue_suci VARCHAR(128) NOT NULL,\n\
                 five_qi BIGINT NOT NULL,\n\
                 allocated_gbr_kbps BIGINT NOT NULL,\n\
                 camara_qod_status VARCHAR(32) NOT NULL,\n\
                 INDEX {idx} (snssai_urn, camara_qod_status)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 pdu_session_id NVARCHAR(64) PRIMARY KEY,\n\
                 snssai_urn NVARCHAR(32) NOT NULL,\n\
                 ue_suci NVARCHAR(128) NOT NULL,\n\
                 five_qi BIGINT NOT NULL,\n\
                 allocated_gbr_kbps BIGINT NOT NULL,\n\
                 camara_qod_status NVARCHAR(32) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 pdu_session_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 snssai_urn VARCHAR2(32 CHAR) NOT NULL,\n\
                 ue_suci VARCHAR2(128 CHAR) NOT NULL,\n\
                 five_qi NUMBER(19) NOT NULL,\n\
                 allocated_gbr_kbps NUMBER(19) NOT NULL,\n\
                 camara_qod_status VARCHAR2(32 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_spatial_hilbert_geofences` across all 6 SQL engines.
    pub fn create_spatial_hilbert_geofences_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_hilbert"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 parcel_id TEXT PRIMARY KEY,\n\
                 hilbert_key_u32 INTEGER NOT NULL,\n\
                 wkb_hex TEXT NOT NULL,\n\
                 isobus_pgn INTEGER NOT NULL,\n\
                 vra_rate_ml_ha INTEGER NOT NULL,\n\
                 recorded_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (hilbert_key_u32);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 parcel_id VARCHAR(64) PRIMARY KEY,\n\
                 hilbert_key_u32 BIGINT NOT NULL,\n\
                 wkb_hex TEXT NOT NULL,\n\
                 isobus_pgn BIGINT NOT NULL,\n\
                 vra_rate_ml_ha BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (hilbert_key_u32);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 parcel_id VARCHAR(64) PRIMARY KEY,\n\
                 hilbert_key_u32 BIGINT NOT NULL,\n\
                 wkb_hex TEXT NOT NULL,\n\
                 isobus_pgn BIGINT NOT NULL,\n\
                 vra_rate_ml_ha BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (hilbert_key_u32)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 parcel_id NVARCHAR(64) PRIMARY KEY,\n\
                 hilbert_key_u32 BIGINT NOT NULL,\n\
                 wkb_hex NVARCHAR(MAX) NOT NULL,\n\
                 isobus_pgn BIGINT NOT NULL,\n\
                 vra_rate_ml_ha BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 parcel_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 hilbert_key_u32 NUMBER(19) NOT NULL,\n\
                 wkb_hex CLOB NOT NULL,\n\
                 isobus_pgn NUMBER(19) NOT NULL,\n\
                 vra_rate_ml_ha NUMBER(19) NOT NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_zk_confidential_nullifiers` across all 6 SQL engines.
    pub fn create_zk_confidential_nullifiers_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 nullifier_hex TEXT PRIMARY KEY,\n\
                 note_commitment_str TEXT NOT NULL,\n\
                 fee_commitment_str TEXT NOT NULL,\n\
                 ivms101_audit_tag_hex TEXT NOT NULL,\n\
                 range_proof_bits INTEGER NOT NULL,\n\
                 settled_at_ms INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 nullifier_hex VARCHAR(64) PRIMARY KEY,\n\
                 note_commitment_str VARCHAR(32) NOT NULL,\n\
                 fee_commitment_str VARCHAR(32) NOT NULL,\n\
                 ivms101_audit_tag_hex VARCHAR(64) NOT NULL,\n\
                 range_proof_bits BIGINT NOT NULL,\n\
                 settled_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 nullifier_hex VARCHAR(64) PRIMARY KEY,\n\
                 note_commitment_str VARCHAR(32) NOT NULL,\n\
                 fee_commitment_str VARCHAR(32) NOT NULL,\n\
                 ivms101_audit_tag_hex VARCHAR(64) NOT NULL,\n\
                 range_proof_bits BIGINT NOT NULL,\n\
                 settled_at_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 nullifier_hex NVARCHAR(64) PRIMARY KEY,\n\
                 note_commitment_str NVARCHAR(32) NOT NULL,\n\
                 fee_commitment_str NVARCHAR(32) NOT NULL,\n\
                 ivms101_audit_tag_hex NVARCHAR(64) NOT NULL,\n\
                 range_proof_bits BIGINT NOT NULL,\n\
                 settled_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 nullifier_hex VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 note_commitment_str VARCHAR2(32 CHAR) NOT NULL,\n\
                 fee_commitment_str VARCHAR2(32 CHAR) NOT NULL,\n\
                 ivms101_audit_tag_hex VARCHAR2(64 CHAR) NOT NULL,\n\
                 range_proof_bits NUMBER(19) NOT NULL,\n\
                 settled_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a 5G SA `S-NSSAI` PDU session row.
    pub fn insert_5g_slice_session_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &Persisted5gSliceSessionRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "pdu_session_id", &row.pdu_session_id)?;
        require_non_empty(dialect, "snssai_urn", &row.snssai_urn)?;
        require_non_empty(dialect, "ue_suci", &row.ue_suci)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "pdu_session_id",
                "snssai_urn",
                "ue_suci",
                "five_qi",
                "allocated_gbr_kbps",
                "camara_qod_status",
            ])
            .row([
                SqlValue::Text(row.pdu_session_id.clone()),
                SqlValue::Text(row.snssai_urn.clone()),
                SqlValue::Text(row.ue_suci.clone()),
                SqlValue::Int64(row.five_qi),
                SqlValue::Int64(row.allocated_gbr_kbps),
                SqlValue::Text(row.camara_qod_status.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an OGC WKB + Hilbert spatial geofence & ISOBUS telemetry row.
    pub fn insert_spatial_hilbert_geofence_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSpatialGeofenceRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "parcel_id", &row.parcel_id)?;
        require_non_empty(dialect, "wkb_hex", &row.wkb_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "parcel_id",
                "hilbert_key_u32",
                "wkb_hex",
                "isobus_pgn",
                "vra_rate_ml_ha",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.parcel_id.clone()),
                SqlValue::Int64(row.hilbert_key_u32),
                SqlValue::Text(row.wkb_hex.clone()),
                SqlValue::Int64(row.isobus_pgn),
                SqlValue::Int64(row.vra_rate_ml_ha),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a Zero-Knowledge confidential nullifier spend row.
    pub fn insert_zk_confidential_nullifier_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedZkNullifierRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "nullifier_hex", &row.nullifier_hex)?;
        require_non_empty(dialect, "note_commitment_str", &row.note_commitment_str)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "nullifier_hex",
                "note_commitment_str",
                "fee_commitment_str",
                "ivms101_audit_tag_hex",
                "range_proof_bits",
                "settled_at_ms",
            ])
            .row([
                SqlValue::Text(row.nullifier_hex.clone()),
                SqlValue::Text(row.note_commitment_str.clone()),
                SqlValue::Text(row.fee_commitment_str.clone()),
                SqlValue::Text(row.ivms101_audit_tag_hex.clone()),
                SqlValue::Int64(row.range_proof_bits),
                SqlValue::Int64(row.settled_at_ms),
            ])
            .build()
    }

    /// Parameterized Hilbert-curve range scan retrieving spatial geofence parcels in `[min_key, max_key]`.
    pub fn select_hilbert_window_geofences_query(
        dialect: SqlDialect,
        table_name: &str,
        min_hilbert_key: i64,
        max_hilbert_key: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT parcel_id, hilbert_key_u32, wkb_hex, isobus_pgn, vra_rate_ml_ha, recorded_at_ms \
                 FROM {qt} WHERE hilbert_key_u32 >= {p1} AND hilbert_key_u32 <= {p2} \
                 ORDER BY hilbert_key_u32 ASC"
            ),
            params: vec![
                SqlValue::Int64(min_hilbert_key),
                SqlValue::Int64(max_hilbert_key),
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
    fn generates_idempotent_5g_slice_spatial_hilbert_and_zk_nullifier_ddl_for_all_six_sql_engines()
    {
        for dialect in ALL_DIALECTS {
            let d1 = Telco5gSpatialAndZkLedgerSqlCatalog::create_5g_snssai_slice_sessions_ddl(
                dialect,
                DEFAULT_5G_SNSSAI_SLICE_SESSIONS_TABLE,
            )
            .expect("d1");
            let d2 = Telco5gSpatialAndZkLedgerSqlCatalog::create_spatial_hilbert_geofences_ddl(
                dialect,
                DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE,
            )
            .expect("d2");
            let d3 = Telco5gSpatialAndZkLedgerSqlCatalog::create_zk_confidential_nullifiers_ddl(
                dialect,
                DEFAULT_ZK_CONFIDENTIAL_NULLIFIERS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("pdu_session_id") && d2.contains("hilbert_key_u32"));
            assert!(d3.contains("nullifier_hex"));
        }
    }

    #[test]
    fn parameterizes_5g_spatial_and_zk_queries_across_postgres_mssql_and_oracle() {
        let s_row = Persisted5gSliceSessionRow {
            pdu_session_id: "pdu-urllc-53".to_owned(),
            snssai_urn: "2-010203".to_owned(),
            ue_suci: "suci-0-214-07-0001-1-0-8899aabbccdd".to_owned(),
            five_qi: 82,
            allocated_gbr_kbps: 50_000,
            camara_qod_status: "AVAILABLE".to_owned(),
        };
        let q_pg = Telco5gSpatialAndZkLedgerSqlCatalog::insert_5g_slice_session_query(
            SqlDialect::Postgres,
            DEFAULT_5G_SNSSAI_SLICE_SESSIONS_TABLE,
            &s_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let g_row = PersistedSpatialGeofenceRow {
            parcel_id: "parcel-extremadura-01".to_owned(),
            hilbert_key_u32: 1_042_881_220,
            wkb_hex: "0101000000".to_owned(),
            isobus_pgn: 0x00CB00,
            vra_rate_ml_ha: 125_000,
            recorded_at_ms: 1_762_090_000_000,
        };
        let q_ms = Telco5gSpatialAndZkLedgerSqlCatalog::insert_spatial_hilbert_geofence_query(
            SqlDialect::Mssql,
            DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE,
            &g_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora = Telco5gSpatialAndZkLedgerSqlCatalog::select_hilbert_window_geofences_query(
            SqlDialect::Oracle,
            DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE,
            1_000_000,
            2_000_000,
        )
        .expect("oracle hilbert range scan");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_mandatory_fields() {
        assert!(
            Telco5gSpatialAndZkLedgerSqlCatalog::create_zk_confidential_nullifiers_ddl(
                SqlDialect::Postgres,
                "bad; DROP TABLE nullifiers;--"
            )
            .is_err()
        );
        let bad_zk = PersistedZkNullifierRow {
            nullifier_hex: "   ".to_owned(),
            note_commitment_str: "12345".to_owned(),
            fee_commitment_str: "678".to_owned(),
            ivms101_audit_tag_hex: "aa".to_owned(),
            range_proof_bits: 16,
            settled_at_ms: 1,
        };
        assert!(
            Telco5gSpatialAndZkLedgerSqlCatalog::insert_zk_confidential_nullifier_query(
                SqlDialect::Postgres,
                DEFAULT_ZK_CONFIDENTIAL_NULLIFIERS_TABLE,
                &bad_zk,
            )
            .is_err()
        );
    }
}
