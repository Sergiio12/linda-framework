//! Multi-engine SQL dialect descriptors, strict lexical identifier validation,
//! parameter placeholder formatting, and idempotent JSON-document DDL templates
//! for SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL), and Oracle SQL.

use std::fmt;
use thiserror::Error;

/// Relational engines natively supported by Linda's database connectivity layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SqlDialect {
    /// Embedded SQLite (`sqlite://`, `sqlite::memory:`).
    Sqlite,
    /// PostgreSQL (`postgres://`, `postgresql://`).
    Postgres,
    /// Oracle MySQL (`mysql://`).
    MySql,
    /// MariaDB Server (`mariadb://`, optimized `JSON_VALID` & `VALUE()`).
    MariaDb,
    /// Microsoft SQL Server / Azure SQL (`mssql://`, `sqlserver://`, `Server=...;`).
    Mssql,
    /// Oracle Database (`oracle://`, `jdbc:oracle:thin:`, Easy Connect / TNS).
    Oracle,
}

/// Errors raised when inspecting connection URLs or validating SQL identifiers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DialectError {
    #[error("unsupported or unrecognized database URL scheme in `{0}`")]
    UnknownUrlScheme(String),
    #[error("invalid {dialect} SQL identifier `{identifier}`: {reason}")]
    InvalidIdentifier {
        dialect: &'static str,
        identifier: String,
        reason: &'static str,
    },
}

impl SqlDialect {
    /// Canonical lowercase engine slug used in CLI flags, Actuator, and configuration.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
            Self::MySql => "mysql",
            Self::MariaDb => "mariadb",
            Self::Mssql => "mssql",
            Self::Oracle => "oracle",
        }
    }

    /// Human-readable product name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Sqlite => "SQLite",
            Self::Postgres => "PostgreSQL",
            Self::MySql => "MySQL",
            Self::MariaDb => "MariaDB",
            Self::Mssql => "Microsoft SQL Server",
            Self::Oracle => "Oracle Database",
        }
    }

    /// Parses an engine name (`sqlite`, `postgres`/`postgresql`, `mysql`, `mariadb`,
    /// `mssql`/`sqlserver`, `oracle`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "sqlite" | "sqlite3" => Some(Self::Sqlite),
            "postgres" | "postgresql" | "pg" => Some(Self::Postgres),
            "mysql" => Some(Self::MySql),
            "mariadb" | "maria" => Some(Self::MariaDb),
            "mssql" | "sqlserver" | "sql-server" | "tds" => Some(Self::Mssql),
            "oracle" | "oraclesql" | "oracle-sql" | "oci" => Some(Self::Oracle),
            _ => None,
        }
    }

    /// Detects the SQL dialect from a URI, JDBC URL, or ADO.NET/TNS connection string.
    pub fn from_url(connection_url: &str) -> Result<Self, DialectError> {
        let trimmed = connection_url.trim();
        let lower = trimmed.to_ascii_lowercase();

        if lower.starts_with("sqlite:") {
            return Ok(Self::Sqlite);
        }
        if lower.starts_with("postgres://")
            || lower.starts_with("postgresql://")
            || lower.starts_with("jdbc:postgresql://")
        {
            return Ok(Self::Postgres);
        }
        if lower.starts_with("mariadb://") || lower.starts_with("jdbc:mariadb://") {
            return Ok(Self::MariaDb);
        }
        if lower.starts_with("mysql://") || lower.starts_with("jdbc:mysql://") {
            return Ok(Self::MySql);
        }
        if lower.starts_with("mssql://")
            || lower.starts_with("sqlserver://")
            || lower.starts_with("jdbc:sqlserver://")
        {
            return Ok(Self::Mssql);
        }
        if lower.starts_with("oracle://")
            || lower.starts_with("jdbc:oracle:")
            || lower.starts_with("(description=")
        {
            return Ok(Self::Oracle);
        }
        // ADO.NET / ODBC SQL Server key-value connection string (`Server=...;Database=...;`)
        if trimmed.contains(';')
            && (lower.contains("server=")
                || lower.contains("data source=")
                || lower.contains("addr="))
        {
            return Ok(Self::Mssql);
        }

        let redacted = linda_core::redact_connection_url(trimmed);
        Err(DialectError::UnknownUrlScheme(redacted))
    }

    /// Default TCP listener port (`None` for embedded SQLite).
    pub const fn default_port(self) -> Option<u16> {
        match self {
            Self::Sqlite => None,
            Self::Postgres => Some(5432),
            Self::MySql | Self::MariaDb => Some(3306),
            Self::Mssql => Some(1433),
            Self::Oracle => Some(1521),
        }
    }

    /// Maximum unquoted/quoted identifier length enforced by the engine.
    pub const fn max_identifier_len(self) -> usize {
        match self {
            Self::Postgres => 63,
            Self::MySql | Self::MariaDb => 64,
            Self::Sqlite | Self::Mssql | Self::Oracle => 128,
        }
    }

    /// Lightweight round-trip probe statement used by connection pools and Actuator.
    pub const fn ping_query(self) -> &'static str {
        match self {
            Self::Oracle => "SELECT 1 FROM DUAL",
            Self::Sqlite | Self::Postgres | Self::MySql | Self::MariaDb | Self::Mssql => "SELECT 1",
        }
    }

    /// Formats a 1-based positional bind parameter placeholder (`?`, `$1`, `@P1`, `:1`).
    pub fn placeholder(self, index_1_based: usize) -> String {
        let index = index_1_based.max(1);
        match self {
            Self::Sqlite | Self::MySql | Self::MariaDb => "?".to_owned(),
            Self::Postgres => format!("${index}"),
            Self::Mssql => format!("@P{index}"),
            Self::Oracle => format!(":{index}"),
        }
    }

    /// Validates a table or column identifier against SQL injection and engine limits.
    ///
    /// Identifiers must start with an ASCII letter or `_`, contain only ASCII
    /// alphanumeric characters or `_`, and fit within [`Self::max_identifier_len`].
    pub fn validate_identifier(self, identifier: &str) -> Result<(), DialectError> {
        if identifier.is_empty() {
            return Err(DialectError::InvalidIdentifier {
                dialect: self.as_str(),
                identifier: identifier.to_owned(),
                reason: "identifier must not be empty",
            });
        }
        if identifier.len() > self.max_identifier_len() {
            return Err(DialectError::InvalidIdentifier {
                dialect: self.as_str(),
                identifier: identifier.to_owned(),
                reason: "identifier exceeds maximum engine length",
            });
        }
        let mut chars = identifier.chars();
        let Some(first) = chars.next() else {
            unreachable!();
        };
        if !(first.is_ascii_alphabetic() || first == '_') {
            return Err(DialectError::InvalidIdentifier {
                dialect: self.as_str(),
                identifier: identifier.to_owned(),
                reason: "identifier must start with an ASCII letter or `_`",
            });
        }
        if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
            return Err(DialectError::InvalidIdentifier {
                dialect: self.as_str(),
                identifier: identifier.to_owned(),
                reason: "identifier may only contain ASCII letters, digits, or `_`",
            });
        }
        Ok(())
    }

    /// Validates and wraps `identifier` in the engine's native delimiter (`"x"`, `` `x` ``, `[x]`).
    pub fn quote_identifier(self, identifier: &str) -> Result<String, DialectError> {
        self.validate_identifier(identifier)?;
        Ok(match self {
            Self::Sqlite | Self::Postgres | Self::Oracle => format!("\"{identifier}\""),
            Self::MySql | Self::MariaDb => format!("`{identifier}`"),
            Self::Mssql => format!("[{identifier}]"),
        })
    }

    /// Generates an idempotent DDL statement creating a JSON-document repository table.
    pub fn create_json_table_ddl(self, table_name: &str) -> Result<String, DialectError> {
        let quoted = self.quote_identifier(table_name)?;
        Ok(match self {
            Self::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    \"id\" TEXT PRIMARY KEY NOT NULL, \
                    \"payload\" TEXT NOT NULL\
                )"
            ),
            Self::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    \"id\" TEXT PRIMARY KEY, \
                    \"payload\" JSONB NOT NULL\
                )"
            ),
            Self::MySql => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    `id` VARBINARY(512) NOT NULL PRIMARY KEY, \
                    `payload` LONGTEXT NOT NULL\
                ) ENGINE=InnoDB"
            ),
            Self::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    `id` VARBINARY(512) NOT NULL PRIMARY KEY, \
                    `payload` LONGTEXT NOT NULL CHECK (JSON_VALID(`payload`))\
                ) ENGINE=InnoDB"
            ),
            Self::Mssql => format!(
                "IF OBJECT_ID(N'{quoted}', N'U') IS NULL \
                CREATE TABLE {quoted} (\
                    [id] NVARCHAR(512) NOT NULL PRIMARY KEY, \
                    [payload] NVARCHAR(MAX) NOT NULL CHECK (ISJSON([payload]) = 1)\
                );"
            ),
            Self::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    \"id\" VARCHAR2(512 CHAR) PRIMARY KEY, \
                    \"payload\" CLOB NOT NULL CHECK (\"payload\" IS JSON)\
                )"
            ),
        })
    }

    /// Generates an Oracle 19c+ compatible PL/SQL anonymous block that creates the
    /// JSON document table while ignoring `ORA-00955` (name is already used).
    pub fn create_oracle_19c_json_table_plsql(table_name: &str) -> Result<String, DialectError> {
        Self::Oracle.validate_identifier(table_name)?;
        Ok(format!(
            "BEGIN \
                EXECUTE IMMEDIATE 'CREATE TABLE \"{table_name}\" (\
                    \"id\" VARCHAR2(512 CHAR) PRIMARY KEY, \
                    \"payload\" CLOB NOT NULL CHECK (\"payload\" IS JSON)\
                )'; \
            EXCEPTION \
                WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; \
            END;"
        ))
    }

    /// Official DBeaver `provider` slug for `.dbeaver/data-sources.json`.
    pub const fn dbeaver_provider(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgresql",
            Self::MySql | Self::MariaDb => "mysql",
            Self::Mssql => "sqlserver",
            Self::Oracle => "oracle",
        }
    }

    /// Official DBeaver `driver` slug for `.dbeaver/data-sources.json`.
    pub const fn dbeaver_driver(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite_jdbc",
            Self::Postgres => "postgres-jdbc",
            Self::MySql => "mysql8",
            Self::MariaDb => "mariaDB",
            Self::Mssql => "mssql_jdbc_ms",
            Self::Oracle => "oracle_thin",
        }
    }
}

impl fmt::Display for SqlDialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_six_dialects_from_standard_and_enterprise_urls() {
        assert_eq!(
            SqlDialect::from_url("sqlite://petclinic.db?mode=rwc").unwrap(),
            SqlDialect::Sqlite
        );
        assert_eq!(
            SqlDialect::from_url("postgresql://app:pw@localhost:5432/clinic").unwrap(),
            SqlDialect::Postgres
        );
        assert_eq!(
            SqlDialect::from_url("mysql://app:pw@localhost:3306/clinic").unwrap(),
            SqlDialect::MySql
        );
        assert_eq!(
            SqlDialect::from_url("mariadb://app:pw@localhost:3306/clinic").unwrap(),
            SqlDialect::MariaDb
        );
        assert_eq!(
            SqlDialect::from_url("mssql://sa:Str0ng!@127.0.0.1:1433/clinic").unwrap(),
            SqlDialect::Mssql
        );
        assert_eq!(
            SqlDialect::from_url(
                "Server=tcp:win10-sql,1433;Database=clinic;Integrated Security=SSPI;"
            )
            .unwrap(),
            SqlDialect::Mssql
        );
        assert_eq!(
            SqlDialect::from_url("oracle://system:pw@localhost:1521/FREEPDB1").unwrap(),
            SqlDialect::Oracle
        );
        assert_eq!(
            SqlDialect::from_url("jdbc:oracle:thin:@//localhost:1521/FREEPDB1").unwrap(),
            SqlDialect::Oracle
        );
    }

    #[test]
    fn unknown_url_scheme_redacts_credentials_in_error_message() {
        let err = SqlDialect::from_url("cockroach_custom://admin:TopSecret123@db:26257/app")
            .expect_err("unknown scheme");
        let message = err.to_string();
        assert!(!message.contains("TopSecret123"));
        assert!(message.contains("****"));
    }

    #[test]
    fn quotes_identifiers_per_engine_and_blocks_injection_payloads() {
        assert_eq!(
            SqlDialect::Postgres.quote_identifier("pet_visits").unwrap(),
            "\"pet_visits\""
        );
        assert_eq!(
            SqlDialect::MySql.quote_identifier("pet_visits").unwrap(),
            "`pet_visits`"
        );
        assert_eq!(
            SqlDialect::MariaDb.quote_identifier("pet_visits").unwrap(),
            "`pet_visits`"
        );
        assert_eq!(
            SqlDialect::Mssql.quote_identifier("pet_visits").unwrap(),
            "[pet_visits]"
        );
        assert_eq!(
            SqlDialect::Oracle.quote_identifier("PET_VISITS").unwrap(),
            "\"PET_VISITS\""
        );

        for malicious in [
            "",
            "1pets",
            "pets; DROP TABLE users;--",
            "pets\" OR 1=1",
            "pets`",
            "pets]",
            "dbo.pets",
        ] {
            assert!(SqlDialect::Postgres.quote_identifier(malicious).is_err());
            assert!(SqlDialect::Mssql.quote_identifier(malicious).is_err());
            assert!(SqlDialect::Oracle.quote_identifier(malicious).is_err());
        }

        let len_64 = "a".repeat(64);
        assert!(SqlDialect::Postgres.quote_identifier(&len_64).is_err());
        assert!(SqlDialect::MySql.quote_identifier(&len_64).is_ok());
    }

    #[test]
    fn emits_dialect_placeholders_and_ping_queries() {
        assert_eq!(SqlDialect::Sqlite.placeholder(2), "?");
        assert_eq!(SqlDialect::MySql.placeholder(2), "?");
        assert_eq!(SqlDialect::MariaDb.placeholder(2), "?");
        assert_eq!(SqlDialect::Postgres.placeholder(2), "$2");
        assert_eq!(SqlDialect::Mssql.placeholder(2), "@P2");
        assert_eq!(SqlDialect::Oracle.placeholder(2), ":2");

        assert_eq!(SqlDialect::Oracle.ping_query(), "SELECT 1 FROM DUAL");
        assert_eq!(SqlDialect::Mssql.ping_query(), "SELECT 1");
    }
}
