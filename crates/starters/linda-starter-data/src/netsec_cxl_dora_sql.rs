// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Carrier RPKI Route Origin Validation (`VRP`) Table, CXL 3.0 / NVMe-oF/TCP Tiered
//! Memory Allocation Ledger, and EU `DORA` / `NIS2` / NIST `OSCAL 1.1.2` ICT Incident Audit
//! SQL Catalog (`linda_rpki_rov_vrp_entries`, `linda_cxl_nvmeof_tier_allocations`, and
//! `linda_dora_nis2_oscal_incidents`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for RFC 6811 / RFC 8210 RPKI Validated ROA Payload (`VRP`) entries.
pub const DEFAULT_RPKI_ROV_VRP_ENTRIES_TABLE: &str = "linda_rpki_rov_vrp_entries";
/// Default SQL table for CXL 3.0 & NVMe-oF/TCP tiered memory & namespace allocations.
pub const DEFAULT_CXL_NVMEOF_TIER_ALLOCATIONS_TABLE: &str = "linda_cxl_nvmeof_tier_allocations";
/// Default SQL table for EU DORA / NIS2 ICT incident SLA timelines & NIST OSCAL 1.1.2 findings.
pub const DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE: &str = "linda_dora_nis2_oscal_incidents";

/// Persistent row model for `linda_rpki_rov_vrp_entries`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedRpkiVrpRow {
    pub vrp_key: String,
    pub prefix_cidr: String,
    pub max_length: i64,
    pub origin_asn: i64,
    pub trust_anchor_tal: String,
    pub synced_at_ms: i64,
}

/// Persistent row model for `linda_cxl_nvmeof_tier_allocations`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedCxlNvmeofAllocationRow {
    pub allocation_id: String,
    pub fabric_switch_id: String,
    pub memory_tier: String,
    pub nvme_nsid: i64,
    pub allocated_pages_4k: i64,
    pub rocev2_rkey: i64,
}

/// Persistent row model for `linda_dora_nis2_oscal_incidents`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedDoraOscalIncidentRow {
    pub incident_id: String,
    pub oscal_ssp_id: String,
    pub cvss_v40_tenth: i64,
    pub is_major_dora: i64,
    pub initial_deadline_sec: i64,
    pub reported_status: String,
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
            reason: "netsec_cxl_dora SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for RPKI VRP tables, CXL 3.0 / NVMe-oF allocations, and DORA/OSCAL incidents.
pub struct NetsecBgpCxlAndDoraOscalSqlCatalog;

impl NetsecBgpCxlAndDoraOscalSqlCatalog {
    /// Emits idempotent DDL for `linda_rpki_rov_vrp_entries` across all 6 SQL engines.
    pub fn create_rpki_rov_vrp_entries_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_pfx_asn"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 vrp_key TEXT PRIMARY KEY,\n\
                 prefix_cidr TEXT NOT NULL,\n\
                 max_length INTEGER NOT NULL,\n\
                 origin_asn INTEGER NOT NULL,\n\
                 trust_anchor_tal TEXT NOT NULL,\n\
                 synced_at_ms INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (prefix_cidr, origin_asn);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 vrp_key VARCHAR(96) PRIMARY KEY,\n\
                 prefix_cidr VARCHAR(64) NOT NULL,\n\
                 max_length BIGINT NOT NULL,\n\
                 origin_asn BIGINT NOT NULL,\n\
                 trust_anchor_tal VARCHAR(64) NOT NULL,\n\
                 synced_at_ms BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (prefix_cidr, origin_asn);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 vrp_key VARCHAR(96) PRIMARY KEY,\n\
                 prefix_cidr VARCHAR(64) NOT NULL,\n\
                 max_length BIGINT NOT NULL,\n\
                 origin_asn BIGINT NOT NULL,\n\
                 trust_anchor_tal VARCHAR(64) NOT NULL,\n\
                 synced_at_ms BIGINT NOT NULL,\n\
                 INDEX {idx} (prefix_cidr, origin_asn)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 vrp_key NVARCHAR(96) PRIMARY KEY,\n\
                 prefix_cidr NVARCHAR(64) NOT NULL,\n\
                 max_length BIGINT NOT NULL,\n\
                 origin_asn BIGINT NOT NULL,\n\
                 trust_anchor_tal NVARCHAR(64) NOT NULL,\n\
                 synced_at_ms BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 vrp_key VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 prefix_cidr VARCHAR2(64 CHAR) NOT NULL,\n\
                 max_length NUMBER(19) NOT NULL,\n\
                 origin_asn NUMBER(19) NOT NULL,\n\
                 trust_anchor_tal VARCHAR2(64 CHAR) NOT NULL,\n\
                 synced_at_ms NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_cxl_nvmeof_tier_allocations` across all 6 SQL engines.
    pub fn create_cxl_nvmeof_tier_allocations_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_sw_tier"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 allocation_id TEXT PRIMARY KEY,\n\
                 fabric_switch_id TEXT NOT NULL,\n\
                 memory_tier TEXT NOT NULL,\n\
                 nvme_nsid INTEGER NOT NULL,\n\
                 allocated_pages_4k INTEGER NOT NULL,\n\
                 rocev2_rkey INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (fabric_switch_id, memory_tier);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 allocation_id VARCHAR(96) PRIMARY KEY,\n\
                 fabric_switch_id VARCHAR(64) NOT NULL,\n\
                 memory_tier VARCHAR(32) NOT NULL,\n\
                 nvme_nsid BIGINT NOT NULL,\n\
                 allocated_pages_4k BIGINT NOT NULL,\n\
                 rocev2_rkey BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (fabric_switch_id, memory_tier);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 allocation_id VARCHAR(96) PRIMARY KEY,\n\
                 fabric_switch_id VARCHAR(64) NOT NULL,\n\
                 memory_tier VARCHAR(32) NOT NULL,\n\
                 nvme_nsid BIGINT NOT NULL,\n\
                 allocated_pages_4k BIGINT NOT NULL,\n\
                 rocev2_rkey BIGINT NOT NULL,\n\
                 INDEX {idx} (fabric_switch_id, memory_tier)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 allocation_id NVARCHAR(96) PRIMARY KEY,\n\
                 fabric_switch_id NVARCHAR(64) NOT NULL,\n\
                 memory_tier NVARCHAR(32) NOT NULL,\n\
                 nvme_nsid BIGINT NOT NULL,\n\
                 allocated_pages_4k BIGINT NOT NULL,\n\
                 rocev2_rkey BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 allocation_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 fabric_switch_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 memory_tier VARCHAR2(32 CHAR) NOT NULL,\n\
                 nvme_nsid NUMBER(19) NOT NULL,\n\
                 allocated_pages_4k NUMBER(19) NOT NULL,\n\
                 rocev2_rkey NUMBER(19) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_dora_nis2_oscal_incidents` across all 6 SQL engines.
    pub fn create_dora_nis2_oscal_incidents_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_sla_st"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 incident_id TEXT PRIMARY KEY,\n\
                 oscal_ssp_id TEXT NOT NULL,\n\
                 cvss_v40_tenth INTEGER NOT NULL,\n\
                 is_major_dora INTEGER NOT NULL,\n\
                 initial_deadline_sec INTEGER NOT NULL,\n\
                 reported_status TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (reported_status, initial_deadline_sec);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 incident_id VARCHAR(96) PRIMARY KEY,\n\
                 oscal_ssp_id VARCHAR(96) NOT NULL,\n\
                 cvss_v40_tenth BIGINT NOT NULL,\n\
                 is_major_dora BIGINT NOT NULL,\n\
                 initial_deadline_sec BIGINT NOT NULL,\n\
                 reported_status VARCHAR(32) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (reported_status, initial_deadline_sec);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 incident_id VARCHAR(96) PRIMARY KEY,\n\
                 oscal_ssp_id VARCHAR(96) NOT NULL,\n\
                 cvss_v40_tenth BIGINT NOT NULL,\n\
                 is_major_dora BIGINT NOT NULL,\n\
                 initial_deadline_sec BIGINT NOT NULL,\n\
                 reported_status VARCHAR(32) NOT NULL,\n\
                 INDEX {idx} (reported_status, initial_deadline_sec)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 incident_id NVARCHAR(96) PRIMARY KEY,\n\
                 oscal_ssp_id NVARCHAR(96) NOT NULL,\n\
                 cvss_v40_tenth BIGINT NOT NULL,\n\
                 is_major_dora BIGINT NOT NULL,\n\
                 initial_deadline_sec BIGINT NOT NULL,\n\
                 reported_status NVARCHAR(32) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 incident_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 oscal_ssp_id VARCHAR2(96 CHAR) NOT NULL,\n\
                 cvss_v40_tenth NUMBER(19) NOT NULL,\n\
                 is_major_dora NUMBER(19) NOT NULL,\n\
                 initial_deadline_sec NUMBER(19) NOT NULL,\n\
                 reported_status VARCHAR2(32 CHAR) NOT NULL\n\
                 )';\n\
                 EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for an RPKI Validated ROA Payload (`VRP`) row.
    pub fn insert_rpki_vrp_entry_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedRpkiVrpRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "vrp_key", &row.vrp_key)?;
        require_non_empty(dialect, "prefix_cidr", &row.prefix_cidr)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "vrp_key",
                "prefix_cidr",
                "max_length",
                "origin_asn",
                "trust_anchor_tal",
                "synced_at_ms",
            ])
            .row([
                SqlValue::Text(row.vrp_key.clone()),
                SqlValue::Text(row.prefix_cidr.clone()),
                SqlValue::Int64(row.max_length),
                SqlValue::Int64(row.origin_asn),
                SqlValue::Text(row.trust_anchor_tal.clone()),
                SqlValue::Int64(row.synced_at_ms),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a CXL 3.0 / NVMe-oF/TCP tiered memory allocation row.
    pub fn insert_cxl_nvmeof_allocation_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedCxlNvmeofAllocationRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "allocation_id", &row.allocation_id)?;
        require_non_empty(dialect, "fabric_switch_id", &row.fabric_switch_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "allocation_id",
                "fabric_switch_id",
                "memory_tier",
                "nvme_nsid",
                "allocated_pages_4k",
                "rocev2_rkey",
            ])
            .row([
                SqlValue::Text(row.allocation_id.clone()),
                SqlValue::Text(row.fabric_switch_id.clone()),
                SqlValue::Text(row.memory_tier.clone()),
                SqlValue::Int64(row.nvme_nsid),
                SqlValue::Int64(row.allocated_pages_4k),
                SqlValue::Int64(row.rocev2_rkey),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an EU DORA / NIS2 / NIST OSCAL 1.1.2 incident row.
    pub fn insert_dora_oscal_incident_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedDoraOscalIncidentRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "incident_id", &row.incident_id)?;
        require_non_empty(dialect, "oscal_ssp_id", &row.oscal_ssp_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "incident_id",
                "oscal_ssp_id",
                "cvss_v40_tenth",
                "is_major_dora",
                "initial_deadline_sec",
                "reported_status",
            ])
            .row([
                SqlValue::Text(row.incident_id.clone()),
                SqlValue::Text(row.oscal_ssp_id.clone()),
                SqlValue::Int64(row.cvss_v40_tenth),
                SqlValue::Int64(row.is_major_dora),
                SqlValue::Int64(row.initial_deadline_sec),
                SqlValue::Text(row.reported_status.clone()),
            ])
            .build()
    }

    /// Parameterized query selecting overdue major EU DORA ICT incidents at `now_epoch_sec`.
    pub fn select_overdue_dora_incidents_query(
        dialect: SqlDialect,
        table_name: &str,
        pending_status: &str,
        now_epoch_sec: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "reported_status", pending_status)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, is_major_dora, initial_deadline_sec, reported_status \
                 FROM {qt} WHERE reported_status = {p1} AND initial_deadline_sec < {p2} \
                 ORDER BY initial_deadline_sec ASC"
            ),
            params: vec![
                SqlValue::Text(pending_status.to_owned()),
                SqlValue::Int64(now_epoch_sec),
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
    fn generates_idempotent_rpki_vrp_cxl_nvmeof_and_dora_oscal_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = NetsecBgpCxlAndDoraOscalSqlCatalog::create_rpki_rov_vrp_entries_ddl(
                dialect,
                DEFAULT_RPKI_ROV_VRP_ENTRIES_TABLE,
            )
            .expect("d1");
            let d2 = NetsecBgpCxlAndDoraOscalSqlCatalog::create_cxl_nvmeof_tier_allocations_ddl(
                dialect,
                DEFAULT_CXL_NVMEOF_TIER_ALLOCATIONS_TABLE,
            )
            .expect("d2");
            let d3 = NetsecBgpCxlAndDoraOscalSqlCatalog::create_dora_nis2_oscal_incidents_ddl(
                dialect,
                DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("prefix_cidr") && d2.contains("allocated_pages_4k"));
            assert!(d3.contains("initial_deadline_sec"));
        }
    }

    #[test]
    fn parameterizes_rpki_cxl_and_dora_queries_across_postgres_mssql_and_oracle() {
        let vrp_row = PersistedRpkiVrpRow {
            vrp_key: "ripe-ncc:203.0.113.0/24-24-AS64512".to_owned(),
            prefix_cidr: "203.0.113.0/24".to_owned(),
            max_length: 24,
            origin_asn: 64_512,
            trust_anchor_tal: "RIPE-NCC-TAL".to_owned(),
            synced_at_ms: 1_762_100_000_000,
        };
        let q_pg = NetsecBgpCxlAndDoraOscalSqlCatalog::insert_rpki_vrp_entry_query(
            SqlDialect::Postgres,
            DEFAULT_RPKI_ROV_VRP_ENTRIES_TABLE,
            &vrp_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let cxl_row = PersistedCxlNvmeofAllocationRow {
            allocation_id: "cxl-alloc-2026-0055".to_owned(),
            fabric_switch_id: "cxl3-sw-rack04".to_owned(),
            memory_tier: "LocalDdr5Tier0".to_owned(),
            nvme_nsid: 1,
            allocated_pages_4k: 4096,
            rocev2_rkey: 0x0A0B_0C0D,
        };
        let q_ms = NetsecBgpCxlAndDoraOscalSqlCatalog::insert_cxl_nvmeof_allocation_query(
            SqlDialect::Mssql,
            DEFAULT_CXL_NVMEOF_TIER_ALLOCATIONS_TABLE,
            &cxl_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora = NetsecBgpCxlAndDoraOscalSqlCatalog::select_overdue_dora_incidents_query(
            SqlDialect::Oracle,
            DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE,
            "PENDING_INITIAL_4H",
            1_762_110_000,
        )
        .expect("oracle overdue dora select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":2"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_dora_fields() {
        assert!(
            NetsecBgpCxlAndDoraOscalSqlCatalog::create_dora_nis2_oscal_incidents_ddl(
                SqlDialect::Postgres,
                "bad; DROP TABLE dora_incidents;--"
            )
            .is_err()
        );
        let bad_dora = PersistedDoraOscalIncidentRow {
            incident_id: "   ".to_owned(),
            oscal_ssp_id: "ssp-core-banking".to_owned(),
            cvss_v40_tenth: 93,
            is_major_dora: 1,
            initial_deadline_sec: 14_400,
            reported_status: "PENDING_INITIAL_4H".to_owned(),
        };
        assert!(
            NetsecBgpCxlAndDoraOscalSqlCatalog::insert_dora_oscal_incident_query(
                SqlDialect::Postgres,
                DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE,
                &bad_dora,
            )
            .is_err()
        );
    }
}
