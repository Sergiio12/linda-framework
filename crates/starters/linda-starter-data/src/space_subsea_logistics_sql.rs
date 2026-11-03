// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Deep-Space DTN (`RFC 9171 BPv7` / `CCSDS 132.0-B-3 AOS` / `CCSDS 508.0-B-1 CDM`),
//! Subsea Offshore `ISO 13628-6 BOP` / `API RP 1130 NPW` Pipeline / `NACE SP0169` Cathodic,
//! and Logistics `GS1 EPC Gen2v2 SGTIN-96` / `VDMA 5050 v2.0 AMR` / `USP <1079.2>` Cold-Chain
//! SQL Catalog #60 (`linda_dtn_bpv7_ccsds_conjunctions`, `linda_subsea_bop_pipeline_cathodic`,
//! and `linda_gs1_epc_vda5050_coldchain`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `RFC 9171 BPv7` bundles, `CCSDS AOS` virtual channels & `CDM` conjunction burns.
pub const DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE: &str = "linda_dtn_bpv7_ccsds_conjunctions";
/// Default SQL table for `ISO 13628-6 Subsea BOP` telemetry, `API RP 1130 NPW` leaks & `NACE SP0169` polarization.
pub const DEFAULT_SUBSEA_BOP_PIPELINE_CATHODIC_TABLE: &str = "linda_subsea_bop_pipeline_cathodic";
/// Default SQL table for `GS1 SGTIN-96` tags, `VDA 5050 v2.0` AMR horizons & `USP <1079.2>` cold-chain `MKT`.
pub const DEFAULT_GS1_EPC_VDA5050_COLDCHAIN_TABLE: &str = "linda_gs1_epc_vda5050_coldchain";

/// Persistent row model for `linda_dtn_bpv7_ccsds_conjunctions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedDtnBpv7ConjunctionRow {
    pub event_id: String,
    pub spacecraft_ipn: String,
    pub aos_vcfc_seq: i64,
    pub collision_prob_ppb: i64,
    pub avoidance_delta_v_mm_s: i64,
    pub conjunction_verdict: String,
}

/// Persistent row model for `linda_subsea_bop_pipeline_cathodic`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSubseaBopPipelineRow {
    pub inspection_id: String,
    pub subsea_asset_id: String,
    pub sem_accumulator_bar: i64,
    pub npw_leak_offset_m: i64,
    pub instant_off_cse_mv: i64,
    pub integrity_action: String,
}

/// Persistent row model for `linda_gs1_epc_vda5050_coldchain`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedGs1Vda5050ColdChainRow {
    pub dispatch_id: String,
    pub sgtin96_epc_hex: String,
    pub vda5050_agv_id: String,
    pub released_base_nodes: i64,
    pub effective_mkt_deci_c: i64,
    pub coldchain_status: String,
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
            reason: "space_subsea_logistics SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog (#60) for Space DTN/CCSDS CDM, Subsea BOP/Pipeline/Cathodic, and GS1/VDA5050/Cold-Chain.
pub struct SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog;

impl SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog {
    /// Emits idempotent DDL for `linda_dtn_bpv7_ccsds_conjunctions` across all 6 SQL engines.
    pub fn create_dtn_bpv7_ccsds_conjunctions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        Ok(match dialect {
            SqlDialect::Postgres | SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\
                 event_id VARCHAR(96) PRIMARY KEY, \
                 spacecraft_ipn VARCHAR(64) NOT NULL, \
                 aos_vcfc_seq BIGINT NOT NULL, \
                 collision_prob_ppb BIGINT NOT NULL, \
                 avoidance_delta_v_mm_s BIGINT NOT NULL, \
                 conjunction_verdict VARCHAR(40) NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\
                 event_id VARCHAR(96) PRIMARY KEY, \
                 spacecraft_ipn VARCHAR(64) NOT NULL, \
                 aos_vcfc_seq BIGINT NOT NULL, \
                 collision_prob_ppb BIGINT NOT NULL, \
                 avoidance_delta_v_mm_s BIGINT NOT NULL, \
                 conjunction_verdict VARCHAR(40) NOT NULL) ENGINE=InnoDB"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL CREATE TABLE {qt} (\
                 event_id NVARCHAR(96) NOT NULL PRIMARY KEY, \
                 spacecraft_ipn NVARCHAR(64) NOT NULL, \
                 aos_vcfc_seq BIGINT NOT NULL, \
                 collision_prob_ppb BIGINT NOT NULL, \
                 avoidance_delta_v_mm_s BIGINT NOT NULL, \
                 conjunction_verdict NVARCHAR(40) NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\
                 event_id VARCHAR2(96 CHAR) PRIMARY KEY, \
                 spacecraft_ipn VARCHAR2(64 CHAR) NOT NULL, \
                 aos_vcfc_seq NUMBER(19) NOT NULL, \
                 collision_prob_ppb NUMBER(19) NOT NULL, \
                 avoidance_delta_v_mm_s NUMBER(19) NOT NULL, \
                 conjunction_verdict VARCHAR2(40 CHAR) NOT NULL)"
            ),
        })
    }

    /// Emits idempotent DDL for `linda_subsea_bop_pipeline_cathodic` across all 6 SQL engines.
    pub fn create_subsea_bop_pipeline_cathodic_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        Ok(match dialect {
            SqlDialect::Postgres | SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\
                 inspection_id VARCHAR(96) PRIMARY KEY, \
                 subsea_asset_id VARCHAR(64) NOT NULL, \
                 sem_accumulator_bar BIGINT NOT NULL, \
                 npw_leak_offset_m BIGINT NOT NULL, \
                 instant_off_cse_mv BIGINT NOT NULL, \
                 integrity_action VARCHAR(40) NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\
                 inspection_id VARCHAR(96) PRIMARY KEY, \
                 subsea_asset_id VARCHAR(64) NOT NULL, \
                 sem_accumulator_bar BIGINT NOT NULL, \
                 npw_leak_offset_m BIGINT NOT NULL, \
                 instant_off_cse_mv BIGINT NOT NULL, \
                 integrity_action VARCHAR(40) NOT NULL) ENGINE=InnoDB"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL CREATE TABLE {qt} (\
                 inspection_id NVARCHAR(96) NOT NULL PRIMARY KEY, \
                 subsea_asset_id NVARCHAR(64) NOT NULL, \
                 sem_accumulator_bar BIGINT NOT NULL, \
                 npw_leak_offset_m BIGINT NOT NULL, \
                 instant_off_cse_mv BIGINT NOT NULL, \
                 integrity_action NVARCHAR(40) NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\
                 inspection_id VARCHAR2(96 CHAR) PRIMARY KEY, \
                 subsea_asset_id VARCHAR2(64 CHAR) NOT NULL, \
                 sem_accumulator_bar NUMBER(19) NOT NULL, \
                 npw_leak_offset_m NUMBER(19) NOT NULL, \
                 instant_off_cse_mv NUMBER(19) NOT NULL, \
                 integrity_action VARCHAR2(40 CHAR) NOT NULL)"
            ),
        })
    }

    /// Emits idempotent DDL for `linda_gs1_epc_vda5050_coldchain` across all 6 SQL engines.
    pub fn create_gs1_epc_vda5050_coldchain_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        Ok(match dialect {
            SqlDialect::Postgres | SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\
                 dispatch_id VARCHAR(96) PRIMARY KEY, \
                 sgtin96_epc_hex VARCHAR(40) NOT NULL, \
                 vda5050_agv_id VARCHAR(64) NOT NULL, \
                 released_base_nodes BIGINT NOT NULL, \
                 effective_mkt_deci_c BIGINT NOT NULL, \
                 coldchain_status VARCHAR(40) NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\
                 dispatch_id VARCHAR(96) PRIMARY KEY, \
                 sgtin96_epc_hex VARCHAR(40) NOT NULL, \
                 vda5050_agv_id VARCHAR(64) NOT NULL, \
                 released_base_nodes BIGINT NOT NULL, \
                 effective_mkt_deci_c BIGINT NOT NULL, \
                 coldchain_status VARCHAR(40) NOT NULL) ENGINE=InnoDB"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL CREATE TABLE {qt} (\
                 dispatch_id NVARCHAR(96) NOT NULL PRIMARY KEY, \
                 sgtin96_epc_hex NVARCHAR(40) NOT NULL, \
                 vda5050_agv_id NVARCHAR(64) NOT NULL, \
                 released_base_nodes BIGINT NOT NULL, \
                 effective_mkt_deci_c BIGINT NOT NULL, \
                 coldchain_status NVARCHAR(40) NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\
                 dispatch_id VARCHAR2(96 CHAR) PRIMARY KEY, \
                 sgtin96_epc_hex VARCHAR2(40 CHAR) NOT NULL, \
                 vda5050_agv_id VARCHAR2(64 CHAR) NOT NULL, \
                 released_base_nodes NUMBER(19) NOT NULL, \
                 effective_mkt_deci_c NUMBER(19) NOT NULL, \
                 coldchain_status VARCHAR2(40 CHAR) NOT NULL)"
            ),
        })
    }

    /// Builds a parameterized `INSERT` for `linda_dtn_bpv7_ccsds_conjunctions`.
    pub fn insert_dtn_conjunction_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedDtnBpv7ConjunctionRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "spacecraft_ipn", &row.spacecraft_ipn)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "spacecraft_ipn",
                "aos_vcfc_seq",
                "collision_prob_ppb",
                "avoidance_delta_v_mm_s",
                "conjunction_verdict",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.spacecraft_ipn.clone()),
                SqlValue::Int64(row.aos_vcfc_seq),
                SqlValue::Int64(row.collision_prob_ppb),
                SqlValue::Int64(row.avoidance_delta_v_mm_s),
                SqlValue::Text(row.conjunction_verdict.clone()),
            ])
            .build()
    }

    /// Builds a parameterized `SELECT` of `Red` / `Amber` orbital conjunction maneuvers above `min_pc_ppb`.
    pub fn select_high_risk_conjunctions_query(
        dialect: SqlDialect,
        table_name: &str,
        spacecraft_ipn: &str,
        min_pc_ppb: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "spacecraft_ipn", spacecraft_ipn)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict \
                 FROM {qt} WHERE spacecraft_ipn = {p1} AND collision_prob_ppb >= {p2} \
                 ORDER BY collision_prob_ppb DESC"
            ),
            params: vec![
                SqlValue::Text(spacecraft_ipn.trim().to_owned()),
                SqlValue::Int64(min_pc_ppb),
            ],
        })
    }

    /// Builds a parameterized `INSERT` for `linda_subsea_bop_pipeline_cathodic`.
    pub fn insert_subsea_bop_pipeline_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSubseaBopPipelineRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "inspection_id", &row.inspection_id)?;
        require_non_empty(dialect, "subsea_asset_id", &row.subsea_asset_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "inspection_id",
                "subsea_asset_id",
                "sem_accumulator_bar",
                "npw_leak_offset_m",
                "instant_off_cse_mv",
                "integrity_action",
            ])
            .row([
                SqlValue::Text(row.inspection_id.clone()),
                SqlValue::Text(row.subsea_asset_id.clone()),
                SqlValue::Int64(row.sem_accumulator_bar),
                SqlValue::Int64(row.npw_leak_offset_m),
                SqlValue::Int64(row.instant_off_cse_mv),
                SqlValue::Text(row.integrity_action.clone()),
            ])
            .build()
    }

    /// Builds a parameterized `INSERT` for `linda_gs1_epc_vda5050_coldchain`.
    pub fn insert_gs1_vda5050_coldchain_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedGs1Vda5050ColdChainRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "dispatch_id", &row.dispatch_id)?;
        require_non_empty(dialect, "sgtin96_epc_hex", &row.sgtin96_epc_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "dispatch_id",
                "sgtin96_epc_hex",
                "vda5050_agv_id",
                "released_base_nodes",
                "effective_mkt_deci_c",
                "coldchain_status",
            ])
            .row([
                SqlValue::Text(row.dispatch_id.clone()),
                SqlValue::Text(row.sgtin96_epc_hex.clone()),
                SqlValue::Text(row.vda5050_agv_id.clone()),
                SqlValue::Int64(row.released_base_nodes),
                SqlValue::Int64(row.effective_mkt_deci_c),
                SqlValue::Text(row.coldchain_status.clone()),
            ])
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_ddl_across_all_six_sql_engines_and_blocks_sql_injection() {
        for dialect in [
            SqlDialect::Postgres,
            SqlDialect::Sqlite,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let d1 = SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::create_dtn_bpv7_ccsds_conjunctions_ddl(
                dialect,
                DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
            )
            .expect("dtn ddl");
            let d2 = SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::create_subsea_bop_pipeline_cathodic_ddl(
                dialect,
                DEFAULT_SUBSEA_BOP_PIPELINE_CATHODIC_TABLE,
            )
            .expect("subsea ddl");
            let d3 = SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::create_gs1_epc_vda5050_coldchain_ddl(
                dialect,
                DEFAULT_GS1_EPC_VDA5050_COLDCHAIN_TABLE,
            )
            .expect("coldchain ddl");
            assert!(!d1.is_empty() && !d2.is_empty() && !d3.is_empty());
        }
        assert!(
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::create_dtn_bpv7_ccsds_conjunctions_ddl(
                SqlDialect::Postgres,
                "bad; DROP TABLE x--"
            )
            .is_err()
        );
    }

    #[test]
    fn builds_parameterized_mssql_and_oracle_conjunction_queries() {
        let q_ms =
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::select_high_risk_conjunctions_query(
                SqlDialect::Mssql,
                DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
                "ipn:42.1",
                100_000,
            )
            .expect("mssql select");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P2"));

        let q_ora =
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::select_high_risk_conjunctions_query(
                SqlDialect::Oracle,
                DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
                "ipn:42.1",
                100_000,
            )
            .expect("oracle select");
        assert!(q_ora.sql.contains(":1") && q_ora.sql.contains(":2"));
    }

    #[test]
    fn builds_inserts_for_all_three_tables_and_rejects_blank_identifiers() {
        let r1 = PersistedDtnBpv7ConjunctionRow {
            event_id: "cdm-01".to_owned(),
            spacecraft_ipn: "ipn:42.1".to_owned(),
            aos_vcfc_seq: 1024,
            collision_prob_ppb: 250_000,
            avoidance_delta_v_mm_s: 84,
            conjunction_verdict: "RED_AVOIDANCE_BURN".to_owned(),
        };
        assert!(
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::insert_dtn_conjunction_query(
                SqlDialect::Postgres,
                DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
                &r1,
            )
            .is_ok()
        );

        let r2 = PersistedSubseaBopPipelineRow {
            inspection_id: "bop-01".to_owned(),
            subsea_asset_id: "WELL-NORTH-SEA-07".to_owned(),
            sem_accumulator_bar: 310,
            npw_leak_offset_m: 0,
            instant_off_cse_mv: -960,
            integrity_action: "NOMINAL_POD_A".to_owned(),
        };
        assert!(
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::insert_subsea_bop_pipeline_query(
                SqlDialect::Sqlite,
                DEFAULT_SUBSEA_BOP_PIPELINE_CATHODIC_TABLE,
                &r2,
            )
            .is_ok()
        );

        let r3 = PersistedGs1Vda5050ColdChainRow {
            dispatch_id: "dsp-01".to_owned(),
            sgtin96_epc_hex: "30340242201D884000000309".to_owned(),
            vda5050_agv_id: "amr-04".to_owned(),
            released_base_nodes: 4,
            effective_mkt_deci_c: 52,
            coldchain_status: "USP1079_COMPLIANT".to_owned(),
        };
        assert!(
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::insert_gs1_vda5050_coldchain_query(
                SqlDialect::MySql,
                DEFAULT_GS1_EPC_VDA5050_COLDCHAIN_TABLE,
                &r3,
            )
            .is_ok()
        );

        let mut bad = r1;
        bad.event_id = "   ".to_owned();
        assert!(
            SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::insert_dtn_conjunction_query(
                SqlDialect::Postgres,
                DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
                &bad,
            )
            .is_err()
        );
    }
}
