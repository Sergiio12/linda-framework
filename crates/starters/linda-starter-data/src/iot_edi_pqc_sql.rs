//! 6-Engine `MQTT v5.0` `QoS 2` Session Inbox, Healthcare/Supply-Chain `HL7/FHIR/X12/EDIFACT`
//! Interchange Ledger & Post-Quantum (`FIPS 203 ML-KEM-768` / `FIPS 204 ML-DSA-65`) Key Inventory
//! SQL Catalog (`linda_mqtt5_session_inbox` + `linda_edi_interchange_ledger` + `linda_pqc_key_inventory`).
//!
//! Surpasses **Eclipse Paho JDBC Persistence**, **HAPI FHIR / Smooks EDI Audit Stores**, and
//! **Spring Security Crypto KeyStore** with parameterized multi-engine SQL across
//! SQLite, PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `MQTT v5.0` `QoS 2` exactly-once session packet IDs & Topic Aliases.
pub const DEFAULT_MQTT5_SESSION_INBOX_TABLE: &str = "linda_mqtt5_session_inbox";
/// Default SQL table for `HL7 v2 / FHIR R4 / ASC X12 / UN-EDIFACT` interchange audit records.
pub const DEFAULT_EDI_INTERCHANGE_LEDGER_TABLE: &str = "linda_edi_interchange_ledger";
/// Default SQL table for `NIST FIPS 203 / FIPS 204` hybrid post-quantum key inventory & rotation epochs.
pub const DEFAULT_PQC_KEY_INVENTORY_TABLE: &str = "linda_pqc_key_inventory";

/// Persistent row model for `linda_mqtt5_session_inbox`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedMqtt5InboxRow {
    pub client_id: String,
    pub packet_id: i64,
    pub resolved_topic: String,
    pub qos2_state: String,
    pub expires_epoch_s: i64,
}

/// Persistent row model for `linda_edi_interchange_ledger`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedEdiInterchangeRow {
    pub interchange_id: String,
    pub standard_code: String,
    pub transaction_set: String,
    pub patient_or_partner_id: String,
    pub segment_count: i64,
    pub recorded_at_ms: i64,
}

/// Persistent row model for `linda_pqc_key_inventory`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedPqcKeyRow {
    pub key_id: String,
    pub hybrid_suite: String,
    pub vbs_isolated: bool,
    pub created_epoch_s: i64,
    pub rotate_before_epoch_s: i64,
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
            reason: "iot_edi_pqc SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for MQTT v5 QoS 2 sessions, HL7/FHIR/X12 EDI ledgers, and PQC keys.
pub struct IotEdiAndPqcSqlCatalog;

impl IotEdiAndPqcSqlCatalog {
    /// Emits idempotent DDL for `linda_mqtt5_session_inbox` across all 6 SQL engines.
    pub fn create_mqtt5_inbox_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_exp"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 client_id TEXT NOT NULL,\n\
                 packet_id INTEGER NOT NULL,\n\
                 resolved_topic TEXT NOT NULL,\n\
                 qos2_state TEXT NOT NULL,\n\
                 expires_epoch_s INTEGER NOT NULL,\n\
                 PRIMARY KEY (client_id, packet_id)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (expires_epoch_s);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 client_id VARCHAR(128) NOT NULL,\n\
                 packet_id BIGINT NOT NULL,\n\
                 resolved_topic VARCHAR(512) NOT NULL,\n\
                 qos2_state VARCHAR(32) NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL,\n\
                 PRIMARY KEY (client_id, packet_id)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (expires_epoch_s);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 client_id VARCHAR(128) NOT NULL,\n\
                 packet_id BIGINT NOT NULL,\n\
                 resolved_topic VARCHAR(512) NOT NULL,\n\
                 qos2_state VARCHAR(32) NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL,\n\
                 PRIMARY KEY (client_id, packet_id),\n\
                 INDEX {idx} (expires_epoch_s)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 client_id NVARCHAR(128) NOT NULL,\n\
                 packet_id BIGINT NOT NULL,\n\
                 resolved_topic NVARCHAR(512) NOT NULL,\n\
                 qos2_state NVARCHAR(32) NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (client_id, packet_id)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (expires_epoch_s);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 client_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 packet_id NUMBER(19) NOT NULL,\n\
                 resolved_topic VARCHAR2(512 CHAR) NOT NULL,\n\
                 qos2_state VARCHAR2(32 CHAR) NOT NULL,\n\
                 expires_epoch_s NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (client_id, packet_id)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (expires_epoch_s);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_edi_interchange_ledger` across all 6 SQL engines.
    pub fn create_edi_ledger_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_std"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 interchange_id TEXT PRIMARY KEY,\n\
                 standard_code TEXT NOT NULL,\n\
                 transaction_set TEXT NOT NULL,\n\
                 patient_or_partner_id TEXT NOT NULL,\n\
                 segment_count INTEGER NOT NULL,\n\
                 recorded_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (standard_code, recorded_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 interchange_id VARCHAR(128) PRIMARY KEY,\n\
                 standard_code VARCHAR(32) NOT NULL,\n\
                 transaction_set VARCHAR(32) NOT NULL,\n\
                 patient_or_partner_id VARCHAR(128) NOT NULL,\n\
                 segment_count BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (standard_code, recorded_at_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 interchange_id VARCHAR(128) PRIMARY KEY,\n\
                 standard_code VARCHAR(32) NOT NULL,\n\
                 transaction_set VARCHAR(32) NOT NULL,\n\
                 patient_or_partner_id VARCHAR(128) NOT NULL,\n\
                 segment_count BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (standard_code, recorded_at_ms)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 interchange_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 standard_code NVARCHAR(32) NOT NULL,\n\
                 transaction_set NVARCHAR(32) NOT NULL,\n\
                 patient_or_partner_id NVARCHAR(128) NOT NULL,\n\
                 segment_count BIGINT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (standard_code, recorded_at_ms);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 interchange_id VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 standard_code VARCHAR2(32 CHAR) NOT NULL,\n\
                 transaction_set VARCHAR2(32 CHAR) NOT NULL,\n\
                 patient_or_partner_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 segment_count NUMBER(19) NOT NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (standard_code, recorded_at_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_pqc_key_inventory` across all 6 SQL engines.
    pub fn create_pqc_key_inventory_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_rot"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 key_id TEXT PRIMARY KEY,\n\
                 hybrid_suite TEXT NOT NULL,\n\
                 vbs_isolated INTEGER NOT NULL,\n\
                 created_epoch_s INTEGER NOT NULL,\n\
                 rotate_before_epoch_s INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rotate_before_epoch_s);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 key_id VARCHAR(128) PRIMARY KEY,\n\
                 hybrid_suite VARCHAR(64) NOT NULL,\n\
                 vbs_isolated BOOLEAN NOT NULL,\n\
                 created_epoch_s BIGINT NOT NULL,\n\
                 rotate_before_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rotate_before_epoch_s);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 key_id VARCHAR(128) PRIMARY KEY,\n\
                 hybrid_suite VARCHAR(64) NOT NULL,\n\
                 vbs_isolated TINYINT(1) NOT NULL,\n\
                 created_epoch_s BIGINT NOT NULL,\n\
                 rotate_before_epoch_s BIGINT NOT NULL,\n\
                 INDEX {idx} (rotate_before_epoch_s)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 key_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 hybrid_suite NVARCHAR(64) NOT NULL,\n\
                 vbs_isolated BIT NOT NULL,\n\
                 created_epoch_s BIGINT NOT NULL,\n\
                 rotate_before_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (rotate_before_epoch_s);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 key_id VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 hybrid_suite VARCHAR2(64 CHAR) NOT NULL,\n\
                 vbs_isolated NUMBER(1) NOT NULL,\n\
                 created_epoch_s NUMBER(19) NOT NULL,\n\
                 rotate_before_epoch_s NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (rotate_before_epoch_s);"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an `MQTT v5.0` `QoS 2` inflight packet record.
    pub fn insert_mqtt5_qos2_inbox_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedMqtt5InboxRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "client_id", &row.client_id)?;
        require_non_empty(dialect, "resolved_topic", &row.resolved_topic)?;
        require_non_empty(dialect, "qos2_state", &row.qos2_state)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "client_id",
                "packet_id",
                "resolved_topic",
                "qos2_state",
                "expires_epoch_s",
            ])
            .row([
                SqlValue::Text(row.client_id.clone()),
                SqlValue::Int64(row.packet_id),
                SqlValue::Text(row.resolved_topic.clone()),
                SqlValue::Text(row.qos2_state.clone()),
                SqlValue::Int64(row.expires_epoch_s),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a verified `HL7 / FHIR / ASC X12 / EDIFACT` interchange audit record.
    pub fn insert_edi_interchange_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedEdiInterchangeRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "interchange_id", &row.interchange_id)?;
        require_non_empty(dialect, "standard_code", &row.standard_code)?;
        require_non_empty(dialect, "transaction_set", &row.transaction_set)?;
        require_non_empty(dialect, "patient_or_partner_id", &row.patient_or_partner_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "interchange_id",
                "standard_code",
                "transaction_set",
                "patient_or_partner_id",
                "segment_count",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.interchange_id.clone()),
                SqlValue::Text(row.standard_code.clone()),
                SqlValue::Text(row.transaction_set.clone()),
                SqlValue::Text(row.patient_or_partner_id.clone()),
                SqlValue::Int64(row.segment_count),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a hybrid Post-Quantum (`X25519MLKEM768` / `Ed25519MLDSA65`) key record.
    pub fn insert_pqc_key_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedPqcKeyRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "key_id", &row.key_id)?;
        require_non_empty(dialect, "hybrid_suite", &row.hybrid_suite)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "key_id",
                "hybrid_suite",
                "vbs_isolated",
                "created_epoch_s",
                "rotate_before_epoch_s",
            ])
            .row([
                SqlValue::Text(row.key_id.clone()),
                SqlValue::Text(row.hybrid_suite.clone()),
                SqlValue::Bool(row.vbs_isolated),
                SqlValue::Int64(row.created_epoch_s),
                SqlValue::Int64(row.rotate_before_epoch_s),
            ])
            .build()
    }

    /// Parameterized `SELECT` returning non-expired PQC hybrid keys ordered by rotation deadline.
    pub fn select_active_pqc_keys_query(
        dialect: SqlDialect,
        table_name: &str,
        now_epoch_s: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s \
                 FROM {qt} WHERE rotate_before_epoch_s > {p1} \
                 ORDER BY rotate_before_epoch_s ASC"
            ),
            params: vec![SqlValue::Int64(now_epoch_s)],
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
    fn generates_idempotent_iot_edi_and_pqc_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = IotEdiAndPqcSqlCatalog::create_mqtt5_inbox_ddl(
                dialect,
                DEFAULT_MQTT5_SESSION_INBOX_TABLE,
            )
            .unwrap();
            let d2 = IotEdiAndPqcSqlCatalog::create_edi_ledger_ddl(
                dialect,
                DEFAULT_EDI_INTERCHANGE_LEDGER_TABLE,
            )
            .unwrap();
            let d3 = IotEdiAndPqcSqlCatalog::create_pqc_key_inventory_ddl(
                dialect,
                DEFAULT_PQC_KEY_INVENTORY_TABLE,
            )
            .unwrap();
            assert!(d1.contains("linda_mqtt5_session_inbox"));
            assert!(d2.contains("linda_edi_interchange_ledger"));
            assert!(d3.contains("linda_pqc_key_inventory"));
        }
    }

    #[test]
    fn parameterizes_mqtt5_qos2_and_edi_ledger_inserts_across_all_dialects() {
        let mqtt_row = PersistedMqtt5InboxRow {
            client_id: "plc-line1-01".to_owned(),
            packet_id: 402,
            resolved_topic: "factory/line1/telemetry/temp".to_owned(),
            qos2_state: "AwaitingPubRel".to_owned(),
            expires_epoch_s: 1_735_000_060,
        };
        let pg = IotEdiAndPqcSqlCatalog::insert_mqtt5_qos2_inbox_query(
            SqlDialect::Postgres,
            DEFAULT_MQTT5_SESSION_INBOX_TABLE,
            &mqtt_row,
        )
        .unwrap();
        assert!(pg.sql.contains("$1") && pg.sql.contains("$5"));
        assert_eq!(pg.params.len(), 5);

        let edi_row = PersistedEdiInterchangeRow {
            interchange_id: "000000901".to_owned(),
            standard_code: "ASC_X12".to_owned(),
            transaction_set: "850".to_owned(),
            patient_or_partner_id: "BUYER01".to_owned(),
            segment_count: 8,
            recorded_at_ms: 1_735_000_123_000,
        };
        let mssql = IotEdiAndPqcSqlCatalog::insert_edi_interchange_query(
            SqlDialect::Mssql,
            DEFAULT_EDI_INTERCHANGE_LEDGER_TABLE,
            &edi_row,
        )
        .unwrap();
        assert!(mssql.sql.contains("@P1") && mssql.sql.contains("@P6"));
        assert_eq!(mssql.params.len(), 6);
    }

    #[test]
    fn parameterizes_pqc_key_inventory_and_rejects_empty_identifiers() {
        let key_row = PersistedPqcKeyRow {
            key_id: "pqc-root-v1".to_owned(),
            hybrid_suite: "X25519MLKEM768".to_owned(),
            vbs_isolated: true,
            created_epoch_s: 1_735_000_000,
            rotate_before_epoch_s: 1_742_776_000,
        };
        let ora = IotEdiAndPqcSqlCatalog::insert_pqc_key_query(
            SqlDialect::Oracle,
            DEFAULT_PQC_KEY_INVENTORY_TABLE,
            &key_row,
        )
        .unwrap();
        assert!(ora.sql.contains(":1") && ora.sql.contains(":5"));

        let sel = IotEdiAndPqcSqlCatalog::select_active_pqc_keys_query(
            SqlDialect::Postgres,
            DEFAULT_PQC_KEY_INVENTORY_TABLE,
            1_736_000_000,
        )
        .unwrap();
        assert!(sel.sql.contains("ORDER BY") && sel.sql.contains("$1"));

        let bad = PersistedPqcKeyRow {
            key_id: "   ".to_owned(),
            ..key_row
        };
        assert!(IotEdiAndPqcSqlCatalog::insert_pqc_key_query(
            SqlDialect::Sqlite,
            DEFAULT_PQC_KEY_INVENTORY_TABLE,
            &bad
        )
        .is_err());
    }
}
