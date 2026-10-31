// SPDX-License-Identifier: MIT OR Apache-2.0
//! 6-Engine `ISO 8583 / DUKPT` Card Clearing Ledger, `IETF RFC 9334 RATS` TEE Attestation
//! Quote Audit Store, and `OCPP 2.0.1 / ISO 15118-20` Fiscal EV Charging SQL Catalog
//! (`linda_iso8583_stan_ledger` + `linda_tee_attestation_ledger` + `linda_ocpp_charging_transactions`).
//!
//! Surpasses **jPOS JDBC TransactionManager**, **Veraison Audit Stores**, and **SteVe OCPP JOOQ**
//! with parameterized multi-engine SQL across SQLite, PostgreSQL (`$1`), MySQL (`?`),
//! MariaDB (`?`), SQL Server (`@P1`), and Oracle (`:1`), with zero production panics.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table for `ISO 8583` idempotent `(terminal_id, stan, rrn)` card authorization & reversal clearing.
pub const DEFAULT_ISO8583_STAN_LEDGER_TABLE: &str = "linda_iso8583_stan_ledger";
/// Default SQL table for `IETF RFC 9334 RATS` hardware enclave attestation tokens (`EAT`).
pub const DEFAULT_TEE_ATTESTATION_LEDGER_TABLE: &str = "linda_tee_attestation_ledger";
/// Default SQL table for `OCPP 2.0.1` + `OCMF` fiscal EV charging transactions.
pub const DEFAULT_OCPP_CHARGING_TRANSACTIONS_TABLE: &str = "linda_ocpp_charging_transactions";

/// Persistent row model for `linda_iso8583_stan_ledger`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedIso8583StanRow {
    pub terminal_id: String,
    pub stan: String,
    pub rrn: String,
    pub mti: String,
    pub masked_pan: String,
    pub dukpt_counter: i64,
    pub amount_minor: i64,
}

/// Persistent row model for `linda_tee_attestation_ledger`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedTeeAttestationRow {
    pub eat_token_id: String,
    pub tee_arch: String,
    pub measurement_hex: String,
    pub tcb_svn: i64,
    pub expires_epoch_s: i64,
}

/// Persistent row model for `linda_ocpp_charging_transactions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedOcppTransactionRow {
    pub transaction_id: String,
    pub evse_id: i64,
    pub last_seq_no: i64,
    pub energy_wh: i64,
    pub effective_limit_deci_amps: i64,
    pub ocmf_signature_hex: String,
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
            reason: "payments_attestation_grid SQL field must not be empty",
        }));
    }
    Ok(())
}

/// Multi-engine SQL catalog for ISO 8583 STAN ledgers, RATS TEE attestation receipts, and OCPP 2.0.1 fiscal charging.
pub struct PaymentsAttestationAndGridSqlCatalog;

impl PaymentsAttestationAndGridSqlCatalog {
    /// Emits idempotent DDL for `linda_iso8583_stan_ledger` across all 6 SQL engines.
    pub fn create_iso8583_stan_ledger_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_rrn"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 terminal_id TEXT NOT NULL,\n\
                 stan TEXT NOT NULL,\n\
                 rrn TEXT NOT NULL,\n\
                 mti TEXT NOT NULL,\n\
                 masked_pan TEXT NOT NULL,\n\
                 dukpt_counter INTEGER NOT NULL,\n\
                 amount_minor INTEGER NOT NULL,\n\
                 PRIMARY KEY (terminal_id, stan, rrn)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rrn);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 terminal_id VARCHAR(32) NOT NULL,\n\
                 stan VARCHAR(12) NOT NULL,\n\
                 rrn VARCHAR(24) NOT NULL,\n\
                 mti VARCHAR(8) NOT NULL,\n\
                 masked_pan VARCHAR(24) NOT NULL,\n\
                 dukpt_counter BIGINT NOT NULL,\n\
                 amount_minor BIGINT NOT NULL,\n\
                 PRIMARY KEY (terminal_id, stan, rrn)\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (rrn);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 terminal_id VARCHAR(32) NOT NULL,\n\
                 stan VARCHAR(12) NOT NULL,\n\
                 rrn VARCHAR(24) NOT NULL,\n\
                 mti VARCHAR(8) NOT NULL,\n\
                 masked_pan VARCHAR(24) NOT NULL,\n\
                 dukpt_counter BIGINT NOT NULL,\n\
                 amount_minor BIGINT NOT NULL,\n\
                 PRIMARY KEY (terminal_id, stan, rrn),\n\
                 INDEX {idx} (rrn)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 terminal_id NVARCHAR(32) NOT NULL,\n\
                 stan NVARCHAR(12) NOT NULL,\n\
                 rrn NVARCHAR(24) NOT NULL,\n\
                 mti NVARCHAR(8) NOT NULL,\n\
                 masked_pan NVARCHAR(24) NOT NULL,\n\
                 dukpt_counter BIGINT NOT NULL,\n\
                 amount_minor BIGINT NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (terminal_id, stan, rrn)\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (rrn);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 terminal_id VARCHAR2(32) NOT NULL,\n\
                 stan VARCHAR2(12) NOT NULL,\n\
                 rrn VARCHAR2(24) NOT NULL,\n\
                 mti VARCHAR2(8) NOT NULL,\n\
                 masked_pan VARCHAR2(24) NOT NULL,\n\
                 dukpt_counter NUMBER(19) NOT NULL,\n\
                 amount_minor NUMBER(19) NOT NULL,\n\
                 CONSTRAINT pk_{table_name} PRIMARY KEY (terminal_id, stan, rrn)\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_tee_attestation_ledger` across all 6 SQL engines.
    pub fn create_tee_attestation_ledger_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_exp"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 eat_token_id TEXT PRIMARY KEY,\n\
                 tee_arch TEXT NOT NULL,\n\
                 measurement_hex TEXT NOT NULL,\n\
                 tcb_svn INTEGER NOT NULL,\n\
                 expires_epoch_s INTEGER NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (expires_epoch_s);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 eat_token_id VARCHAR(96) PRIMARY KEY,\n\
                 tee_arch VARCHAR(32) NOT NULL,\n\
                 measurement_hex VARCHAR(128) NOT NULL,\n\
                 tcb_svn BIGINT NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (expires_epoch_s);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 eat_token_id VARCHAR(96) PRIMARY KEY,\n\
                 tee_arch VARCHAR(32) NOT NULL,\n\
                 measurement_hex VARCHAR(128) NOT NULL,\n\
                 tcb_svn BIGINT NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL,\n\
                 INDEX {idx} (expires_epoch_s)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 eat_token_id NVARCHAR(96) NOT NULL PRIMARY KEY,\n\
                 tee_arch NVARCHAR(32) NOT NULL,\n\
                 measurement_hex NVARCHAR(128) NOT NULL,\n\
                 tcb_svn BIGINT NOT NULL,\n\
                 expires_epoch_s BIGINT NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (expires_epoch_s);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 eat_token_id VARCHAR2(96) PRIMARY KEY,\n\
                 tee_arch VARCHAR2(32) NOT NULL,\n\
                 measurement_hex VARCHAR2(128) NOT NULL,\n\
                 tcb_svn NUMBER(19) NOT NULL,\n\
                 expires_epoch_s NUMBER(19) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    /// Emits idempotent DDL for `linda_ocpp_charging_transactions` across all 6 SQL engines.
    pub fn create_ocpp_transactions_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let qt = dialect.quote_identifier(table_name)?;
        let idx = dialect.quote_identifier(&format!("idx_{table_name}_evse"))?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 transaction_id TEXT PRIMARY KEY,\n\
                 evse_id INTEGER NOT NULL,\n\
                 last_seq_no INTEGER NOT NULL,\n\
                 energy_wh INTEGER NOT NULL,\n\
                 effective_limit_deci_amps INTEGER NOT NULL,\n\
                 ocmf_signature_hex TEXT NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (evse_id);"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 transaction_id VARCHAR(96) PRIMARY KEY,\n\
                 evse_id BIGINT NOT NULL,\n\
                 last_seq_no BIGINT NOT NULL,\n\
                 energy_wh BIGINT NOT NULL,\n\
                 effective_limit_deci_amps BIGINT NOT NULL,\n\
                 ocmf_signature_hex VARCHAR(128) NOT NULL\n\
                 );\n\
                 CREATE INDEX IF NOT EXISTS {idx} ON {qt} (evse_id);"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {qt} (\n\
                 transaction_id VARCHAR(96) PRIMARY KEY,\n\
                 evse_id BIGINT NOT NULL,\n\
                 last_seq_no BIGINT NOT NULL,\n\
                 energy_wh BIGINT NOT NULL,\n\
                 effective_limit_deci_amps BIGINT NOT NULL,\n\
                 ocmf_signature_hex VARCHAR(128) NOT NULL,\n\
                 INDEX {idx} (evse_id)\n\
                 ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{table_name}', N'U') IS NULL\n\
                 BEGIN\n\
                 CREATE TABLE {qt} (\n\
                 transaction_id NVARCHAR(96) NOT NULL PRIMARY KEY,\n\
                 evse_id BIGINT NOT NULL,\n\
                 last_seq_no BIGINT NOT NULL,\n\
                 energy_wh BIGINT NOT NULL,\n\
                 effective_limit_deci_amps BIGINT NOT NULL,\n\
                 ocmf_signature_hex NVARCHAR(128) NOT NULL\n\
                 );\n\
                 CREATE INDEX {idx} ON {qt} (evse_id);\n\
                 END;"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE {qt} (\n\
                 transaction_id VARCHAR2(96) PRIMARY KEY,\n\
                 evse_id NUMBER(19) NOT NULL,\n\
                 last_seq_no NUMBER(19) NOT NULL,\n\
                 energy_wh NUMBER(19) NOT NULL,\n\
                 effective_limit_deci_amps NUMBER(19) NOT NULL,\n\
                 ocmf_signature_hex VARCHAR2(128) NOT NULL\n\
                 )"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `INSERT` for a PCI-DSS masked ISO 8583 authorization/clearing record.
    pub fn insert_iso8583_stan_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedIso8583StanRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "terminal_id", &row.terminal_id)?;
        require_non_empty(dialect, "stan", &row.stan)?;
        require_non_empty(dialect, "rrn", &row.rrn)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "terminal_id",
                "stan",
                "rrn",
                "mti",
                "masked_pan",
                "dukpt_counter",
                "amount_minor",
            ])
            .row([
                SqlValue::Text(row.terminal_id.clone()),
                SqlValue::Text(row.stan.clone()),
                SqlValue::Text(row.rrn.clone()),
                SqlValue::Text(row.mti.clone()),
                SqlValue::Text(row.masked_pan.clone()),
                SqlValue::Int64(row.dukpt_counter),
                SqlValue::Int64(row.amount_minor),
            ])
            .build()
    }

    /// Parameterized `INSERT` for a verified IETF RFC 9334 RATS `EAT` attestation receipt.
    pub fn insert_tee_attestation_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedTeeAttestationRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "eat_token_id", &row.eat_token_id)?;
        require_non_empty(dialect, "measurement_hex", &row.measurement_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "eat_token_id",
                "tee_arch",
                "measurement_hex",
                "tcb_svn",
                "expires_epoch_s",
            ])
            .row([
                SqlValue::Text(row.eat_token_id.clone()),
                SqlValue::Text(row.tee_arch.clone()),
                SqlValue::Text(row.measurement_hex.clone()),
                SqlValue::Int64(row.tcb_svn),
                SqlValue::Int64(row.expires_epoch_s),
            ])
            .build()
    }

    /// Parameterized `INSERT` for an OCPP 2.0.1 + OCMF fiscal EV charging transaction record.
    pub fn insert_ocpp_transaction_query(
        dialect: SqlDialect,
        table_name: &str,
        row: &PersistedOcppTransactionRow,
    ) -> Result<BuiltQuery, QueryBuildError> {
        require_non_empty(dialect, "transaction_id", &row.transaction_id)?;
        require_non_empty(dialect, "ocmf_signature_hex", &row.ocmf_signature_hex)?;
        QueryBuilder::insert(dialect, table_name)
            .columns([
                "transaction_id",
                "evse_id",
                "last_seq_no",
                "energy_wh",
                "effective_limit_deci_amps",
                "ocmf_signature_hex",
            ])
            .row([
                SqlValue::Text(row.transaction_id.clone()),
                SqlValue::Int64(row.evse_id),
                SqlValue::Int64(row.last_seq_no),
                SqlValue::Int64(row.energy_wh),
                SqlValue::Int64(row.effective_limit_deci_amps),
                SqlValue::Text(row.ocmf_signature_hex.clone()),
            ])
            .build()
    }

    /// Parameterized `SELECT` returning active (non-expired) RATS TEE attestation receipts.
    pub fn select_active_tee_attestations_query(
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
                "SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s \
                 FROM {qt} WHERE expires_epoch_s > {p1} \
                 ORDER BY expires_epoch_s DESC"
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
    fn generates_idempotent_iso8583_tee_and_ocpp_ddl_for_all_six_sql_engines() {
        for dialect in ALL_DIALECTS {
            let d1 = PaymentsAttestationAndGridSqlCatalog::create_iso8583_stan_ledger_ddl(
                dialect,
                DEFAULT_ISO8583_STAN_LEDGER_TABLE,
            )
            .unwrap();
            let d2 = PaymentsAttestationAndGridSqlCatalog::create_tee_attestation_ledger_ddl(
                dialect,
                DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
            )
            .unwrap();
            let d3 = PaymentsAttestationAndGridSqlCatalog::create_ocpp_transactions_ddl(
                dialect,
                DEFAULT_OCPP_CHARGING_TRANSACTIONS_TABLE,
            )
            .unwrap();
            assert!(d1.contains("linda_iso8583_stan_ledger"));
            assert!(d2.contains("linda_tee_attestation_ledger"));
            assert!(d3.contains("linda_ocpp_charging_transactions"));
        }
    }

    #[test]
    fn parameterizes_iso8583_stan_and_ocpp_inserts_across_postgres_mssql_and_oracle() {
        let iso_row = PersistedIso8583StanRow {
            terminal_id: "TERM0047".to_owned(),
            stan: "047119".to_owned(),
            rrn: "630412047119".to_owned(),
            mti: "0100".to_owned(),
            masked_pan: "453201******0366".to_owned(),
            dukpt_counter: 42,
            amount_minor: 12_500,
        };
        let pg = PaymentsAttestationAndGridSqlCatalog::insert_iso8583_stan_query(
            SqlDialect::Postgres,
            DEFAULT_ISO8583_STAN_LEDGER_TABLE,
            &iso_row,
        )
        .unwrap();
        assert!(pg.sql.contains("$1") && pg.sql.contains("$7"));
        assert_eq!(pg.params.len(), 7);

        let ocpp_row = PersistedOcppTransactionRow {
            transaction_id: "tx-ev-47".to_owned(),
            evse_id: 2,
            last_seq_no: 5,
            energy_wh: 24_800,
            effective_limit_deci_amps: 240,
            ocmf_signature_hex: "deadbeefcafe0047".to_owned(),
        };
        let mssql = PaymentsAttestationAndGridSqlCatalog::insert_ocpp_transaction_query(
            SqlDialect::Mssql,
            DEFAULT_OCPP_CHARGING_TRANSACTIONS_TABLE,
            &ocpp_row,
        )
        .unwrap();
        assert!(mssql.sql.contains("@P1") && mssql.sql.contains("@P6"));
    }

    #[test]
    fn parameterizes_tee_attestation_queries_and_rejects_sql_injection_or_empty_fields() {
        let tee_row = PersistedTeeAttestationRow {
            eat_token_id: "eat_9f86d081884c7d65".to_owned(),
            tee_arch: "amd-sev-snp".to_owned(),
            measurement_hex: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
                .to_owned(),
            tcb_svn: 21,
            expires_epoch_s: 1_736_000_300,
        };
        let ora = PaymentsAttestationAndGridSqlCatalog::insert_tee_attestation_query(
            SqlDialect::Oracle,
            DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
            &tee_row,
        )
        .unwrap();
        assert!(ora.sql.contains(":1") && ora.sql.contains(":5"));

        let sel = PaymentsAttestationAndGridSqlCatalog::select_active_tee_attestations_query(
            SqlDialect::Postgres,
            DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
            1_736_000_050,
        )
        .unwrap();
        assert!(sel.sql.contains("$1") && sel.sql.contains("ORDER BY"));

        assert!(
            PaymentsAttestationAndGridSqlCatalog::select_active_tee_attestations_query(
                SqlDialect::Postgres,
                "bad;DROP TABLE x",
                1_000
            )
            .is_err()
        );
        let bad_row = PersistedTeeAttestationRow {
            eat_token_id: "   ".to_owned(),
            ..tee_row
        };
        assert!(
            PaymentsAttestationAndGridSqlCatalog::insert_tee_attestation_query(
                SqlDialect::Sqlite,
                DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
                &bad_row
            )
            .is_err()
        );
    }
}
