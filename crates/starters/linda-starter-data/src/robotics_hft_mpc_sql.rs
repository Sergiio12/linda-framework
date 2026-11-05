// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Autonomous Robotics (`OMG DDS-RTPS v2.5` + `ROS 2 SROS2`),
//! Ultra-Low-Latency Electronic Markets (`FIX SBE v2.0` + `ITCH/OUCH 5.0` + `L3 LOB`), and
//! Privacy-Preserving Cryptographic Analytics (`OPRF PSI` + `k-Server PIR` + `Additive MPC`)
//! SQL Catalog (`linda_dds_rtps_qos_events` + `linda_sbe_lob_executions` + `linda_mpc_psi_cohort_audits`).
//!
//! Surpasses **RTI Connext Recording Service JDBC**, **Chronicle/QuestDB Trade Ledgers**, and
//! **Spring Confidential Analytics** with parameterized multi-engine SQL across SQLite,
//! PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`),
//! with zero production panics.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `OMG DDS-RTPS v2.5` & `ROS 2` QoS deadline/gap telemetry events.
pub const DEFAULT_DDS_RTPS_QOS_EVENTS_TABLE: &str = "linda_dds_rtps_qos_events";
/// Default SQL table for `FIX SBE v2.0` & deterministic Price-Time `L3 LOB` execution reports.
pub const DEFAULT_SBE_LOB_EXECUTIONS_TABLE: &str = "linda_sbe_lob_executions";
/// Default SQL table for `OPRF PSI` `k-anonymity` cohort & `Additive MPC` audit commitments.
pub const DEFAULT_MPC_PSI_COHORT_AUDITS_TABLE: &str = "linda_mpc_psi_cohort_audits";

/// Persistent row model for `linda_dds_rtps_qos_events`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedDdsRtpsQosRow {
    pub event_id: String,
    pub domain_id: i64,
    pub topic_name: String,
    pub writer_seq_num: i64,
    pub gap_count: i64,
    pub deadline_missed: i64,
}

/// Persistent row model for `linda_sbe_lob_executions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSbeLobExecutionRow {
    pub execution_id: String,
    pub symbol: String,
    pub order_id: i64,
    pub filled_qty: i64,
    pub cancelled_stp_qty: i64,
    pub vwap_ticks: i64,
}

/// Persistent row model for `linda_mpc_psi_cohort_audits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedMpcPsiCohortRow {
    pub audit_commitment_hex: String,
    pub study_id: String,
    pub required_k_threshold: i64,
    pub intersection_cardinality: i64,
    pub aggregate_value_sum: i64,
    pub recorded_at_ms: i64,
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
            reason: "robotics_hft_mpc SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for DDS-RTPS robotics QoS, SBE/L3 LOB executions, and MPC/PSI cohort audits.
pub struct RoboticsHftAndMpcPrivacySqlCatalog;

impl RoboticsHftAndMpcPrivacySqlCatalog {
    /// Emits idempotent DDL for `linda_dds_rtps_qos_events` across all 6 SQL engines.
    pub fn create_dds_rtps_qos_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_domain_seq"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 domain_id INTEGER NOT NULL,\n\
                 topic_name TEXT NOT NULL,\n\
                 writer_seq_num INTEGER NOT NULL,\n\
                 gap_count INTEGER NOT NULL,\n\
                 deadline_missed INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (domain_id, writer_seq_num);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(64) PRIMARY KEY,\n\
                 domain_id BIGINT NOT NULL,\n\
                 topic_name VARCHAR(255) NOT NULL,\n\
                 writer_seq_num BIGINT NOT NULL,\n\
                 gap_count BIGINT NOT NULL,\n\
                 deadline_missed BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (domain_id, writer_seq_num);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(64) PRIMARY KEY,\n\
                 domain_id BIGINT NOT NULL,\n\
                 topic_name VARCHAR(255) NOT NULL,\n\
                 writer_seq_num BIGINT NOT NULL,\n\
                 gap_count BIGINT NOT NULL,\n\
                 deadline_missed BIGINT NOT NULL,\n\
                 INDEX {idx} (domain_id, writer_seq_num)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(64) PRIMARY KEY,\n\
                 domain_id BIGINT NOT NULL,\n\
                 topic_name NVARCHAR(255) NOT NULL,\n\
                 writer_seq_num BIGINT NOT NULL,\n\
                 gap_count BIGINT NOT NULL,\n\
                 deadline_missed BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 domain_id NUMBER(19) NOT NULL,\n\
                 topic_name VARCHAR2(255 CHAR) NOT NULL,\n\
                 writer_seq_num NUMBER(19) NOT NULL,\n\
                 gap_count NUMBER(19) NOT NULL,\n\
                 deadline_missed NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_sbe_lob_executions` across all 6 SQL engines.
    pub fn create_sbe_lob_executions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 execution_id TEXT PRIMARY KEY,\n\
                 symbol TEXT NOT NULL,\n\
                 order_id INTEGER NOT NULL,\n\
                 filled_qty INTEGER NOT NULL,\n\
                 cancelled_stp_qty INTEGER NOT NULL,\n\
                 vwap_ticks INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 execution_id VARCHAR(64) PRIMARY KEY,\n\
                 symbol VARCHAR(32) NOT NULL,\n\
                 order_id BIGINT NOT NULL,\n\
                 filled_qty BIGINT NOT NULL,\n\
                 cancelled_stp_qty BIGINT NOT NULL,\n\
                 vwap_ticks BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 execution_id VARCHAR(64) PRIMARY KEY,\n\
                 symbol VARCHAR(32) NOT NULL,\n\
                 order_id BIGINT NOT NULL,\n\
                 filled_qty BIGINT NOT NULL,\n\
                 cancelled_stp_qty BIGINT NOT NULL,\n\
                 vwap_ticks BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 execution_id NVARCHAR(64) PRIMARY KEY,\n\
                 symbol NVARCHAR(32) NOT NULL,\n\
                 order_id BIGINT NOT NULL,\n\
                 filled_qty BIGINT NOT NULL,\n\
                 cancelled_stp_qty BIGINT NOT NULL,\n\
                 vwap_ticks BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 execution_id VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 symbol VARCHAR2(32 CHAR) NOT NULL,\n\
                 order_id NUMBER(19) NOT NULL,\n\
                 filled_qty NUMBER(19) NOT NULL,\n\
                 cancelled_stp_qty NUMBER(19) NOT NULL,\n\
                 vwap_ticks NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_mpc_psi_cohort_audits` across all 6 SQL engines.
    pub fn create_mpc_psi_cohort_audits_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 audit_commitment_hex TEXT PRIMARY KEY,\n\
                 study_id TEXT NOT NULL,\n\
                 required_k_threshold INTEGER NOT NULL,\n\
                 intersection_cardinality INTEGER NOT NULL,\n\
                 aggregate_value_sum INTEGER NOT NULL,\n\
                 recorded_at_ms INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 audit_commitment_hex VARCHAR(64) PRIMARY KEY,\n\
                 study_id VARCHAR(96) NOT NULL,\n\
                 required_k_threshold BIGINT NOT NULL,\n\
                 intersection_cardinality BIGINT NOT NULL,\n\
                 aggregate_value_sum BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 audit_commitment_hex VARCHAR(64) PRIMARY KEY,\n\
                 study_id VARCHAR(96) NOT NULL,\n\
                 required_k_threshold BIGINT NOT NULL,\n\
                 intersection_cardinality BIGINT NOT NULL,\n\
                 aggregate_value_sum BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 audit_commitment_hex NVARCHAR(64) PRIMARY KEY,\n\
                 study_id NVARCHAR(96) NOT NULL,\n\
                 required_k_threshold BIGINT NOT NULL,\n\
                 intersection_cardinality BIGINT NOT NULL,\n\
                 aggregate_value_sum BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 audit_commitment_hex VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 study_id VARCHAR2(96 CHAR) NOT NULL,\n\
                 required_k_threshold NUMBER(19) NOT NULL,\n\
                 intersection_cardinality NUMBER(19) NOT NULL,\n\
                 aggregate_value_sum NUMBER(19) NOT NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a DDS-RTPS v2.5 / ROS 2 QoS supervision event.
    pub fn insert_dds_rtps_qos_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedDdsRtpsQosRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "topic_name", &row.topic_name)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "domain_id",
                "topic_name",
                "writer_seq_num",
                "gap_count",
                "deadline_missed",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Int64(row.domain_id),
                SqlValue::Text(row.topic_name.clone()),
                SqlValue::Int64(row.writer_seq_num),
                SqlValue::Int64(row.gap_count),
                SqlValue::Int64(row.deadline_missed),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an SBE v2.0 / deterministic L3 LOB execution report.
    pub fn insert_sbe_lob_execution_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSbeLobExecutionRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "execution_id", &row.execution_id)?;
        require_non_empty(dialect, "symbol", &row.symbol)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "execution_id",
                "symbol",
                "order_id",
                "filled_qty",
                "cancelled_stp_qty",
                "vwap_ticks",
            ])
            .row([
                SqlValue::Text(row.execution_id.clone()),
                SqlValue::Text(row.symbol.clone()),
                SqlValue::Int64(row.order_id),
                SqlValue::Int64(row.filled_qty),
                SqlValue::Int64(row.cancelled_stp_qty),
                SqlValue::Int64(row.vwap_ticks),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an OPRF PSI `k-anonymity` cohort & Additive MPC audit receipt.
    pub fn insert_mpc_psi_cohort_audit_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedMpcPsiCohortRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "audit_commitment_hex", &row.audit_commitment_hex)?;
        require_non_empty(dialect, "study_id", &row.study_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "audit_commitment_hex",
                "study_id",
                "required_k_threshold",
                "intersection_cardinality",
                "aggregate_value_sum",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.audit_commitment_hex.clone()),
                SqlValue::Text(row.study_id.clone()),
                SqlValue::Int64(row.required_k_threshold),
                SqlValue::Int64(row.intersection_cardinality),
                SqlValue::Int64(row.aggregate_value_sum),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Parameterized `SELECT` scanning L3 LOB executions for `symbol` with `filled_qty >= min_filled_qty`.
    pub fn select_filled_lob_executions_query(
        dialect: SqlDialect,
        table_name: &str,
        symbol: &str,
        min_filled_qty: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "symbol", symbol)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT execution_id, symbol, order_id, filled_qty, cancelled_stp_qty, vwap_ticks \
                 FROM {qt} WHERE symbol = {p1} AND filled_qty >= {p2} \
                 ORDER BY order_id ASC"
            ),
            params: vec![
                SqlValue::Text(symbol.trim().to_owned()),
                SqlValue::Int64(min_filled_qty),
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
    fn generates_idempotent_dds_rtps_sbe_lob_and_mpc_psi_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = RoboticsHftAndMpcPrivacySqlCatalog::create_dds_rtps_qos_events_ddl(
                dialect,
                DEFAULT_DDS_RTPS_QOS_EVENTS_TABLE,
            )
            .unwrap();
            let d2 = RoboticsHftAndMpcPrivacySqlCatalog::create_sbe_lob_executions_ddl(
                dialect,
                DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
            )
            .unwrap();
            let d3 = RoboticsHftAndMpcPrivacySqlCatalog::create_mpc_psi_cohort_audits_ddl(
                dialect,
                DEFAULT_MPC_PSI_COHORT_AUDITS_TABLE,
            )
            .unwrap();
            assert!(d1.contains("linda_dds_rtps_qos_events"));
            assert!(d2.contains("linda_sbe_lob_executions"));
            assert!(d3.contains("linda_mpc_psi_cohort_audits"));
        }
    }

    #[test]
    fn parameterizes_dds_sbe_lob_and_mpc_psi_inserts_across_postgres_mssql_and_oracle() {
        let dds_row = PersistedDdsRtpsQosRow {
            event_id: "dds-dom42-seq5".to_owned(),
            domain_id: 42,
            topic_name: "rt/joint_trajectory/cmd".to_owned(),
            writer_seq_num: 5,
            gap_count: 2,
            deadline_missed: 1,
        };
        let pg = RoboticsHftAndMpcPrivacySqlCatalog::insert_dds_rtps_qos_event_query(
            SqlDialect::Postgres,
            DEFAULT_DDS_RTPS_QOS_EVENTS_TABLE,
            &dds_row,
        )
        .unwrap();
        assert!(pg.sql.contains("$1") && pg.sql.contains("$6"));

        let lob_row = PersistedSbeLobExecutionRow {
            execution_id: "exec-nvda-6".to_owned(),
            symbol: "NVDA".to_owned(),
            order_id: 6,
            filled_qty: 200,
            cancelled_stp_qty: 50,
            vwap_ticks: 1_005_000,
        };
        let mssql = RoboticsHftAndMpcPrivacySqlCatalog::insert_sbe_lob_execution_query(
            SqlDialect::Mssql,
            DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
            &lob_row,
        )
        .unwrap();
        assert!(mssql.sql.contains("@P1") && mssql.sql.contains("@P6"));

        let psi_row = PersistedMpcPsiCohortRow {
            audit_commitment_hex: "c".repeat(64),
            study_id: "cross-bank-aml-wave49".to_owned(),
            required_k_threshold: 5,
            intersection_cardinality: 12,
            aggregate_value_sum: 450_000,
            recorded_at_ms: 1_761_900_000_000,
        };
        let ora = RoboticsHftAndMpcPrivacySqlCatalog::insert_mpc_psi_cohort_audit_query(
            SqlDialect::Oracle,
            DEFAULT_MPC_PSI_COHORT_AUDITS_TABLE,
            &psi_row,
        )
        .unwrap();
        assert!(ora.sql.contains(":1") && ora.sql.contains(":6"));
    }

    #[test]
    fn parameterizes_lob_execution_scan_and_rejects_sql_injection_or_empty_fields() {
        let q = RoboticsHftAndMpcPrivacySqlCatalog::select_filled_lob_executions_query(
            SqlDialect::Oracle,
            DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
            "NVDA",
            100,
        )
        .unwrap();
        assert!(q.sql.contains(":1") && q.sql.contains(":2"));
        assert_eq!(
            q.params,
            vec![SqlValue::Text("NVDA".to_owned()), SqlValue::Int64(100)]
        );

        assert!(
            RoboticsHftAndMpcPrivacySqlCatalog::select_filled_lob_executions_query(
                SqlDialect::Postgres,
                "bad; DROP TABLE lob--",
                "NVDA",
                100,
            )
            .is_err()
        );

        let empty_row = PersistedSbeLobExecutionRow {
            execution_id: "   ".to_owned(),
            symbol: "NVDA".to_owned(),
            order_id: 1,
            filled_qty: 10,
            cancelled_stp_qty: 0,
            vwap_ticks: 100,
        };
        assert!(
            RoboticsHftAndMpcPrivacySqlCatalog::insert_sbe_lob_execution_query(
                SqlDialect::Sqlite,
                DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
                &empty_row,
            )
            .is_err()
        );
    }
}
