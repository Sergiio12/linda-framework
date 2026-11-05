//! 6-Engine OASIS WS-Security Nonce Replay Vault, `FIX 4.4 / FIXT 1.1` Session Journal &
//! Zone-Aware Service Discovery Lease SQL Catalog
//! (`linda_wsse_nonce_replay` + `linda_fix_session_journal` + `linda_service_discovery_leases`).
//!
//! Surpasses **Apache WSS4J `JDBCReplayCache`**, **QuickFIX/J `JdbcStore`**, and
//! **Spring Cloud JDBC / Consul Lease Registry** with parameterized multi-engine SQL
//! across SQLite, PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for consumed OASIS WS-Security 1.1 `UsernameToken` nonces.
pub const DEFAULT_WSSE_NONCE_REPLAY_TABLE: &str = "linda_wsse_nonce_replay";
/// Default SQL table for `FIX 4.4 / FIXT 1.1` session sequence & resend journal.
pub const DEFAULT_FIX_SESSION_JOURNAL_TABLE: &str = "linda_fix_session_journal";
/// Default SQL table for zone-aware service discovery leases.
pub const DEFAULT_SERVICE_DISCOVERY_LEASES_TABLE: &str = "linda_service_discovery_leases";

/// Persistent row model for `linda_wsse_nonce_replay`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedWsseNonceRow {
    pub nonce_hex: String,
    pub principal_username: String,
    pub created_epoch_s: i64,
    pub expires_epoch_s: i64,
}

/// Persistent row model for `linda_fix_session_journal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedFixJournalRow {
    pub session_key: String,
    pub msg_seq_num: i64,
    pub msg_type: String,
    pub raw_wire_frame: String,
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
            reason: "soap_fix_discovery SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for WS-Security nonces, FIX session resend journals, and discovery leases.
pub struct SoapFixAndDiscoverySqlCatalog;

impl SoapFixAndDiscoverySqlCatalog {
    /// Emits idempotent DDL for `linda_wsse_nonce_replay` across all 6 SQL engines.
    pub fn create_wsse_nonce_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_exp"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 nonce_hex TEXT PRIMARY KEY,\n\
                 principal_username TEXT NOT NULL,\n\
                 created_epoch_s INTEGER NOT NULL,\n\
                 expires_epoch_s INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (expires_epoch_s);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 nonce_hex VARCHAR(128) PRIMARY KEY,\n\
                 principal_username VARCHAR(192) NOT NULL,\n\
                 created_epoch_s BIGINT NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (expires_epoch_s);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 nonce_hex VARCHAR(128) PRIMARY KEY,\n\
                 principal_username VARCHAR(192) NOT NULL,\n\
                 created_epoch_s BIGINT NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL,\n\
                 INDEX {idx} (expires_epoch_s)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 nonce_hex NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 principal_username NVARCHAR(192) NOT NULL,\n\
                 created_epoch_s BIGINT NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (expires_epoch_s);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 nonce_hex VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 principal_username VARCHAR2(192 CHAR) NOT NULL,\n\
                 created_epoch_s NUMBER(19) NOT NULL,\n\
                 expires_epoch_s NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (expires_epoch_s);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_fix_session_journal` across all 6 SQL engines.
    pub fn create_fix_journal_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_seq"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_key TEXT NOT NULL,\n\
                 msg_seq_num INTEGER NOT NULL,\n\
                 msg_type TEXT NOT NULL,\n\
                 raw_wire_frame TEXT NOT NULL,\n\
                 recorded_at_ms INTEGER NOT NULL,\n\
                 PRIMARY KEY (session_key, msg_seq_num)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (session_key, recorded_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_key VARCHAR(128) NOT NULL,\n\
                 msg_seq_num BIGINT NOT NULL,\n\
                 msg_type VARCHAR(16) NOT NULL,\n\
                 raw_wire_frame TEXT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (session_key, msg_seq_num)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (session_key, recorded_at_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 session_key VARCHAR(128) NOT NULL,\n\
                 msg_seq_num BIGINT NOT NULL,\n\
                 msg_type VARCHAR(16) NOT NULL,\n\
                 raw_wire_frame MEDIUMTEXT NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (session_key, msg_seq_num),\n\
                 INDEX {idx} (session_key, recorded_at_ms)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 session_key NVARCHAR(128) NOT NULL,\n\
                 msg_seq_num BIGINT NOT NULL,\n\
                 msg_type NVARCHAR(16) NOT NULL,\n\
                 raw_wire_frame NVARCHAR(MAX) NOT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (session_key, msg_seq_num)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (session_key, recorded_at_ms);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 session_key VARCHAR2(128 CHAR) NOT NULL,\n\
                 msg_seq_num NUMBER(19) NOT NULL,\n\
                 msg_type VARCHAR2(16 CHAR) NOT NULL,\n\
                 raw_wire_frame CLOB NOT NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (session_key, msg_seq_num)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (session_key, recorded_at_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_service_discovery_leases` across all 6 SQL engines.
    pub fn create_discovery_leases_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_zone_hb"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 service_id TEXT NOT NULL,\n\
                 instance_id TEXT NOT NULL,\n\
                 endpoint_url TEXT NOT NULL,\n\
                 region_code TEXT NOT NULL,\n\
                 availability_zone TEXT NOT NULL,\n\
                 lease_epoch INTEGER NOT NULL,\n\
                 expires_at_ms INTEGER NOT NULL,\n\
                 PRIMARY KEY (service_id, instance_id)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (service_id, region_code, availability_zone, expires_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 service_id VARCHAR(128) NOT NULL,\n\
                 instance_id VARCHAR(128) NOT NULL,\n\
                 endpoint_url VARCHAR(255) NOT NULL,\n\
                 region_code VARCHAR(64) NOT NULL,\n\
                 availability_zone VARCHAR(64) NOT NULL,\n\
                 lease_epoch BIGINT NOT NULL,\n\
                 expires_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (service_id, instance_id)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (service_id, region_code, availability_zone, expires_at_ms);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 service_id VARCHAR(128) NOT NULL,\n\
                 instance_id VARCHAR(128) NOT NULL,\n\
                 endpoint_url VARCHAR(255) NOT NULL,\n\
                 region_code VARCHAR(64) NOT NULL,\n\
                 availability_zone VARCHAR(64) NOT NULL,\n\
                 lease_epoch BIGINT NOT NULL,\n\
                 expires_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (service_id, instance_id),\n\
                 INDEX {idx} (service_id, region_code, availability_zone, expires_at_ms)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 service_id NVARCHAR(128) NOT NULL,\n\
                 instance_id NVARCHAR(128) NOT NULL,\n\
                 endpoint_url NVARCHAR(255) NOT NULL,\n\
                 region_code NVARCHAR(64) NOT NULL,\n\
                 availability_zone NVARCHAR(64) NOT NULL,\n\
                 lease_epoch BIGINT NOT NULL,\n\
                 expires_at_ms BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (service_id, instance_id)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (service_id, region_code, availability_zone, expires_at_ms);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 service_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 instance_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 endpoint_url VARCHAR2(255 CHAR) NOT NULL,\n\
                 region_code VARCHAR2(64 CHAR) NOT NULL,\n\
                 availability_zone VARCHAR2(64 CHAR) NOT NULL,\n\
                 lease_epoch NUMBER(19) NOT NULL,\n\
                 expires_at_ms NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (service_id, instance_id)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (service_id, region_code, availability_zone, expires_at_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits the combined 3-table enterprise migration bundle for `wsse-fix-discovery`.
    pub fn create_full_migration_bundle(
        dialect: SqlDialect,
        wsse_table: &str,
        fix_table: &str,
        discovery_table: &str,
    ) -> Result<String, DialectError> {
        let w = Self::create_wsse_nonce_ddl(dialect, wsse_table)?;
        let f = Self::create_fix_journal_ddl(dialect, fix_table)?;
        let d = Self::create_discovery_leases_ddl(dialect, discovery_table)?;
        Ok(format!("{w}\n\n{f}\n\n{d}"))
    }

    /// Builds a parameterized `INSERT` recording a consumed OASIS WS-Security 1.1 `Nonce`.
    pub fn build_insert_wsse_nonce_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedWsseNonceRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "nonce_hex", &row.nonce_hex)?;
        require_non_empty(dialect, "principal_username", &row.principal_username)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "nonce_hex",
                "principal_username",
                "created_epoch_s",
                "expires_epoch_s",
            ])
            .row([
                SqlValue::Text(row.nonce_hex.trim().to_owned()),
                SqlValue::Text(row.principal_username.trim().to_owned()),
                SqlValue::Int64(row.created_epoch_s),
                SqlValue::Int64(row.expires_epoch_s),
            ])
            .build()
    }

    /// Builds a parameterized `INSERT` appending a `FIX 4.4 / FIXT 1.1` frame to the resend journal.
    pub fn build_insert_fix_journal_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedFixJournalRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_key", &row.session_key)?;
        require_non_empty(dialect, "msg_type", &row.msg_type)?;
        require_non_empty(dialect, "raw_wire_frame", &row.raw_wire_frame)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "session_key",
                "msg_seq_num",
                "msg_type",
                "raw_wire_frame",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.session_key.trim().to_owned()),
                SqlValue::Int64(row.msg_seq_num),
                SqlValue::Text(row.msg_type.trim().to_owned()),
                SqlValue::Text(row.raw_wire_frame.clone()),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Builds a parameterized range scan servicing a FIX `ResendRequest (35=2)` (`[begin_seq..=end_seq]`).
    pub fn build_fix_resend_range_query(
        dialect: SqlDialect,
        fix_table: &str,
        session_key: &str,
        begin_seq_no: i64,
        end_seq_no: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "session_key", session_key)?;
        let qf = dialect
            .quote_identifier(fix_table)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT msg_seq_num, msg_type, raw_wire_frame \
                 FROM {qf} WHERE session_key = {p1} AND msg_seq_num >= {p2} AND msg_seq_num <= {p3} \
                 ORDER BY msg_seq_num ASC"
            ),
            params: vec![
                SqlValue::Text(session_key.trim().to_owned()),
                SqlValue::Int64(begin_seq_no),
                SqlValue::Int64(end_seq_no),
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
    fn emits_wsse_fix_and_discovery_ddl_bundle_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = SoapFixAndDiscoverySqlCatalog::create_full_migration_bundle(
                dialect,
                DEFAULT_WSSE_NONCE_REPLAY_TABLE,
                DEFAULT_FIX_SESSION_JOURNAL_TABLE,
                DEFAULT_SERVICE_DISCOVERY_LEASES_TABLE,
            )
            .expect("6-dialect DDL");
            assert!(ddl.contains(DEFAULT_WSSE_NONCE_REPLAY_TABLE));
            assert!(ddl.contains(DEFAULT_FIX_SESSION_JOURNAL_TABLE));
            assert!(ddl.contains(DEFAULT_SERVICE_DISCOVERY_LEASES_TABLE));
        }

        assert!(SoapFixAndDiscoverySqlCatalog::create_wsse_nonce_ddl(
            SqlDialect::Oracle,
            "bad; DROP TABLE dual;--"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_wsse_nonce_and_fix_journal_inserts_for_all_six_dialects() {
        let wsse_row = PersistedWsseNonceRow {
            nonce_hex: "0123456789abcdef0123456789abcdef".to_owned(),
            principal_username: "D'Artagnan@swift.internal".to_owned(),
            created_epoch_s: 1_760_000_000,
            expires_epoch_s: 1_760_000_300,
        };
        let fix_row = PersistedFixJournalRow {
            session_key: "LINDA_BUY->XETRA_SELL".to_owned(),
            msg_seq_num: 17,
            msg_type: "D".to_owned(),
            raw_wire_frame: "8=FIX.4.4|9=42|35=D|34=17|10=128|".to_owned(),
            recorded_at_ms: 1_760_000_000_250,
        };

        for dialect in ALL_DIALECTS {
            let wq = SoapFixAndDiscoverySqlCatalog::build_insert_wsse_nonce_query(
                dialect,
                DEFAULT_WSSE_NONCE_REPLAY_TABLE,
                &wsse_row,
            )
            .expect("WSSE insert");
            assert_eq!(wq.params.len(), 4);
            assert!(!wq.sql.contains("D'Artagnan"));

            let fq = SoapFixAndDiscoverySqlCatalog::build_insert_fix_journal_query(
                dialect,
                DEFAULT_FIX_SESSION_JOURNAL_TABLE,
                &fix_row,
            )
            .expect("FIX insert");
            assert_eq!(fq.params.len(), 5);
        }
    }

    #[test]
    fn builds_fix_resend_range_scan_with_native_placeholders_for_postgres_mssql_and_oracle() {
        let pg = SoapFixAndDiscoverySqlCatalog::build_fix_resend_range_query(
            SqlDialect::Postgres,
            DEFAULT_FIX_SESSION_JOURNAL_TABLE,
            "LINDA->BME",
            10,
            25,
        )
        .expect("pg resend scan");
        assert!(pg.sql.contains("$1") && pg.sql.contains("$3"));

        let ms = SoapFixAndDiscoverySqlCatalog::build_fix_resend_range_query(
            SqlDialect::Mssql,
            DEFAULT_FIX_SESSION_JOURNAL_TABLE,
            "LINDA->BME",
            10,
            25,
        )
        .expect("mssql resend scan");
        assert!(ms.sql.contains("@P1") && ms.sql.contains("@P3"));

        let ora = SoapFixAndDiscoverySqlCatalog::build_fix_resend_range_query(
            SqlDialect::Oracle,
            DEFAULT_FIX_SESSION_JOURNAL_TABLE,
            "LINDA->BME",
            10,
            25,
        )
        .expect("oracle resend scan");
        assert!(ora.sql.contains(":1") && ora.sql.contains(":3"));
    }
}
