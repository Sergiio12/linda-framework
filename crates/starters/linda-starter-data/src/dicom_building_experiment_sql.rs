// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Medical Imaging PACS (`NEMA DICOM PS3.5/PS3.10/PS3.15 HIPAA Safe-Harbor`),
//! Smart Building Automation (`ASHRAE 135 BACnet/IP` + `CSA Matter 1.3` + `KNXnet/IP`), and
//! Causal Experimentation (`CNCF OpenFeature v1.x` + `CUPED` + `mSPRT`)
//! SQL Catalog (`linda_dicom_pacs_instances` + `linda_bacnet_matter_commands` + `linda_cuped_experiment_exposures`).
//!
//! Surpasses **dcm4chee PACS Archive JDBC**, **Niagara/BACnet SQL Historians**, and
//! **Eppo/Statsig Warehouse Assignment Tables** with parameterized multi-engine SQL across
//! SQLite, PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`),
//! with zero production panics.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for HIPAA Safe-Harbor de-identified DICOM PACS SOP instances.
pub const DEFAULT_DICOM_PACS_INSTANCES_TABLE: &str = "linda_dicom_pacs_instances";
/// Default SQL table for `BACnet/IP` Priority-16 & `Matter 1.3` fabric command audits.
pub const DEFAULT_BACNET_MATTER_COMMANDS_TABLE: &str = "linda_bacnet_matter_commands";
/// Default SQL table for `OpenFeature` mutual-exclusion & `CUPED` / `mSPRT` experiment exposures.
pub const DEFAULT_CUPED_EXPERIMENT_EXPOSURES_TABLE: &str = "linda_cuped_experiment_exposures";

/// Persistent row model for `linda_dicom_pacs_instances`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedDicomPacsInstanceRow {
    pub sop_instance_uid: String,
    pub study_instance_uid: String,
    pub patient_pseudonym: String,
    pub modality: String,
    pub shifted_study_date: String,
    pub deid_digest_hex: String,
}

/// Persistent row model for `linda_bacnet_matter_commands`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedBacnetMatterCommandRow {
    pub command_id: String,
    pub point_object_id: String,
    pub priority_level: i64,
    pub winning_setpoint_centi_c: i64,
    pub matter_fabric_node_id: i64,
    pub recorded_at_ms: i64,
}

/// Persistent row model for `linda_cuped_experiment_exposures`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedCupedExperimentExposureRow {
    pub exposure_id: String,
    pub experiment_key: String,
    pub variant_name: String,
    pub targeting_bucket_bps: i64,
    pub pre_covariate_milli: i64,
    pub post_metric_milli: i64,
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
            reason: "dicom_building_experiment SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for DICOM PACS instances, BACnet/Matter commands, and CUPED exposures.
pub struct DicomBuildingAndExperimentSqlCatalog;

impl DicomBuildingAndExperimentSqlCatalog {
    /// Emits idempotent DDL for `linda_dicom_pacs_instances` across all 6 SQL engines.
    pub fn create_dicom_pacs_instances_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_study_mod"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 sop_instance_uid TEXT PRIMARY KEY,\n\
                 study_instance_uid TEXT NOT NULL,\n\
                 patient_pseudonym TEXT NOT NULL,\n\
                 modality TEXT NOT NULL,\n\
                 shifted_study_date TEXT NOT NULL,\n\
                 deid_digest_hex TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (study_instance_uid, modality);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 sop_instance_uid VARCHAR(128) PRIMARY KEY,\n\
                 study_instance_uid VARCHAR(128) NOT NULL,\n\
                 patient_pseudonym VARCHAR(64) NOT NULL,\n\
                 modality VARCHAR(16) NOT NULL,\n\
                 shifted_study_date VARCHAR(16) NOT NULL,\n\
                 deid_digest_hex VARCHAR(64) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (study_instance_uid, modality);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 sop_instance_uid VARCHAR(128) PRIMARY KEY,\n\
                 study_instance_uid VARCHAR(128) NOT NULL,\n\
                 patient_pseudonym VARCHAR(64) NOT NULL,\n\
                 modality VARCHAR(16) NOT NULL,\n\
                 shifted_study_date VARCHAR(16) NOT NULL,\n\
                 deid_digest_hex VARCHAR(64) NOT NULL,\n\
                 INDEX {idx} (study_instance_uid, modality)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 sop_instance_uid NVARCHAR(128) PRIMARY KEY,\n\
                 study_instance_uid NVARCHAR(128) NOT NULL,\n\
                 patient_pseudonym NVARCHAR(64) NOT NULL,\n\
                 modality NVARCHAR(16) NOT NULL,\n\
                 shifted_study_date NVARCHAR(16) NOT NULL,\n\
                 deid_digest_hex NVARCHAR(64) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 sop_instance_uid VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 study_instance_uid VARCHAR2(128 CHAR) NOT NULL,\n\
                 patient_pseudonym VARCHAR2(64 CHAR) NOT NULL,\n\
                 modality VARCHAR2(16 CHAR) NOT NULL,\n\
                 shifted_study_date VARCHAR2(16 CHAR) NOT NULL,\n\
                 deid_digest_hex VARCHAR2(64 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_bacnet_matter_commands` across all 6 SQL engines.
    pub fn create_bacnet_matter_commands_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 command_id TEXT PRIMARY KEY,\n\
                 point_object_id TEXT NOT NULL,\n\
                 priority_level INTEGER NOT NULL,\n\
                 winning_setpoint_centi_c INTEGER NOT NULL,\n\
                 matter_fabric_node_id INTEGER NOT NULL,\n\
                 recorded_at_ms INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 command_id VARCHAR(64) PRIMARY KEY,\n\
                 point_object_id VARCHAR(128) NOT NULL,\n\
                 priority_level BIGINT NOT NULL,\n\
                 winning_setpoint_centi_c BIGINT NOT NULL,\n\
                 matter_fabric_node_id BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 command_id VARCHAR(64) PRIMARY KEY,\n\
                 point_object_id VARCHAR(128) NOT NULL,\n\
                 priority_level BIGINT NOT NULL,\n\
                 winning_setpoint_centi_c BIGINT NOT NULL,\n\
                 matter_fabric_node_id BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 command_id NVARCHAR(64) PRIMARY KEY,\n\
                 point_object_id NVARCHAR(128) NOT NULL,\n\
                 priority_level BIGINT NOT NULL,\n\
                 winning_setpoint_centi_c BIGINT NOT NULL,\n\
                 matter_fabric_node_id BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 command_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 point_object_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 priority_level NUMBER(19) NOT NULL,\n\
                 winning_setpoint_centi_c NUMBER(19) NOT NULL,\n\
                 matter_fabric_node_id NUMBER(19) NOT NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_cuped_experiment_exposures` across all 6 SQL engines.
    pub fn create_cuped_experiment_exposures_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 exposure_id TEXT PRIMARY KEY,\n\
                 experiment_key TEXT NOT NULL,\n\
                 variant_name TEXT NOT NULL,\n\
                 targeting_bucket_bps INTEGER NOT NULL,\n\
                 pre_covariate_milli INTEGER NOT NULL,\n\
                 post_metric_milli INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 exposure_id VARCHAR(64) PRIMARY KEY,\n\
                 experiment_key VARCHAR(128) NOT NULL,\n\
                 variant_name VARCHAR(64) NOT NULL,\n\
                 targeting_bucket_bps BIGINT NOT NULL,\n\
                 pre_covariate_milli BIGINT NOT NULL,\n\
                 post_metric_milli BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 exposure_id VARCHAR(64) PRIMARY KEY,\n\
                 experiment_key VARCHAR(128) NOT NULL,\n\
                 variant_name VARCHAR(64) NOT NULL,\n\
                 targeting_bucket_bps BIGINT NOT NULL,\n\
                 pre_covariate_milli BIGINT NOT NULL,\n\
                 post_metric_milli BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 exposure_id NVARCHAR(64) PRIMARY KEY,\n\
                 experiment_key NVARCHAR(128) NOT NULL,\n\
                 variant_name NVARCHAR(64) NOT NULL,\n\
                 targeting_bucket_bps BIGINT NOT NULL,\n\
                 pre_covariate_milli BIGINT NOT NULL,\n\
                 post_metric_milli BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 exposure_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 experiment_key VARCHAR2(128 CHAR) NOT NULL,\n\
                 variant_name VARCHAR2(64 CHAR) NOT NULL,\n\
                 targeting_bucket_bps NUMBER(19) NOT NULL,\n\
                 pre_covariate_milli NUMBER(19) NOT NULL,\n\
                 post_metric_milli NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a HIPAA Safe-Harbor de-identified DICOM PACS SOP instance.
    pub fn insert_dicom_pacs_instance_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedDicomPacsInstanceRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "sop_instance_uid", &row.sop_instance_uid)?;
        require_non_empty(dialect, "study_instance_uid", &row.study_instance_uid)?;
        require_non_empty(dialect, "patient_pseudonym", &row.patient_pseudonym)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "sop_instance_uid",
                "study_instance_uid",
                "patient_pseudonym",
                "modality",
                "shifted_study_date",
                "deid_digest_hex",
            ])
            .row([
                SqlValue::Text(row.sop_instance_uid.clone()),
                SqlValue::Text(row.study_instance_uid.clone()),
                SqlValue::Text(row.patient_pseudonym.clone()),
                SqlValue::Text(row.modality.clone()),
                SqlValue::Text(row.shifted_study_date.clone()),
                SqlValue::Text(row.deid_digest_hex.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a BACnet/IP Priority-16 & Matter 1.3 command audit record.
    pub fn insert_bacnet_matter_command_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedBacnetMatterCommandRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "command_id", &row.command_id)?;
        require_non_empty(dialect, "point_object_id", &row.point_object_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "command_id",
                "point_object_id",
                "priority_level",
                "winning_setpoint_centi_c",
                "matter_fabric_node_id",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.command_id.clone()),
                SqlValue::Text(row.point_object_id.clone()),
                SqlValue::Int64(row.priority_level),
                SqlValue::Int64(row.winning_setpoint_centi_c),
                SqlValue::Int64(row.matter_fabric_node_id),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an OpenFeature & CUPED / mSPRT causal experiment exposure.
    pub fn insert_cuped_experiment_exposure_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedCupedExperimentExposureRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "exposure_id", &row.exposure_id)?;
        require_non_empty(dialect, "experiment_key", &row.experiment_key)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "exposure_id",
                "experiment_key",
                "variant_name",
                "targeting_bucket_bps",
                "pre_covariate_milli",
                "post_metric_milli",
            ])
            .row([
                SqlValue::Text(row.exposure_id.clone()),
                SqlValue::Text(row.experiment_key.clone()),
                SqlValue::Text(row.variant_name.clone()),
                SqlValue::Int64(row.targeting_bucket_bps),
                SqlValue::Int64(row.pre_covariate_milli),
                SqlValue::Int64(row.post_metric_milli),
            ])
            .build()
    }

    /// Parameterized `SELECT` scanning de-identified DICOM SOP instances by `study_instance_uid` and `modality`.
    pub fn select_dicom_study_instances_query(
        dialect: SqlDialect,
        table_name: &str,
        study_instance_uid: &str,
        modality: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "study_instance_uid", study_instance_uid)?;
        require_non_empty(dialect, "modality", modality)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT sop_instance_uid, study_instance_uid, patient_pseudonym, modality, shifted_study_date, deid_digest_hex \
                 FROM {qt} WHERE study_instance_uid = {p1} AND modality = {p2} \
                 ORDER BY sop_instance_uid ASC"
            ),
            params: vec![
                SqlValue::Text(study_instance_uid.trim().to_owned()),
                SqlValue::Text(modality.trim().to_owned()),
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
    fn generates_idempotent_dicom_bacnet_matter_and_cuped_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = DicomBuildingAndExperimentSqlCatalog::create_dicom_pacs_instances_ddl(
                dialect,
                DEFAULT_DICOM_PACS_INSTANCES_TABLE,
            )
            .unwrap();
            let d2 = DicomBuildingAndExperimentSqlCatalog::create_bacnet_matter_commands_ddl(
                dialect,
                DEFAULT_BACNET_MATTER_COMMANDS_TABLE,
            )
            .unwrap();
            let d3 = DicomBuildingAndExperimentSqlCatalog::create_cuped_experiment_exposures_ddl(
                dialect,
                DEFAULT_CUPED_EXPERIMENT_EXPOSURES_TABLE,
            )
            .unwrap();
            assert!(d1.contains("linda_dicom_pacs_instances"));
            assert!(d2.contains("linda_bacnet_matter_commands"));
            assert!(d3.contains("linda_cuped_experiment_exposures"));
        }
    }

    #[test]
    fn parameterizes_dicom_bacnet_and_cuped_inserts_across_postgres_mssql_and_oracle() {
        let dicom_row = PersistedDicomPacsInstanceRow {
            sop_instance_uid: "2.25.12345678901234567890".to_owned(),
            study_instance_uid: "2.25.98765432109876543210".to_owned(),
            patient_pseudonym: "ANON-9F8E7D6C5B4A3210".to_owned(),
            modality: "MR".to_owned(),
            shifted_study_date: "20260703".to_owned(),
            deid_digest_hex: "a".repeat(64),
        };
        let pg = DicomBuildingAndExperimentSqlCatalog::insert_dicom_pacs_instance_query(
            SqlDialect::Postgres,
            DEFAULT_DICOM_PACS_INSTANCES_TABLE,
            &dicom_row,
        )
        .unwrap();
        assert!(pg.sql.contains("$1") && pg.sql.contains("$6"));

        let bacnet_row = PersistedBacnetMatterCommandRow {
            command_id: "cmd-ahu-01-life-safety".to_owned(),
            point_object_id: "AO:401:ChilledWaterValve".to_owned(),
            priority_level: 1,
            winning_setpoint_centi_c: 0,
            matter_fabric_node_id: 0x0001_0042,
            recorded_at_ms: 1_761_950_000_000,
        };
        let mssql = DicomBuildingAndExperimentSqlCatalog::insert_bacnet_matter_command_query(
            SqlDialect::Mssql,
            DEFAULT_BACNET_MATTER_COMMANDS_TABLE,
            &bacnet_row,
        )
        .unwrap();
        assert!(mssql.sql.contains("@P1") && mssql.sql.contains("@P6"));

        let cuped_row = PersistedCupedExperimentExposureRow {
            exposure_id: "exp-chk-00091".to_owned(),
            experiment_key: "checkout_one_click_v50".to_owned(),
            variant_name: "treatment".to_owned(),
            targeting_bucket_bps: 3_420,
            pre_covariate_milli: 12_500,
            post_metric_milli: 14_200,
        };
        let ora = DicomBuildingAndExperimentSqlCatalog::insert_cuped_experiment_exposure_query(
            SqlDialect::Oracle,
            DEFAULT_CUPED_EXPERIMENT_EXPOSURES_TABLE,
            &cuped_row,
        )
        .unwrap();
        assert!(ora.sql.contains(":1") && ora.sql.contains(":6"));
    }

    #[test]
    fn parameterizes_dicom_study_scan_and_rejects_sql_injection_or_empty_fields() {
        let q = DicomBuildingAndExperimentSqlCatalog::select_dicom_study_instances_query(
            SqlDialect::Oracle,
            DEFAULT_DICOM_PACS_INSTANCES_TABLE,
            "2.25.98765432109876543210",
            "CT",
        )
        .unwrap();
        assert!(q.sql.contains(":1") && q.sql.contains(":2"));
        assert_eq!(
            q.params,
            vec![
                SqlValue::Text("2.25.98765432109876543210".to_owned()),
                SqlValue::Text("CT".to_owned()),
            ]
        );

        assert!(
            DicomBuildingAndExperimentSqlCatalog::select_dicom_study_instances_query(
                SqlDialect::Postgres,
                "bad; DROP TABLE pacs--",
                "2.25.1",
                "CT",
            )
            .is_err()
        );

        let empty_row = PersistedDicomPacsInstanceRow {
            sop_instance_uid: "   ".to_owned(),
            study_instance_uid: "2.25.1".to_owned(),
            patient_pseudonym: "ANON-1".to_owned(),
            modality: "CT".to_owned(),
            shifted_study_date: "20260703".to_owned(),
            deid_digest_hex: "b".repeat(64),
        };
        assert!(
            DicomBuildingAndExperimentSqlCatalog::insert_dicom_pacs_instance_query(
                SqlDialect::Sqlite,
                DEFAULT_DICOM_PACS_INSTANCES_TABLE,
                &empty_row,
            )
            .is_err()
        );
    }
}
