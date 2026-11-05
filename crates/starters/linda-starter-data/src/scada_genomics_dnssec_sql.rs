// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine Utility Substation SCADA & Synchrophasor Grid (`Modbus TCP` / `IEEE 1815 DNP3-SAv5` /
//! `IEEE C37.118.2 PMU`), Clinical Precision Genomics & CRISPR Safety (`SAM CIGAR` / `VCF v4.3`
//! `HWE` / `SpCas9` Off-Target), and Authoritative `DNSSEC` / `DANE TLSA` / `RFC 6962 CT` SQL
//! Catalog (`linda_scada_dnp3_pmu_events`, `linda_genomics_vcf_crispr_calls`, and
//! `linda_dnssec_dane_ct_audits`).
//!
//! Parameterized across SQLite (`?1`), PostgreSQL (`$1`), MySQL (`?`), MariaDB (`?`),
//! SQL Server (`@P1`), and Oracle (`:1`) with zero production panics (`AUD-07`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for Utility Substation DNP3-SAv5 / Modbus / IEEE C37.118.2 PMU events.
pub const DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE: &str = "linda_scada_dnp3_pmu_events";
/// Default SQL table for Clinical Genomics VCF v4.3 / Hardy-Weinberg & CRISPR-Cas9 calls.
pub const DEFAULT_GENOMICS_VCF_CRISPR_CALLS_TABLE: &str = "linda_genomics_vcf_crispr_calls";
/// Default SQL table for Authoritative DNSSEC, DANE TLSA & RFC 6962 Certificate Transparency audits.
pub const DEFAULT_DNSSEC_DANE_CT_AUDITS_TABLE: &str = "linda_dnssec_dane_ct_audits";

/// Persistent row model for `linda_scada_dnp3_pmu_events`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedScadaDnp3PmuRow {
    pub event_id: String,
    pub substation_id: String,
    pub dnp3_sav5_ksq: i64,
    pub pmu_idcode: i64,
    pub rocof_mhz_per_sec: i64,
    pub protection_verdict: String,
}

/// Persistent row model for `linda_genomics_vcf_crispr_calls`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedGenomicsVcfCrisprRow {
    pub call_id: String,
    pub sample_accession: String,
    pub contig_pos_1based: i64,
    pub q30_bases_bps: i64,
    pub hwe_milli_chi2: i64,
    pub crispr_specificity_bps: i64,
}

/// Persistent row model for `linda_dnssec_dane_ct_audits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedDnssecDaneCtRow {
    pub audit_id: String,
    pub fqdn_zone: String,
    pub dnskey_tag: i64,
    pub dane_usage: i64,
    pub ct_distinct_operators: i64,
    pub policy_verdict: String,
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
            reason: "scada_genomics_dnssec SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog (#56) for Substation SCADA/PMU events, Genomics/CRISPR calls, and DNSSEC/DANE/CT audits.
pub struct ScadaDnp3GenomicsAndDnssecDaneSqlCatalog;

impl ScadaDnp3GenomicsAndDnssecDaneSqlCatalog {
    /// Emits idempotent DDL for `linda_scada_dnp3_pmu_events` across all 6 SQL engines.
    pub fn create_scada_dnp3_pmu_events_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_substation_rocof"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id TEXT PRIMARY KEY,\n\
                 substation_id TEXT NOT NULL,\n\
                 dnp3_sav5_ksq INTEGER NOT NULL,\n\
                 pmu_idcode INTEGER NOT NULL,\n\
                 rocof_mhz_per_sec INTEGER NOT NULL,\n\
                 protection_verdict TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (substation_id, rocof_mhz_per_sec);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 substation_id VARCHAR(64) NOT NULL,\n\
                 dnp3_sav5_ksq BIGINT NOT NULL,\n\
                 pmu_idcode BIGINT NOT NULL,\n\
                 rocof_mhz_per_sec BIGINT NOT NULL,\n\
                 protection_verdict VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (substation_id, rocof_mhz_per_sec);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 event_id VARCHAR(96) PRIMARY KEY,\n\
                 substation_id VARCHAR(64) NOT NULL,\n\
                 dnp3_sav5_ksq BIGINT NOT NULL,\n\
                 pmu_idcode BIGINT NOT NULL,\n\
                 rocof_mhz_per_sec BIGINT NOT NULL,\n\
                 protection_verdict VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (substation_id, rocof_mhz_per_sec)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 event_id NVARCHAR(96) PRIMARY KEY,\n\
                 substation_id NVARCHAR(64) NOT NULL,\n\
                 dnp3_sav5_ksq BIGINT NOT NULL,\n\
                 pmu_idcode BIGINT NOT NULL,\n\
                 rocof_mhz_per_sec BIGINT NOT NULL,\n\
                 protection_verdict NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 event_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 substation_id VARCHAR2(64 CHAR) NOT NULL,\n\
                 dnp3_sav5_ksq NUMBER(19) NOT NULL,\n\
                 pmu_idcode NUMBER(10) NOT NULL,\n\
                 rocof_mhz_per_sec NUMBER(10) NOT NULL,\n\
                 protection_verdict VARCHAR2(48 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_genomics_vcf_crispr_calls` across all 6 SQL engines.
    pub fn create_genomics_vcf_crispr_calls_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_sample_spec"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 call_id TEXT PRIMARY KEY,\n\
                 sample_accession TEXT NOT NULL,\n\
                 contig_pos_1based INTEGER NOT NULL,\n\
                 q30_bases_bps INTEGER NOT NULL,\n\
                 hwe_milli_chi2 INTEGER NOT NULL,\n\
                 crispr_specificity_bps INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (sample_accession, crispr_specificity_bps);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 call_id VARCHAR(96) PRIMARY KEY,\n\
                 sample_accession VARCHAR(64) NOT NULL,\n\
                 contig_pos_1based BIGINT NOT NULL,\n\
                 q30_bases_bps BIGINT NOT NULL,\n\
                 hwe_milli_chi2 BIGINT NOT NULL,\n\
                 crispr_specificity_bps BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (sample_accession, crispr_specificity_bps);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 call_id VARCHAR(96) PRIMARY KEY,\n\
                 sample_accession VARCHAR(64) NOT NULL,\n\
                 contig_pos_1based BIGINT NOT NULL,\n\
                 q30_bases_bps BIGINT NOT NULL,\n\
                 hwe_milli_chi2 BIGINT NOT NULL,\n\
                 crispr_specificity_bps BIGINT NOT NULL,\n\
                 INDEX {idx} (sample_accession, crispr_specificity_bps)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 call_id NVARCHAR(96) PRIMARY KEY,\n\
                 sample_accession NVARCHAR(64) NOT NULL,\n\
                 contig_pos_1based BIGINT NOT NULL,\n\
                 q30_bases_bps BIGINT NOT NULL,\n\
                 hwe_milli_chi2 BIGINT NOT NULL,\n\
                 crispr_specificity_bps BIGINT NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 call_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 sample_accession VARCHAR2(64 CHAR) NOT NULL,\n\
                 contig_pos_1based NUMBER(19) NOT NULL,\n\
                 q30_bases_bps NUMBER(10) NOT NULL,\n\
                 hwe_milli_chi2 NUMBER(19) NOT NULL,\n\
                 crispr_specificity_bps NUMBER(10) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_dnssec_dane_ct_audits` across all 6 SQL engines.
    pub fn create_dnssec_dane_ct_audits_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_zone_ops"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 audit_id TEXT PRIMARY KEY,\n\
                 fqdn_zone TEXT NOT NULL,\n\
                 dnskey_tag INTEGER NOT NULL,\n\
                 dane_usage INTEGER NOT NULL,\n\
                 ct_distinct_operators INTEGER NOT NULL,\n\
                 policy_verdict TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (fqdn_zone, ct_distinct_operators);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 audit_id VARCHAR(96) PRIMARY KEY,\n\
                 fqdn_zone VARCHAR(128) NOT NULL,\n\
                 dnskey_tag BIGINT NOT NULL,\n\
                 dane_usage BIGINT NOT NULL,\n\
                 ct_distinct_operators BIGINT NOT NULL,\n\
                 policy_verdict VARCHAR(48) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (fqdn_zone, ct_distinct_operators);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 audit_id VARCHAR(96) PRIMARY KEY,\n\
                 fqdn_zone VARCHAR(128) NOT NULL,\n\
                 dnskey_tag BIGINT NOT NULL,\n\
                 dane_usage BIGINT NOT NULL,\n\
                 ct_distinct_operators BIGINT NOT NULL,\n\
                 policy_verdict VARCHAR(48) NOT NULL,\n\
                 INDEX {idx} (fqdn_zone, ct_distinct_operators)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 CREATE TABLE {qt} (\n\
                 audit_id NVARCHAR(96) PRIMARY KEY,\n\
                 fqdn_zone NVARCHAR(128) NOT NULL,\n\
                 dnskey_tag BIGINT NOT NULL,\n\
                 dane_usage BIGINT NOT NULL,\n\
                 ct_distinct_operators BIGINT NOT NULL,\n\
                 policy_verdict NVARCHAR(48) NOT NULL\n\
                 );"
            ),
            SqlDialect::Oracle => format!(
                "DECLARE e_exists EXCEPTION; PRAGMA EXCEPTION_INIT(e_exists, -955); BEGIN\n\
                 EXECUTE IMMEDIATE 'CREATE TABLE {qt} (\n\
                 audit_id VARCHAR2(96 CHAR) PRIMARY KEY,\n\
                 fqdn_zone VARCHAR2(128 CHAR) NOT NULL,\n\
                 dnskey_tag NUMBER(10) NOT NULL,\n\
                 dane_usage NUMBER(5) NOT NULL,\n\
                 ct_distinct_operators NUMBER(5) NOT NULL,\n\
                 policy_verdict VARCHAR2(48 CHAR) NOT NULL\n\
                 )'; EXCEPTION WHEN e_exists THEN NULL; END;"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a Substation DNP3-SAv5 / IEEE C37.118.2 PMU event row.
    pub fn insert_scada_dnp3_pmu_event_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedScadaDnp3PmuRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "event_id", &row.event_id)?;
        require_non_empty(dialect, "substation_id", &row.substation_id)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "event_id",
                "substation_id",
                "dnp3_sav5_ksq",
                "pmu_idcode",
                "rocof_mhz_per_sec",
                "protection_verdict",
            ])
            .row([
                SqlValue::Text(row.event_id.clone()),
                SqlValue::Text(row.substation_id.clone()),
                SqlValue::Int64(row.dnp3_sav5_ksq),
                SqlValue::Int64(row.pmu_idcode),
                SqlValue::Int64(row.rocof_mhz_per_sec),
                SqlValue::Text(row.protection_verdict.clone()),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a Clinical Genomics VCF v4.3 / HWE & CRISPR-Cas9 call row.
    pub fn insert_genomics_vcf_crispr_call_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedGenomicsVcfCrisprRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "call_id", &row.call_id)?;
        require_non_empty(dialect, "sample_accession", &row.sample_accession)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "call_id",
                "sample_accession",
                "contig_pos_1based",
                "q30_bases_bps",
                "hwe_milli_chi2",
                "crispr_specificity_bps",
            ])
            .row([
                SqlValue::Text(row.call_id.clone()),
                SqlValue::Text(row.sample_accession.clone()),
                SqlValue::Int64(row.contig_pos_1based),
                SqlValue::Int64(row.q30_bases_bps),
                SqlValue::Int64(row.hwe_milli_chi2),
                SqlValue::Int64(row.crispr_specificity_bps),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an Authoritative DNSSEC, DANE TLSA & RFC 6962 CT audit row.
    pub fn insert_dnssec_dane_ct_audit_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedDnssecDaneCtRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "audit_id", &row.audit_id)?;
        require_non_empty(dialect, "fqdn_zone", &row.fqdn_zone)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "audit_id",
                "fqdn_zone",
                "dnskey_tag",
                "dane_usage",
                "ct_distinct_operators",
                "policy_verdict",
            ])
            .row([
                SqlValue::Text(row.audit_id.clone()),
                SqlValue::Text(row.fqdn_zone.clone()),
                SqlValue::Int64(row.dnskey_tag),
                SqlValue::Int64(row.dane_usage),
                SqlValue::Int64(row.ct_distinct_operators),
                SqlValue::Text(row.policy_verdict.clone()),
            ])
            .build()
    }

    /// Parameterized query selecting PMU synchrophasor events on `substation_id` exceeding `min_abs_rocof_mhz_s`.
    pub fn select_rocof_islanding_trips_query(
        dialect: SqlDialect,
        table_name: &str,
        substation_id: &str,
        min_abs_rocof_mhz_s: i64,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "substation_id", substation_id)?;
        let qt = dialect
            .quote_identifier(table_name)
            .map_err(QueryBuildError::Dialect)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict \
                 FROM {qt} WHERE substation_id = {p1} AND (rocof_mhz_per_sec >= {p2} OR rocof_mhz_per_sec <= {p3}) \
                 ORDER BY dnp3_sav5_ksq DESC"
            ),
            params: vec![
                SqlValue::Text(substation_id.to_owned()),
                SqlValue::Int64(min_abs_rocof_mhz_s),
                SqlValue::Int64(min_abs_rocof_mhz_s.saturating_neg()),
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
    fn generates_idempotent_scada_pmu_genomics_crispr_and_dnssec_dane_ct_ddl_for_all_six_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::create_scada_dnp3_pmu_events_ddl(
                dialect,
                DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
            )
            .expect("d1");
            let d2 =
                ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::create_genomics_vcf_crispr_calls_ddl(
                    dialect,
                    DEFAULT_GENOMICS_VCF_CRISPR_CALLS_TABLE,
                )
                .expect("d2");
            let d3 = ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::create_dnssec_dane_ct_audits_ddl(
                dialect,
                DEFAULT_DNSSEC_DANE_CT_AUDITS_TABLE,
            )
            .expect("d3");
            assert!(d1.contains("rocof_mhz_per_sec") && d2.contains("crispr_specificity_bps"));
            assert!(d3.contains("ct_distinct_operators"));
        }
    }

    #[test]
    fn parameterizes_scada_genomics_and_dnssec_queries_across_postgres_mssql_and_oracle() {
        let pmu_row = PersistedScadaDnp3PmuRow {
            event_id: "pmu-evt-2026-0058".to_owned(),
            substation_id: "CACERES-400KV-SUB01".to_owned(),
            dnp3_sav5_ksq: 42,
            pmu_idcode: 401,
            rocof_mhz_per_sec: -1_350,
            protection_verdict: "RocofAntiIslandingTrip".to_owned(),
        };
        let q_pg = ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::insert_scada_dnp3_pmu_event_query(
            SqlDialect::Postgres,
            DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
            &pmu_row,
        )
        .expect("pg insert");
        assert!(q_pg.sql.contains("$1") && q_pg.sql.contains("$6"));

        let gen_row = PersistedGenomicsVcfCrisprRow {
            call_id: "vcf-call-58-0001".to_owned(),
            sample_accession: "HG002-GRCH38".to_owned(),
            contig_pos_1based: 43_044_295,
            q30_bases_bps: 9_650,
            hwe_milli_chi2: 420,
            crispr_specificity_bps: 9_600,
        };
        let q_ms = ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::insert_genomics_vcf_crispr_call_query(
            SqlDialect::Mssql,
            DEFAULT_GENOMICS_VCF_CRISPR_CALLS_TABLE,
            &gen_row,
        )
        .expect("mssql insert");
        assert!(q_ms.sql.contains("@P1") && q_ms.sql.contains("@P6"));

        let sel_ora = ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::select_rocof_islanding_trips_query(
            SqlDialect::Oracle,
            DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
            "CACERES-400KV-SUB01",
            1_000,
        )
        .expect("oracle select");
        assert!(sel_ora.sql.contains(":1") && sel_ora.sql.contains(":3"));
    }

    #[test]
    fn blocks_sql_injection_identifiers_and_empty_scada_genomics_dnssec_fields() {
        assert!(
            ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::create_scada_dnp3_pmu_events_ddl(
                SqlDialect::Postgres,
                "linda_pmu; DROP TABLE grid;--"
            )
            .is_err()
        );
        assert!(
            ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::select_rocof_islanding_trips_query(
                SqlDialect::Sqlite,
                DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
                "   ",
                1_000,
            )
            .is_err()
        );
    }
}
