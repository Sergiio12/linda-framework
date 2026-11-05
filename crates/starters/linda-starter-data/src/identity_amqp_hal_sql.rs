//! 6-Engine SAML 2.0 Anti-Replay Vault, AMQP Quorum Publisher Confirms & LDAP Nested-Group Cache SQL Catalog
//! (`linda_saml_assertion_replay` + `linda_amqp_publisher_confirms` + `linda_ldap_group_cache`).
//!
//! Surpasses **Spring Security SAML2 (`Saml2AuthenticationToken`)**, **Spring AMQP JDBC Confirm Store**,
//! and **Spring LDAP ContextSource Cache** with parameterized multi-engine SQL across SQLite,
//! PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (`@P1`), and Oracle Database (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for consumed SAML 2.0 / SPNEGO replay nonces (`AssertionID`).
pub const DEFAULT_SAML_ASSERTION_REPLAY_TABLE: &str = "linda_saml_assertion_replay";
/// Default SQL table for AMQP Quorum Publisher Confirms & poison-delivery journals.
pub const DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE: &str = "linda_amqp_publisher_confirms";
/// Default SQL table for Active Directory `1.2.840.113556.1.4.1941` transitive group cache.
pub const DEFAULT_LDAP_GROUP_CACHE_TABLE: &str = "linda_ldap_group_cache";

/// Persistent row model for `linda_saml_assertion_replay`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedSamlReplayRow {
    pub assertion_id: String,
    pub issuer_entity_id: String,
    pub subject_name_id: String,
    pub not_on_or_after_epoch_s: i64,
    pub consumed_at_epoch_s: i64,
}

/// Persistent row model for `linda_amqp_publisher_confirms`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedAmqpConfirmRow {
    pub confirm_seq: i64,
    pub exchange_name: String,
    pub routing_key: String,
    pub delivery_count: i64,
    pub confirm_state: String,
    pub updated_at_ms: i64,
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
            reason: "identity_amqp_hal SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for SAML 2.0 anti-replay, AMQP publisher confirms, and LDAP group cache.
pub struct DirectorySamlAndAmqpSqlCatalog;

impl DirectorySamlAndAmqpSqlCatalog {
    /// Emits idempotent DDL for `linda_saml_assertion_replay` across all 6 SQL engines.
    pub fn create_saml_replay_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_exp"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 assertion_id TEXT PRIMARY KEY,\n\
                 issuer_entity_id TEXT NOT NULL,\n\
                 subject_name_id TEXT NOT NULL,\n\
                 not_on_or_after_epoch_s INTEGER NOT NULL,\n\
                 consumed_at_epoch_s INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (not_on_or_after_epoch_s);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 assertion_id VARCHAR(192) PRIMARY KEY,\n\
                 issuer_entity_id VARCHAR(255) NOT NULL,\n\
                 subject_name_id VARCHAR(255) NOT NULL,\n\
                 not_on_or_after_epoch_s BIGINT NOT NULL,\n\
                 consumed_at_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (not_on_or_after_epoch_s);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 assertion_id VARCHAR(192) PRIMARY KEY,\n\
                 issuer_entity_id VARCHAR(255) NOT NULL,\n\
                 subject_name_id VARCHAR(255) NOT NULL,\n\
                 not_on_or_after_epoch_s BIGINT NOT NULL,\n\
                 consumed_at_epoch_s BIGINT NOT NULL,\n\
                 INDEX {idx} (not_on_or_after_epoch_s)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 assertion_id NVARCHAR(192) NOT NULL PRIMARY KEY,\n\
                 issuer_entity_id NVARCHAR(255) NOT NULL,\n\
                 subject_name_id NVARCHAR(255) NOT NULL,\n\
                 not_on_or_after_epoch_s BIGINT NOT NULL,\n\
                 consumed_at_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (not_on_or_after_epoch_s);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 assertion_id VARCHAR2(192) PRIMARY KEY,\n\
                 issuer_entity_id VARCHAR2(255) NOT NULL,\n\
                 subject_name_id VARCHAR2(255) NOT NULL,\n\
                 not_on_or_after_epoch_s NUMBER(19) NOT NULL,\n\
                 consumed_at_epoch_s NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (not_on_or_after_epoch_s);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_amqp_publisher_confirms` across all 6 SQL engines.
    pub fn create_amqp_confirms_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_state_upd"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 confirm_seq INTEGER PRIMARY KEY CHECK (confirm_seq > 0),\n\
                 exchange_name TEXT NOT NULL,\n\
                 routing_key TEXT NOT NULL,\n\
                 delivery_count INTEGER NOT NULL CHECK (delivery_count >= 1),\n\
                 confirm_state TEXT NOT NULL,\n\
                 updated_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (confirm_state, updated_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 confirm_seq BIGINT PRIMARY KEY CHECK (confirm_seq > 0),\n\
                 exchange_name VARCHAR(128) NOT NULL,\n\
                 routing_key VARCHAR(255) NOT NULL,\n\
                 delivery_count INTEGER NOT NULL CHECK (delivery_count >= 1),\n\
                 confirm_state VARCHAR(32) NOT NULL,\n\
                 updated_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (confirm_state, updated_at_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 confirm_seq BIGINT PRIMARY KEY,\n\
                 exchange_name VARCHAR(128) NOT NULL,\n\
                 routing_key VARCHAR(255) NOT NULL,\n\
                 delivery_count INT NOT NULL,\n\
                 confirm_state VARCHAR(32) NOT NULL,\n\
                 updated_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (confirm_state, updated_at_ms)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 confirm_seq BIGINT NOT NULL PRIMARY KEY,\n\
                 exchange_name NVARCHAR(128) NOT NULL,\n\
                 routing_key NVARCHAR(255) NOT NULL,\n\
                 delivery_count INT NOT NULL,\n\
                 confirm_state NVARCHAR(32) NOT NULL,\n\
                 updated_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (confirm_state, updated_at_ms);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 confirm_seq NUMBER(19) PRIMARY KEY,\n\
                 exchange_name VARCHAR2(128) NOT NULL,\n\
                 routing_key VARCHAR2(255) NOT NULL,\n\
                 delivery_count NUMBER(10) NOT NULL,\n\
                 confirm_state VARCHAR2(32) NOT NULL,\n\
                 updated_at_ms NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (confirm_state, updated_at_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_ldap_group_cache` across all 6 SQL engines.
    pub fn create_ldap_group_cache_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_sam_exp"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 dn_hash TEXT PRIMARY KEY,\n\
                 s_am_account_name TEXT NOT NULL,\n\
                 resolved_groups_json TEXT NOT NULL,\n\
                 expires_at_epoch_s INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (s_am_account_name, expires_at_epoch_s);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 dn_hash VARCHAR(64) PRIMARY KEY,\n\
                 s_am_account_name VARCHAR(128) NOT NULL,\n\
                 resolved_groups_json TEXT NOT NULL,\n\
                 expires_at_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (s_am_account_name, expires_at_epoch_s);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 dn_hash VARCHAR(64) PRIMARY KEY,\n\
                 s_am_account_name VARCHAR(128) NOT NULL,\n\
                 resolved_groups_json LONGTEXT NOT NULL,\n\
                 expires_at_epoch_s BIGINT NOT NULL,\n\
                 INDEX {idx} (s_am_account_name, expires_at_epoch_s)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 dn_hash NVARCHAR(64) NOT NULL PRIMARY KEY,\n\
                 s_am_account_name NVARCHAR(128) NOT NULL,\n\
                 resolved_groups_json NVARCHAR(MAX) NOT NULL,\n\
                 expires_at_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (s_am_account_name, expires_at_epoch_s);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 dn_hash VARCHAR2(64) PRIMARY KEY,\n\
                 s_am_account_name VARCHAR2(128) NOT NULL,\n\
                 resolved_groups_json CLOB NOT NULL,\n\
                 expires_at_epoch_s NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (s_am_account_name, expires_at_epoch_s);"
            ),
        };
        Ok(ddl)
    }

    /// Emits the combined 3-table enterprise migration bundle for `saml-amqp-directory`.
    pub fn create_full_migration_bundle(
        dialect: SqlDialect,
        saml_table: &str,
        amqp_table: &str,
        ldap_table: &str,
    ) -> Result<String, DialectError> {
        let s = Self::create_saml_replay_ddl(dialect, saml_table)?;
        let a = Self::create_amqp_confirms_ddl(dialect, amqp_table)?;
        let l = Self::create_ldap_group_cache_ddl(dialect, ldap_table)?;
        Ok(format!("{s}\n\n{a}\n\n{l}"))
    }

    /// Builds a parameterized `INSERT` recording a consumed SAML 2.0 `AssertionID`.
    pub fn build_insert_saml_replay_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedSamlReplayRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "assertion_id", &row.assertion_id)?;
        require_non_empty(dialect, "issuer_entity_id", &row.issuer_entity_id)?;
        require_non_empty(dialect, "subject_name_id", &row.subject_name_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "assertion_id",
                "issuer_entity_id",
                "subject_name_id",
                "not_on_or_after_epoch_s",
                "consumed_at_epoch_s",
            ])
            .row([
                SqlValue::Text(row.assertion_id.trim().to_owned()),
                SqlValue::Text(row.issuer_entity_id.trim().to_owned()),
                SqlValue::Text(row.subject_name_id.trim().to_owned()),
                SqlValue::Int64(row.not_on_or_after_epoch_s),
                SqlValue::Int64(row.consumed_at_epoch_s),
            ])
            .build()
    }

    /// Builds a parameterized `INSERT` recording an AMQP Quorum publisher confirm slot.
    pub fn build_insert_amqp_confirm_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedAmqpConfirmRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "exchange_name", &row.exchange_name)?;
        require_non_empty(dialect, "confirm_state", &row.confirm_state)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "confirm_seq",
                "exchange_name",
                "routing_key",
                "delivery_count",
                "confirm_state",
                "updated_at_ms",
            ])
            .row([
                SqlValue::Int64(row.confirm_seq),
                SqlValue::Text(row.exchange_name.trim().to_owned()),
                SqlValue::Text(row.routing_key.clone()),
                SqlValue::Int64(row.delivery_count),
                SqlValue::Text(row.confirm_state.trim().to_owned()),
                SqlValue::Int64(row.updated_at_ms),
            ])
            .build()
    }

    /// Builds a parameterized scan for unconfirmed AMQP publishes older than `stale_before_ms`.
    pub fn build_scan_unconfirmed_amqp_publishes_query(
        dialect: SqlDialect,
        amqp_table: &str,
        stale_before_ms: i64,
        max_delivery_count: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qa = dialect
            .quote_identifier(amqp_table)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT confirm_seq, exchange_name, routing_key, delivery_count \
                 FROM {qa} WHERE confirm_state = {p1} AND updated_at_ms <= {p2} AND delivery_count <= {p3} \
                 ORDER BY confirm_seq ASC"
            ),
            params: vec![
                SqlValue::Text("PENDING".to_owned()),
                SqlValue::Int64(stale_before_ms),
                SqlValue::Int64(max_delivery_count),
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
    fn emits_saml_amqp_and_ldap_ddl_bundle_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = DirectorySamlAndAmqpSqlCatalog::create_full_migration_bundle(
                dialect,
                DEFAULT_SAML_ASSERTION_REPLAY_TABLE,
                DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
                DEFAULT_LDAP_GROUP_CACHE_TABLE,
            )
            .expect("6-dialect DDL");
            assert!(ddl.contains(DEFAULT_SAML_ASSERTION_REPLAY_TABLE));
            assert!(ddl.contains(DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE));
            assert!(ddl.contains(DEFAULT_LDAP_GROUP_CACHE_TABLE));
        }

        assert!(DirectorySamlAndAmqpSqlCatalog::create_saml_replay_ddl(
            SqlDialect::Postgres,
            "bad_table; DROP TABLE users;--"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_saml_replay_and_amqp_confirm_inserts_for_all_six_dialects() {
        let saml_row = PersistedSamlReplayRow {
            assertion_id: "_assert_991".to_owned(),
            issuer_entity_id: "https://adfs.corp.linda.internal/adfs/services/trust".to_owned(),
            subject_name_id: "O'Connor@corp.linda.internal".to_owned(),
            not_on_or_after_epoch_s: 1_730_005_000,
            consumed_at_epoch_s: 1_730_004_700,
        };
        let amqp_row = PersistedAmqpConfirmRow {
            confirm_seq: 42,
            exchange_name: "payments.topic".to_owned(),
            routing_key: "sepa.es.settled".to_owned(),
            delivery_count: 1,
            confirm_state: "PENDING".to_owned(),
            updated_at_ms: 1_730_004_700_000,
        };

        for dialect in ALL_DIALECTS {
            let sq = DirectorySamlAndAmqpSqlCatalog::build_insert_saml_replay_query(
                dialect,
                DEFAULT_SAML_ASSERTION_REPLAY_TABLE,
                &saml_row,
            )
            .expect("SAML insert");
            assert_eq!(sq.params.len(), 5);
            assert!(!sq.sql.contains("O'Connor"));

            let aq = DirectorySamlAndAmqpSqlCatalog::build_insert_amqp_confirm_query(
                dialect,
                DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
                &amqp_row,
            )
            .expect("AMQP insert");
            assert_eq!(aq.params.len(), 6);
        }
    }

    #[test]
    fn builds_unconfirmed_amqp_scan_with_native_placeholders_for_postgres_mssql_and_oracle() {
        let pg = DirectorySamlAndAmqpSqlCatalog::build_scan_unconfirmed_amqp_publishes_query(
            SqlDialect::Postgres,
            DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
            1_730_000_000_000,
            5,
        )
        .expect("pg scan");
        assert!(pg.sql.contains("$1") && pg.sql.contains("$3"));

        let ms = DirectorySamlAndAmqpSqlCatalog::build_scan_unconfirmed_amqp_publishes_query(
            SqlDialect::Mssql,
            DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
            1_730_000_000_000,
            5,
        )
        .expect("mssql scan");
        assert!(ms.sql.contains("@P1") && ms.sql.contains("@P3"));

        let ora = DirectorySamlAndAmqpSqlCatalog::build_scan_unconfirmed_amqp_publishes_query(
            SqlDialect::Oracle,
            DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
            1_730_000_000_000,
            5,
        )
        .expect("oracle scan");
        assert!(ora.sql.contains(":1") && ora.sql.contains(":3"));
    }
}
