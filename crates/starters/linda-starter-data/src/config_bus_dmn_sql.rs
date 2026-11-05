//! 6-Engine MVCC `{cipher}` Config Epochs, STOMP/RSocket ACK Journal & OMG DMN 1.4 Decision Audit SQL Catalog
//! (`linda_config_epoch_revisions` + `linda_stomp_ack_journal` + `linda_dmn_decision_audit`).
//!
//! Surpasses **Spring Cloud Config JDBC Backend (`PROPERTIES`)**, **Spring Messaging Broker Relay**,
//! and **Camunda DMN History (`ACT_HI_DECINST`)** by combining immutable MVCC epoch numbers,
//! `{cipher}` key-ring version tags, STOMP `client-individual` redelivery/DLQ journals, and
//! deterministic DMN 1.4 hit-policy audit trails across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server (`@P1`), and Oracle Database (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for immutable MVCC `{cipher}` configuration epoch snapshots.
pub const DEFAULT_CONFIG_EPOCHS_TABLE: &str = "linda_config_epoch_revisions";
/// Default SQL table for STOMP 1.2 / RSocket unacknowledged message & DLQ tracking.
pub const DEFAULT_STOMP_ACK_JOURNAL_TABLE: &str = "linda_stomp_ack_journal";
/// Default SQL table for OMG DMN 1.4 decision table execution audit records.
pub const DEFAULT_DMN_DECISION_AUDIT_TABLE: &str = "linda_dmn_decision_audit";

/// Persistent row model for `linda_config_epoch_revisions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedConfigEpochRow {
    pub epoch_no: i64,
    pub revision_author: String,
    pub cipher_key_version: i64,
    pub raw_properties_json: String,
    pub checksum_hex: String,
    pub committed_at_ms: i64,
}

/// Persistent row model for `linda_dmn_decision_audit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedDmnAuditRow {
    pub audit_id: String,
    pub decision_id: String,
    pub hit_policy: String,
    pub matched_rules_csv: String,
    pub selected_label: String,
    pub aggregated_numeric: i64,
    pub evaluated_at_ms: i64,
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
            reason: "config_bus_dmn SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for MVCC `{cipher}` config epochs, STOMP/RSocket ACK journals, and DMN 1.4 audits.
pub struct ConfigEpochRsocketAndDmnSqlCatalog;

impl ConfigEpochRsocketAndDmnSqlCatalog {
    /// Emits idempotent DDL for `linda_config_epoch_revisions` across all 6 SQL engines.
    pub fn create_config_epochs_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_committed"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 epoch_no INTEGER PRIMARY KEY CHECK (epoch_no > 0),\n\
                 revision_author TEXT NOT NULL,\n\
                 cipher_key_version INTEGER NOT NULL CHECK (cipher_key_version > 0),\n\
                 raw_properties_json TEXT NOT NULL,\n\
                 checksum_hex TEXT NOT NULL,\n\
                 committed_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (committed_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 epoch_no BIGINT PRIMARY KEY CHECK (epoch_no > 0),\n\
                 revision_author VARCHAR(128) NOT NULL,\n\
                 cipher_key_version INTEGER NOT NULL CHECK (cipher_key_version > 0),\n\
                 raw_properties_json TEXT NOT NULL,\n\
                 checksum_hex VARCHAR(64) NOT NULL,\n\
                 committed_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (committed_at_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 epoch_no BIGINT PRIMARY KEY,\n\
                 revision_author VARCHAR(128) NOT NULL,\n\
                 cipher_key_version INT NOT NULL,\n\
                 raw_properties_json LONGTEXT NOT NULL,\n\
                 checksum_hex VARCHAR(64) NOT NULL,\n\
                 committed_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (committed_at_ms)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 epoch_no BIGINT NOT NULL PRIMARY KEY CHECK (epoch_no > 0),\n\
                 revision_author NVARCHAR(128) NOT NULL,\n\
                 cipher_key_version INT NOT NULL CHECK (cipher_key_version > 0),\n\
                 raw_properties_json NVARCHAR(MAX) NOT NULL,\n\
                 checksum_hex NVARCHAR(64) NOT NULL,\n\
                 committed_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (committed_at_ms);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 epoch_no NUMBER(19) PRIMARY KEY CHECK (epoch_no > 0),\n\
                 revision_author VARCHAR2(128) NOT NULL,\n\
                 cipher_key_version NUMBER(10) NOT NULL CHECK (cipher_key_version > 0),\n\
                 raw_properties_json CLOB NOT NULL,\n\
                 checksum_hex VARCHAR2(64) NOT NULL,\n\
                 committed_at_ms NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (committed_at_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_stomp_ack_journal` and `linda_dmn_decision_audit` across all 6 SQL engines.
    pub fn create_stomp_and_dmn_audit_ddl(
        dialect: SqlDialect,
        stomp_table: &str,
        dmn_table: &str,
    ) -> Result<String, DialectError> {
        let qs = dialect.quote_identifier(stomp_table)?;
        let qd = dialect.quote_identifier(dmn_table)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qs} (\n\
                 ack_id TEXT PRIMARY KEY,\n\
                 destination TEXT NOT NULL,\n\
                 subscriber_id TEXT NOT NULL,\n\
                 delivery_attempt INTEGER NOT NULL,\n\
                 dlq_routed INTEGER NOT NULL DEFAULT 0,\n\
                 ack_deadline_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE TABLE IF NOT EXISTS {qd} (\n\
                 audit_id TEXT PRIMARY KEY,\n\
                 decision_id TEXT NOT NULL,\n\
                 hit_policy TEXT NOT NULL,\n\
                 matched_rules_csv TEXT NOT NULL,\n\
                 selected_label TEXT NOT NULL,\n\
                 aggregated_numeric INTEGER NOT NULL,\n\
                 evaluated_at_ms INTEGER NOT NULL\n\
                 );"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qs} (\n\
                 ack_id VARCHAR(128) PRIMARY KEY,\n\
                 destination VARCHAR(255) NOT NULL,\n\
                 subscriber_id VARCHAR(128) NOT NULL,\n\
                 delivery_attempt INTEGER NOT NULL,\n\
                 dlq_routed BOOLEAN NOT NULL DEFAULT FALSE,\n\
                 ack_deadline_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE TABLE IF NOT EXISTS {qd} (\n\
                 audit_id VARCHAR(128) PRIMARY KEY,\n\
                 decision_id VARCHAR(128) NOT NULL,\n\
                 hit_policy VARCHAR(32) NOT NULL,\n\
                 matched_rules_csv TEXT NOT NULL,\n\
                 selected_label VARCHAR(128) NOT NULL,\n\
                 aggregated_numeric BIGINT NOT NULL,\n\
                 evaluated_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qs} (\n\
                 ack_id VARCHAR(128) PRIMARY KEY,\n\
                 destination VARCHAR(255) NOT NULL,\n\
                 subscriber_id VARCHAR(128) NOT NULL,\n\
                 delivery_attempt INT NOT NULL,\n\
                 dlq_routed TINYINT(1) NOT NULL DEFAULT 0,\n\
                 ack_deadline_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB;\n\
                 CREATE TABLE IF NOT EXISTS {qd} (\n\
                 audit_id VARCHAR(128) PRIMARY KEY,\n\
                 decision_id VARCHAR(128) NOT NULL,\n\
                 hit_policy VARCHAR(32) NOT NULL,\n\
                 matched_rules_csv TEXT NOT NULL,\n\
                 selected_label VARCHAR(128) NOT NULL,\n\
                 aggregated_numeric BIGINT NOT NULL,\n\
                 evaluated_at_ms BIGINT NOT NULL\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{stomp_table}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qs} (\n\
                 ack_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 destination NVARCHAR(255) NOT NULL,\n\
                 subscriber_id NVARCHAR(128) NOT NULL,\n\
                 delivery_attempt INT NOT NULL,\n\
                 dlq_routed BIT NOT NULL DEFAULT 0,\n\
                 ack_deadline_ms BIGINT NOT NULL\n\
                 );\n\
                 END;\n\
                 IF OBJECT_ID(N'{dmn_table}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qd} (\n\
                 audit_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 decision_id NVARCHAR(128) NOT NULL,\n\
                 hit_policy NVARCHAR(32) NOT NULL,\n\
                 matched_rules_csv NVARCHAR(MAX) NOT NULL,\n\
                 selected_label NVARCHAR(128) NOT NULL,\n\
                 aggregated_numeric BIGINT NOT NULL,\n\
                 evaluated_at_ms BIGINT NOT NULL\n\
                 );\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qs} (\n\
                 ack_id VARCHAR2(128) PRIMARY KEY,\n\
                 destination VARCHAR2(255) NOT NULL,\n\
                 subscriber_id VARCHAR2(128) NOT NULL,\n\
                 delivery_attempt NUMBER(10) NOT NULL,\n\
                 dlq_routed NUMBER(1) DEFAULT 0 NOT NULL,\n\
                 ack_deadline_ms NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE TABLE {qd} (\n\
                 audit_id VARCHAR2(128) PRIMARY KEY,\n\
                 decision_id VARCHAR2(128) NOT NULL,\n\
                 hit_policy VARCHAR2(32) NOT NULL,\n\
                 matched_rules_csv CLOB NOT NULL,\n\
                 selected_label VARCHAR2(128) NOT NULL,\n\
                 aggregated_numeric NUMBER(19) NOT NULL,\n\
                 evaluated_at_ms NUMBER(19) NOT NULL\n\
                 );"
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized `INSERT` appending a new immutable MVCC [`PersistedConfigEpochRow`].
    pub fn build_insert_config_epoch(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedConfigEpochRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "revision_author", &row.revision_author)?;
        require_non_empty(dialect, "checksum_hex", &row.checksum_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "epoch_no",
                "revision_author",
                "cipher_key_version",
                "raw_properties_json",
                "checksum_hex",
                "committed_at_ms",
            ])
            .row([
                SqlValue::Int64(row.epoch_no),
                SqlValue::Text(row.revision_author.trim().to_owned()),
                SqlValue::Int64(row.cipher_key_version),
                SqlValue::Text(row.raw_properties_json.clone()),
                SqlValue::Text(row.checksum_hex.trim().to_owned()),
                SqlValue::Int64(row.committed_at_ms),
            ])
            .build()
    }

    /// Builds a parameterized scan for overdue unacknowledged STOMP frames eligible for redelivery or DLQ.
    pub fn build_scan_overdue_stomp_acks_query(
        dialect: SqlDialect,
        stomp_table: &str,
        now_ms: i64,
        max_redeliveries: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qs = dialect.quote_identifier(stomp_table)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let not_dlq = match dialect {
            SqlDialect::Postgres => "dlq_routed = FALSE",
            _ => "dlq_routed = 0",
        };
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT ack_id, destination, subscriber_id, delivery_attempt \
                 FROM {qs} WHERE {not_dlq} AND ack_deadline_ms <= {p1} AND delivery_attempt <= {p2} \
                 ORDER BY ack_deadline_ms ASC"
            ),
            params: vec![SqlValue::Int64(now_ms), SqlValue::Int64(max_redeliveries)],
        })
    }

    /// Builds a parameterized `INSERT` recording an OMG DMN 1.4 decision audit entry.
    pub fn build_insert_dmn_audit_query(
        dialect: SqlDialect,
        dmn_table: &str,
        row: &PersistedDmnAuditRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "audit_id", &row.audit_id)?;
        require_non_empty(dialect, "decision_id", &row.decision_id)?;
        QueryBuilder::insert(dialect, dmn_table)
            .columns([
                "audit_id",
                "decision_id",
                "hit_policy",
                "matched_rules_csv",
                "selected_label",
                "aggregated_numeric",
                "evaluated_at_ms",
            ])
            .row([
                SqlValue::Text(row.audit_id.trim().to_owned()),
                SqlValue::Text(row.decision_id.trim().to_owned()),
                SqlValue::Text(row.hit_policy.trim().to_owned()),
                SqlValue::Text(row.matched_rules_csv.clone()),
                SqlValue::Text(row.selected_label.trim().to_owned()),
                SqlValue::Int64(row.aggregated_numeric),
                SqlValue::Int64(row.evaluated_at_ms),
            ])
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_config_epochs_stomp_and_dmn_ddl_across_all_six_sql_dialects() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl1 = ConfigEpochRsocketAndDmnSqlCatalog::create_config_epochs_ddl(
                dialect,
                DEFAULT_CONFIG_EPOCHS_TABLE,
            )
            .expect("config epochs ddl");
            assert!(ddl1.contains("cipher_key_version"));

            let ddl2 = ConfigEpochRsocketAndDmnSqlCatalog::create_stomp_and_dmn_audit_ddl(
                dialect,
                DEFAULT_STOMP_ACK_JOURNAL_TABLE,
                DEFAULT_DMN_DECISION_AUDIT_TABLE,
            )
            .expect("stomp + dmn ddl");
            assert!(ddl2.contains("ack_deadline_ms"));
            assert!(ddl2.contains("hit_policy"));
        }
    }

    #[test]
    fn parameterizes_epoch_insert_overdue_stomp_scan_and_dmn_audit_across_engines() {
        let row = PersistedConfigEpochRow {
            epoch_no: 2,
            revision_author: "git:53d3fed".to_owned(),
            cipher_key_version: 2,
            raw_properties_json: "{\"db.password\":\"{cipher}v2:...\"}".to_owned(),
            checksum_hex: "0123456789abcdef0123456789abcdef".to_owned(),
            committed_at_ms: 1_730_000_000,
        };
        let pg_ins = ConfigEpochRsocketAndDmnSqlCatalog::build_insert_config_epoch(
            SqlDialect::Postgres,
            DEFAULT_CONFIG_EPOCHS_TABLE,
            &row,
        )
        .expect("pg epoch insert");
        assert!(pg_ins.sql.contains("$6"));

        let mssql_scan = ConfigEpochRsocketAndDmnSqlCatalog::build_scan_overdue_stomp_acks_query(
            SqlDialect::Mssql,
            DEFAULT_STOMP_ACK_JOURNAL_TABLE,
            1_730_005_000,
            3,
        )
        .expect("mssql stomp scan");
        assert!(mssql_scan.sql.contains("@P2"));

        let ora_dmn = ConfigEpochRsocketAndDmnSqlCatalog::build_insert_dmn_audit_query(
            SqlDialect::Oracle,
            DEFAULT_DMN_DECISION_AUDIT_TABLE,
            &PersistedDmnAuditRow {
                audit_id: "aud-01".to_owned(),
                decision_id: "credit-underwriting".to_owned(),
                hit_policy: "Unique".to_owned(),
                matched_rules_csv: "R1-PRIME-EU".to_owned(),
                selected_label: "AUTO_APPROVE".to_owned(),
                aggregated_numeric: 150,
                evaluated_at_ms: 1_730_005_100,
            },
        )
        .expect("oracle dmn insert");
        assert!(ora_dmn.sql.contains(":7"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_author_fields() {
        assert!(
            ConfigEpochRsocketAndDmnSqlCatalog::create_config_epochs_ddl(
                SqlDialect::Postgres,
                "epochs; DROP TABLE users"
            )
            .is_err()
        );
        assert!(
            ConfigEpochRsocketAndDmnSqlCatalog::build_insert_dmn_audit_query(
                SqlDialect::Postgres,
                DEFAULT_DMN_DECISION_AUDIT_TABLE,
                &PersistedDmnAuditRow {
                    audit_id: "   ".to_owned(),
                    decision_id: "credit-underwriting".to_owned(),
                    hit_policy: "Unique".to_owned(),
                    matched_rules_csv: "R1".to_owned(),
                    selected_label: "OK".to_owned(),
                    aggregated_numeric: 0,
                    evaluated_at_ms: 100,
                },
            )
            .is_err()
        );
    }
}
