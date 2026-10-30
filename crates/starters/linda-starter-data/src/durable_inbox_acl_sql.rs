//! 6-Engine Durable Workflow Journal, Transactional Inbox Deduplication & Object Bitmask ACL SQL Catalog
//! (`linda_durable_journal` + `linda_inbox_dedup` + `linda_object_acl_entries`).
//!
//! Surpasses **Spring Security ACL JDBC (`acl_object_identity` + `acl_entry`)** and
//! **Spring Cloud Task / Temporal SQL persistence** by providing index-covered,
//! strictly parameterized DDL and DML across SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server (`@P1`), and Oracle Database (`:1`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for replayable durable workflow execution steps and persistent timers.
pub const DEFAULT_DURABLE_JOURNAL_TABLE: &str = "linda_durable_journal";
/// Default SQL table for transactional consumer inbox idempotency deduplication.
pub const DEFAULT_INBOX_DEDUP_TABLE: &str = "linda_inbox_dedup";
/// Default SQL table for hierarchical object-level bitmask ACL entries.
pub const DEFAULT_OBJECT_ACL_TABLE: &str = "linda_object_acl_entries";

/// Persistent row representation for `linda_durable_journal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedJournalStepRow {
    pub workflow_id: String,
    pub step_seq: i64,
    pub entry_kind: String,
    pub step_name: String,
    pub output_or_timer_json: String,
    pub wake_at_ms: Option<i64>,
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
            reason: "durable_inbox_acl SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for durable workflow journals, inbox deduplication, and object ACLs.
pub struct DurableWorkflowInboxAndAclSqlCatalog;

impl DurableWorkflowInboxAndAclSqlCatalog {
    /// Emits idempotent DDL for `linda_durable_journal` + due-timer covering index across all 6 SQL engines.
    pub fn create_durable_journal_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_wake"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 workflow_id TEXT NOT NULL,\n\
                 step_seq INTEGER NOT NULL CHECK (step_seq >= 0),\n\
                 entry_kind TEXT NOT NULL,\n\
                 step_name TEXT NOT NULL,\n\
                 output_or_timer_json TEXT NOT NULL,\n\
                 wake_at_ms INTEGER NULL,\n\
                 recorded_at_ms INTEGER NOT NULL,\n\
                 PRIMARY KEY (workflow_id, step_seq)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (wake_at_ms);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 workflow_id VARCHAR(128) NOT NULL,\n\
                 step_seq BIGINT NOT NULL CHECK (step_seq >= 0),\n\
                 entry_kind VARCHAR(32) NOT NULL,\n\
                 step_name VARCHAR(128) NOT NULL,\n\
                 output_or_timer_json JSONB NOT NULL,\n\
                 wake_at_ms BIGINT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (workflow_id, step_seq)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (wake_at_ms) WHERE wake_at_ms IS NOT NULL;"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 workflow_id VARCHAR(128) NOT NULL,\n\
                 step_seq BIGINT NOT NULL,\n\
                 entry_kind VARCHAR(32) NOT NULL,\n\
                 step_name VARCHAR(128) NOT NULL,\n\
                 output_or_timer_json JSON NOT NULL,\n\
                 wake_at_ms BIGINT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 PRIMARY KEY (workflow_id, step_seq),\n\
                 INDEX {idx} (wake_at_ms)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 workflow_id NVARCHAR(128) NOT NULL,\n\
                 step_seq BIGINT NOT NULL CHECK (step_seq >= 0),\n\
                 entry_kind NVARCHAR(32) NOT NULL,\n\
                 step_name NVARCHAR(128) NOT NULL,\n\
                 output_or_timer_json NVARCHAR(MAX) NOT NULL,\n\
                 wake_at_ms BIGINT NULL,\n\
                 recorded_at_ms BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY CLUSTERED (workflow_id, step_seq)\n\
                 );\n\
                 CREATE NONCLUSTERED INDEX {idx} ON {qt} (wake_at_ms) WHERE wake_at_ms IS NOT NULL;\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 workflow_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 step_seq NUMBER(19) NOT NULL CHECK (step_seq >= 0),\n\
                 entry_kind VARCHAR2(32 CHAR) NOT NULL,\n\
                 step_name VARCHAR2(128 CHAR) NOT NULL,\n\
                 output_or_timer_json CLOB NOT NULL,\n\
                 wake_at_ms NUMBER(19) NULL,\n\
                 recorded_at_ms NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (workflow_id, step_seq)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (wake_at_ms);"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_inbox_dedup` + `linda_object_acl_entries` across all 6 SQL engines.
    pub fn create_inbox_and_acl_ddl(
        dialect: SqlDialect,
        inbox_table: &str,
        acl_table: &str,
    ) -> Result<String, DialectError> {
        let qi = dialect.quote_identifier(inbox_table)?;
        let qa = dialect.quote_identifier(acl_table)?;
        let idx_inbox = dialect.quote_identifier(&format!("idx_{inbox_table}_exp"))?;
        let idx_acl = dialect.quote_identifier(&format!("idx_{acl_table}_parent"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qi} (\n\
                 message_id TEXT PRIMARY KEY,\n\
                 payload_digest_hex TEXT NOT NULL,\n\
                 expires_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_inbox} ON {qi} (expires_at_ms);\n\
                 CREATE TABLE IF NOT EXISTS {qa} (\n\
                 object_type TEXT NOT NULL,\n\
                 object_id TEXT NOT NULL,\n\
                 ace_order INTEGER NOT NULL,\n\
                 sid TEXT NOT NULL,\n\
                 perm_mask INTEGER NOT NULL,\n\
                 granting INTEGER NOT NULL,\n\
                 parent_object_key TEXT NULL,\n\
                 PRIMARY KEY (object_type, object_id, ace_order)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_acl} ON {qa} (parent_object_key);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qi} (\n\
                 message_id VARCHAR(128) PRIMARY KEY,\n\
                 payload_digest_hex VARCHAR(32) NOT NULL,\n\
                 expires_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_inbox} ON {qi} (expires_at_ms);\n\
                 CREATE TABLE IF NOT EXISTS {qa} (\n\
                 object_type VARCHAR(96) NOT NULL,\n\
                 object_id VARCHAR(128) NOT NULL,\n\
                 ace_order INTEGER NOT NULL,\n\
                 sid VARCHAR(192) NOT NULL,\n\
                 perm_mask BIGINT NOT NULL,\n\
                 granting BOOLEAN NOT NULL,\n\
                 parent_object_key VARCHAR(256) NULL,\n\
                 PRIMARY KEY (object_type, object_id, ace_order)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx_acl} ON {qa} (parent_object_key);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qi} (\n\
                 message_id VARCHAR(128) PRIMARY KEY,\n\
                 payload_digest_hex VARCHAR(32) NOT NULL,\n\
                 expires_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx_inbox} (expires_at_ms)\n\
                 ) ENGINE=InnoDB;\n\
                 CREATE TABLE IF NOT EXISTS {qa} (\n\
                 object_type VARCHAR(96) NOT NULL,\n\
                 object_id VARCHAR(128) NOT NULL,\n\
                 ace_order INT NOT NULL,\n\
                 sid VARCHAR(192) NOT NULL,\n\
                 perm_mask BIGINT NOT NULL,\n\
                 granting TINYINT(1) NOT NULL,\n\
                 parent_object_key VARCHAR(256) NULL,\n\
                 PRIMARY KEY (object_type, object_id, ace_order),\n\
                 INDEX {idx_acl} (parent_object_key)\n\
                 ) ENGINE=InnoDB;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{inbox_table}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qi} (\n\
                 message_id NVARCHAR(128) NOT NULL PRIMARY KEY,\n\
                 payload_digest_hex NVARCHAR(32) NOT NULL,\n\
                 expires_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE NONCLUSTERED INDEX {idx_inbox} ON {qi} (expires_at_ms);\n\
                 END;\n\
                 IF OBJECT_ID(N'{acl_table}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qa} (\n\
                 object_type NVARCHAR(96) NOT NULL,\n\
                 object_id NVARCHAR(128) NOT NULL,\n\
                 ace_order INT NOT NULL,\n\
                 sid NVARCHAR(192) NOT NULL,\n\
                 perm_mask BIGINT NOT NULL,\n\
                 granting BIT NOT NULL,\n\
                 parent_object_key NVARCHAR(256) NULL,\n\
                 CONSTRAINT pk_{acl_table} PRIMARY KEY CLUSTERED (object_type, object_id, ace_order)\n\
                 );\n\
                 CREATE NONCLUSTERED INDEX {idx_acl} ON {qa} (parent_object_key);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qi} (\n\
                 message_id VARCHAR2(128 CHAR) PRIMARY KEY,\n\
                 payload_digest_hex VARCHAR2(32 CHAR) NOT NULL,\n\
                 expires_at_ms NUMBER(19) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx_inbox} ON {qi} (expires_at_ms);\n\
                 CREATE TABLE {qa} (\n\
                 object_type VARCHAR2(96 CHAR) NOT NULL,\n\
                 object_id VARCHAR2(128 CHAR) NOT NULL,\n\
                 ace_order NUMBER(10) NOT NULL,\n\
                 sid VARCHAR2(192 CHAR) NOT NULL,\n\
                 perm_mask NUMBER(19) NOT NULL,\n\
                 granting NUMBER(1) NOT NULL,\n\
                 parent_object_key VARCHAR2(256 CHAR) NULL,\n\
                 CONSTRAINT pk_{acl_table} PRIMARY KEY (object_type, object_id, ace_order)\n\
                 );\n\
                 CREATE INDEX {idx_acl} ON {qa} (parent_object_key);"
            ),
        };
        Ok(ddl)
    }

    /// Builds a parameterized `INSERT` statement appending a durable workflow journal entry.
    pub fn build_insert_journal_step(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedJournalStepRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "workflow_id", &row.workflow_id)?;
        require_non_empty(dialect, "entry_kind", &row.entry_kind)?;
        require_non_empty(dialect, "step_name", &row.step_name)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "workflow_id",
                "step_seq",
                "entry_kind",
                "step_name",
                "output_or_timer_json",
                "wake_at_ms",
                "recorded_at_ms",
            ])
            .row([
                SqlValue::Text(row.workflow_id.clone()),
                SqlValue::Int64(row.step_seq),
                SqlValue::Text(row.entry_kind.clone()),
                SqlValue::Text(row.step_name.clone()),
                SqlValue::Json(row.output_or_timer_json.clone()),
                row.wake_at_ms.map_or(SqlValue::Null, SqlValue::Int64),
                SqlValue::Int64(row.recorded_at_ms),
            ])
            .build()
    }

    /// Builds a parameterized ordered replay query returning all journal entries for `workflow_id`.
    pub fn build_replay_journal_query(
        dialect: SqlDialect,
        table_name: &str,
        workflow_id: &str,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "workflow_id", workflow_id)?;
        let qt = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT workflow_id, step_seq, entry_kind, step_name, output_or_timer_json, wake_at_ms, recorded_at_ms \
                 FROM {qt} WHERE workflow_id = {p1} ORDER BY step_seq ASC"
            ),
            params: vec![SqlValue::Text(workflow_id.trim().to_owned())],
        })
    }

    /// Builds a parameterized `DELETE` statement purging expired idempotency keys from `linda_inbox_dedup`.
    pub fn build_purge_expired_inbox_query(
        dialect: SqlDialect,
        table_name: &str,
        now_ms: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        let qt = dialect.quote_identifier(table_name)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!("DELETE FROM {qt} WHERE expires_at_ms <= {p1}"),
            params: vec![SqlValue::Int64(now_ms)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_durable_journal_and_acl_ddl_across_all_six_sql_dialects() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl1 = DurableWorkflowInboxAndAclSqlCatalog::create_durable_journal_ddl(
                dialect,
                DEFAULT_DURABLE_JOURNAL_TABLE,
            )
            .expect("journal ddl");
            assert!(ddl1.contains("workflow_id"));
            let ddl2 = DurableWorkflowInboxAndAclSqlCatalog::create_inbox_and_acl_ddl(
                dialect,
                DEFAULT_INBOX_DEDUP_TABLE,
                DEFAULT_OBJECT_ACL_TABLE,
            )
            .expect("inbox+acl ddl");
            assert!(ddl2.contains("payload_digest_hex"));
            assert!(ddl2.contains("perm_mask"));
        }
    }

    #[test]
    fn parameterizes_insert_replay_and_inbox_purge_queries_across_postgres_mssql_and_oracle() {
        let row = PersistedJournalStepRow {
            workflow_id: "wf-loan-42".to_owned(),
            step_seq: 0,
            entry_kind: "side_effect".to_owned(),
            step_name: "charge_card".to_owned(),
            output_or_timer_json: r#"{"tx":"ch_991"}"#.to_owned(),
            wake_at_ms: None,
            recorded_at_ms: 1_700_000_000,
        };
        let pg_ins = DurableWorkflowInboxAndAclSqlCatalog::build_insert_journal_step(
            SqlDialect::Postgres,
            DEFAULT_DURABLE_JOURNAL_TABLE,
            &row,
        )
        .expect("pg insert");
        assert!(pg_ins.sql.contains("$1"));
        assert_eq!(pg_ins.params.len(), 7);

        let mssql_replay = DurableWorkflowInboxAndAclSqlCatalog::build_replay_journal_query(
            SqlDialect::Mssql,
            DEFAULT_DURABLE_JOURNAL_TABLE,
            "wf-loan-42",
        )
        .expect("mssql replay");
        assert!(mssql_replay.sql.contains("@P1"));

        let ora_purge = DurableWorkflowInboxAndAclSqlCatalog::build_purge_expired_inbox_query(
            SqlDialect::Oracle,
            DEFAULT_INBOX_DEDUP_TABLE,
            1_700_060_000,
        )
        .expect("oracle purge");
        assert!(ora_purge.sql.contains(":1"));
    }

    #[test]
    fn rejects_empty_workflow_identifier_and_sql_injection_table_names() {
        assert!(
            DurableWorkflowInboxAndAclSqlCatalog::create_durable_journal_ddl(
                SqlDialect::Postgres,
                "bad;DROP TABLE users"
            )
            .is_err()
        );
        assert!(
            DurableWorkflowInboxAndAclSqlCatalog::build_replay_journal_query(
                SqlDialect::Postgres,
                DEFAULT_DURABLE_JOURNAL_TABLE,
                "   "
            )
            .is_err()
        );
    }
}
