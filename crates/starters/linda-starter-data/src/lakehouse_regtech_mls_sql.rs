// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Apache Iceberg v2 Optimistic Snapshot Catalog, EMIR Refit / XBRL 2.1 Regulatory
//! Trade Reports, and IETF RFC 9420 `MLS` `TreeKEM` Group Epoch SQL Catalog
//! (`linda_iceberg_v2_snapshots`, `linda_emir_xbrl_regulatory_reports`, and
//! `linda_mls_treekem_group_epochs`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for Apache Iceberg v2 optimistic snapshot & manifest lineage logs.
pub const DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE: &str = "linda_iceberg_v2_snapshots";
/// Default SQL table for EMIR Refit `UTI` / XBRL 2.1 / Basel FRTB regulatory reports.
pub const DEFAULT_EMIR_XBRL_REGULATORY_REPORTS_TABLE: &str = "linda_emir_xbrl_regulatory_reports";
/// Default SQL table for IETF RFC 9420 `MLS` `TreeKEM` group epochs & `OHTTP` key IDs.
pub const DEFAULT_MLS_TREEKEM_GROUP_EPOCHS_TABLE: &str = "linda_mls_treekem_group_epochs";

/// Persistent row model for `linda_iceberg_v2_snapshots`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedIcebergSnapshotRow {
    pub snapshot_id: i64,
    pub table_ident: String,
    pub sequence_number: i64,
    pub manifest_list_uri: String,
    pub added_data_rows: i64,
    pub position_delete_rows: i64,
}

/// Persistent row model for `linda_emir_xbrl_regulatory_reports`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedEmirXbrlReportRow {
    pub emir_uti: String,
    pub reporting_lei: String,
    pub action_type: String,
    pub frtb_es_minor: i64,
    pub saccr_ead_minor: i64,
    pub reported_at_ms: i64,
}

/// Persistent row model for `linda_mls_treekem_group_epochs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedMlsGroupEpochRow {
    pub group_epoch_key: String,
    pub mls_group_id: String,
    pub epoch_num: i64,
    pub tree_root_hex: String,
    pub ohttp_key_id: i64,
    pub committed_at_ms: i64,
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
            reason: "lakehouse_regtech_mls SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for Iceberg v2 snapshots, EMIR/XBRL reports, and MLS TreeKEM epochs.
pub struct LakehouseRegtechAndMlsPrivacySqlCatalog;

impl LakehouseRegtechAndMlsPrivacySqlCatalog {
    /// Emits idempotent DDL for `linda_iceberg_v2_snapshots` across all 6 SQL engines.
    pub fn create_iceberg_v2_snapshots_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_tbl_seq"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 snapshot_id INTEGER PRIMARY KEY,\n\
                 table_ident TEXT NOT NULL,\n\
                 sequence_number INTEGER NOT NULL,\n\
                 manifest_list_uri TEXT NOT NULL,\n\
                 added_data_rows INTEGER NOT NULL,\n\
                 position_delete_rows INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (table_ident, sequence_number);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 snapshot_id BIGINT PRIMARY KEY,\n\
                 table_ident VARCHAR(128) NOT NULL,\n\
                 sequence_number BIGINT NOT NULL,\n\
                 manifest_list_uri TEXT NOT NULL,\n\
                 added_data_rows BIGINT NOT NULL,\n\
                 position_delete_rows BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (table_ident, sequence_number);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 snapshot_id BIGINT PRIMARY KEY,\n\
                 table_ident VARCHAR(128) NOT NULL,\n\
                 sequence_number BIGINT NOT NULL,\n\
                 manifest_list_uri TEXT NOT NULL,\n\
                 added_data_rows BIGINT NOT NULL,\n\
                 position_delete_rows BIGINT NOT NULL,\n\
                 INDEX {idx} (table_ident, sequence_number)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 snapshot_id BIGINT PRIMARY KEY,\n\
                 table_ident NVARCHAR(128) NOT NULL,\n\
                 sequence_number BIGINT NOT NULL,\n\
                 manifest_list_uri NVARCHAR(MAX) NOT NULL,\n\
                 added_data_rows BIGINT NOT NULL,\n\
                 position_delete_rows BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 snapshot_id NUMBER(19) PRIMARY KEY,\n\
                 table_ident VARCHAR2(128 CHAR) NOT NULL,\n\
                 sequence_number NUMBER(19) NOT NULL,\n\
                 manifest_list_uri CLOB NOT NULL,\n\
                 added_data_rows NUMBER(19) NOT NULL,\n\
                 position_delete_rows NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_emir_xbrl_regulatory_reports` across all 6 SQL engines.
    pub fn create_emir_xbrl_regulatory_reports_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_lei_act"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 emir_uti TEXT PRIMARY KEY,\n\
                 reporting_lei TEXT NOT NULL,\n\
                 action_type TEXT NOT NULL,\n\
                 frtb_es_minor INTEGER NOT NULL,\n\
                 saccr_ead_minor INTEGER NOT NULL,\n\
                 reported_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (reporting_lei, action_type);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 emir_uti VARCHAR(64) PRIMARY KEY,\n\
                 reporting_lei VARCHAR(20) NOT NULL,\n\
                 action_type VARCHAR(16) NOT NULL,\n\
                 frtb_es_minor BIGINT NOT NULL,\n\
                 saccr_ead_minor BIGINT NOT NULL,\n\
                 reported_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (reporting_lei, action_type);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 emir_uti VARCHAR(64) PRIMARY KEY,\n\
                 reporting_lei VARCHAR(20) NOT NULL,\n\
                 action_type VARCHAR(16) NOT NULL,\n\
                 frtb_es_minor BIGINT NOT NULL,\n\
                 saccr_ead_minor BIGINT NOT NULL,\n\
                 reported_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (reporting_lei, action_type)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 emir_uti NVARCHAR(64) PRIMARY KEY,\n\
                 reporting_lei NVARCHAR(20) NOT NULL,\n\
                 action_type NVARCHAR(16) NOT NULL,\n\
                 frtb_es_minor BIGINT NOT NULL,\n\
                 saccr_ead_minor BIGINT NOT NULL,\n\
                 reported_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 emir_uti VARCHAR2(64 CHAR) PRIMARY KEY,\n\
                 reporting_lei VARCHAR2(20 CHAR) NOT NULL,\n\
                 action_type VARCHAR2(16 CHAR) NOT NULL,\n\
                 frtb_es_minor NUMBER(19) NOT NULL,\n\
                 saccr_ead_minor NUMBER(19) NOT NULL,\n\
                 reported_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_mls_treekem_group_epochs` across all 6 SQL engines.
    pub fn create_mls_treekem_group_epochs_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_grp_epoch"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 group_epoch_key TEXT PRIMARY KEY,\n\
                 mls_group_id TEXT NOT NULL,\n\
                 epoch_num INTEGER NOT NULL,\n\
                 tree_root_hex TEXT NOT NULL,\n\
                 ohttp_key_id INTEGER NOT NULL,\n\
                 committed_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (mls_group_id, epoch_num);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 group_epoch_key VARCHAR(96) PRIMARY KEY,\n\
                 mls_group_id VARCHAR(64) NOT NULL,\n\
                 epoch_num BIGINT NOT NULL,\n\
                 tree_root_hex VARCHAR(64) NOT NULL,\n\
                 ohttp_key_id BIGINT NOT NULL,\n\
                 committed_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (mls_group_id, epoch_num);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 group_epoch_key VARCHAR(96) PRIMARY KEY,\n\
                 mls_group_id VARCHAR(64) NOT NULL,\n\
                 epoch_num BIGINT NOT NULL,\n\
                 tree_root_hex VARCHAR(64) NOT NULL,\n\
                 ohttp_key_id BIGINT NOT NULL,\n\
                 committed_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (mls_group_id, epoch_num)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 group_epoch_key NVARCHAR(96) PRIMARY KEY,\n\
                 mls_group_id NVARCHAR(64) NOT NULL,\n\
                 epoch_num BIGINT NOT NULL,\n\
                 tree_root_hex NVARCHAR(64) NOT NULL,\n\
                 ohttp_key_id BIGINT NOT NULL,\n\
                 committed_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 group_epoch_key VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 mls_group_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 epoch_num NUMBER(19) NOT NULL,\n\
                 tree_root_hex VARCHAR2(64 CHAR) NOT NULL,\n\
                 ohttp_key_id NUMBER(19) NOT NULL,\n\
                 committed_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an Apache Iceberg v2 snapshot row.
    pub fn insert_iceberg_v2_snapshot_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedIcebergSnapshotRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "table_ident", &row.table_ident)?;
        require_non_empty(dialect, "manifest_list_uri", &row.manifest_list_uri)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "snapshot_id",
                "table_ident",
                "sequence_number",
                "manifest_list_uri",
                "added_data_rows",
                "position_delete_rows",
            ])
            .row([
                SqlValue::Int64(row.snapshot_id),
                SqlValue::Text(row.table_ident.clone()),
                SqlValue::Int64(row.sequence_number),
                SqlValue::Text(row.manifest_list_uri.clone()),
                SqlValue::Int64(row.added_data_rows),
                SqlValue::Int64(row.position_delete_rows),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an EMIR Refit / XBRL 2.1 regulatory report row.
    pub fn insert_emir_xbrl_report_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedEmirXbrlReportRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "emir_uti", &row.emir_uti)?;
        require_non_empty(dialect, "reporting_lei", &row.reporting_lei)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "emir_uti",
                "reporting_lei",
                "action_type",
                "frtb_es_minor",
                "saccr_ead_minor",
                "reported_at_ms",
            ])
            .row([
                SqlValue::Text(row.emir_uti.clone()),
                SqlValue::Text(row.reporting_lei.clone()),
                SqlValue::Text(row.action_type.clone()),
                SqlValue::Int64(row.frtb_es_minor),
                SqlValue::Int64(row.saccr_ead_minor),
                SqlValue::Int64(row.reported_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an RFC 9420 `MLS` `TreeKEM` group epoch commit row.
    pub fn insert_mls_group_epoch_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedMlsGroupEpochRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "group_epoch_key", &row.group_epoch_key)?;
        require_non_empty(dialect, "mls_group_id", &row.mls_group_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "group_epoch_key",
                "mls_group_id",
                "epoch_num",
                "tree_root_hex",
                "ohttp_key_id",
                "committed_at_ms",
            ])
            .row([
                SqlValue::Text(row.group_epoch_key.clone()),
                SqlValue::Text(row.mls_group_id.clone()),
                SqlValue::Int64(row.epoch_num),
                SqlValue::Text(row.tree_root_hex.clone()),
                SqlValue::Int64(row.ohttp_key_id),
                SqlValue::Int64(row.committed_at_ms),
            ])
            .build()
    }

    /// Parameterized time-travel query retrieving Iceberg v2 snapshots for `table_ident` at `sequence_number <= max_seq`.
    pub fn select_iceberg_snapshots_up_to_sequence_query(
        dialect: SqlDialect,
        table_name: &str,
        table_ident: &str,
        max_sequence_number: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "table_ident", table_ident)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri, added_data_rows, position_delete_rows \
                 FROM {qt} WHERE table_ident = {p1} AND sequence_number <= {p2} \
                 ORDER BY sequence_number DESC"
            ),
            params: vec![
                SqlValue::Text(table_ident.to_owned()),
                SqlValue::Int64(max_sequence_number),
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
    fn generates_idempotent_iceberg_emir_xbrl_and_mls_treekem_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = LakehouseRegtechAndMlsPrivacySqlCatalog::create_iceberg_v2_snapshots_ddl(
                dialect,
                DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE,
            )
            .expect("d1");
            let d2 =
                LakehouseRegtechAndMlsPrivacySqlCatalog::create_emir_xbrl_regulatory_reports_ddl(
                    dialect,
                    DEFAULT_EMIR_XBRL_REGULATORY_REPORTS_TABLE,
                )
                .expect("d2");
            let d3 = LakehouseRegtechAndMlsPrivacySqlCatalog::create_mls_treekem_group_epochs_ddl(
                dialect,
                DEFAULT_MLS_TREEKEM_GROUP_EPOCHS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("manifest_list_uri") && d2.contains("emir_uti"));
            assert!(d3.contains("tree_root_hex"));
        }
    }

    #[test]
    fn parameterizes_iceberg_emir_and_mls_queries_across_postgres_mssql_and_oracle() {
        let snap_row = PersistedIcebergSnapshotRow {
            snapshot_id: 9001,
            table_ident: "lakehouse.trades_v2".to_owned(),
            sequence_number: 1,
            manifest_list_uri: "s3://lake/meta/snap-9001.avro".to_owned(),
            added_data_rows: 25_000,
            position_delete_rows: 12,
        };
        let q_pg = LakehouseRegtechAndMlsPrivacySqlCatalog::insert_iceberg_v2_snapshot_query(
            SqlDialect::Postgres,
            DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE,
            &snap_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let emir_row = PersistedEmirXbrlReportRow {
            emir_uti: "959800LINDAESREG0019IRS2026110200054".to_owned(),
            reporting_lei: "959800LINDAESREG0019".to_owned(),
            action_type: "NEWT".to_owned(),
            frtb_es_minor: 180_000,
            saccr_ead_minor: 420_000,
            reported_at_ms: 1_762_100_000_000,
        };
        let q_ms = LakehouseRegtechAndMlsPrivacySqlCatalog::insert_emir_xbrl_report_query(
            SqlDialect::Mssql,
            DEFAULT_EMIR_XBRL_REGULATORY_REPORTS_TABLE,
            &emir_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora =
            LakehouseRegtechAndMlsPrivacySqlCatalog::select_iceberg_snapshots_up_to_sequence_query(
                SqlDialect::Oracle,
                DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE,
                "lakehouse.trades_v2",
                42,
            )
            .expect("oracle time-travel select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_mandatory_fields() {
        assert!(
            LakehouseRegtechAndMlsPrivacySqlCatalog::create_mls_treekem_group_epochs_ddl(
                SqlDialect::Postgres,
                "bad; DROP TABLE mls_epochs;--"
            )
            .is_err()
        );
        let bad_mls = PersistedMlsGroupEpochRow {
            group_epoch_key: "   ".to_owned(),
            mls_group_id: "secops".to_owned(),
            epoch_num: 1,
            tree_root_hex: "aa".to_owned(),
            ohttp_key_id: 7,
            committed_at_ms: 1,
        };
        assert!(
            LakehouseRegtechAndMlsPrivacySqlCatalog::insert_mls_group_epoch_query(
                SqlDialect::Postgres,
                DEFAULT_MLS_TREEKEM_GROUP_EPOCHS_TABLE,
                &bad_mls,
            )
            .is_err()
        );
    }
}
