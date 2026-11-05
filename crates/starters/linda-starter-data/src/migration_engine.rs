//! Multi-dialect SQL migration scanner, CRLF-normalized checksum verifier, and
//! statement splitter supporting PostgreSQL `$$` blocks, SQL Server `GO` batches,
//! and Oracle PL/SQL `/` terminators.

use crate::dialect::{DialectError, SqlDialect};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use thiserror::Error;

/// Default schema-history table name managed by [`MigrationPlan`].
pub const DEFAULT_MIGRATION_TABLE: &str = "_linda_migrations";

/// One versioned `.sql` migration file loaded from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationScript {
    /// Strictly positive monotonically ordered version number (`<version>_<description>.sql`).
    pub version: i64,
    /// Human-readable description parsed from the filename.
    pub description: String,
    /// Original filename within the migrations directory.
    pub filename: String,
    /// Raw SQL content normalized to LF (`\n`) so Windows 10 CRLF checkouts produce
    /// identical checksums to Linux/macOS CI runners.
    pub sql: String,
    /// Deterministic 64-bit FNV-1a checksum over the LF-normalized UTF-8 bytes.
    pub checksum: u64,
}

impl MigrationScript {
    /// Lowercase 16-hex-digit checksum representation stored in `_linda_migrations`.
    pub fn checksum_hex(&self) -> String {
        format!("{:016x}", self.checksum)
    }

    /// Splits [`Self::sql`] into executable statements for `dialect`.
    pub fn statements_for(&self, dialect: SqlDialect) -> Vec<String> {
        split_sql_statements(&self.sql, dialect)
    }
}

/// Record of an already-applied migration retrieved from `_linda_migrations`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedMigration {
    pub version: i64,
    pub description: String,
    pub checksum_hex: String,
}

/// Reconciliation report comparing filesystem [`MigrationPlan`] scripts against
/// applied database records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationStatusReport {
    pub applied: Vec<MigrationScript>,
    pub pending: Vec<MigrationScript>,
    pub checksum_mismatches: Vec<ChecksumMismatch>,
}

/// Checksum drift detected for an already-applied migration version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecksumMismatch {
    pub version: i64,
    pub filename: String,
    pub expected_hex: String,
    pub actual_hex: String,
}

/// Errors raised while scanning, validating, or reconciling SQL migrations.
#[derive(Debug, Error)]
pub enum MigrationEngineError {
    #[error("failed to read migrations directory `{path}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid migration filename `{0}`; expected `<version>_<description>.sql`")]
    InvalidFilename(String),
    #[error("duplicate migration version `{version}` in `{first}` and `{second}`")]
    DuplicateVersion {
        version: i64,
        first: String,
        second: String,
    },
    #[error(
        "migration `{filename}` (version {version}) checksum {actual_hex} differs from applied checksum {expected_hex}"
    )]
    ChecksumDrift {
        version: i64,
        filename: String,
        expected_hex: String,
        actual_hex: String,
    },
    #[error(transparent)]
    Dialect(#[from] DialectError),
}

/// Ordered collection of [`MigrationScript`]s discovered from a directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationPlan {
    scripts: Vec<MigrationScript>,
}

impl MigrationPlan {
    /// Scans `directory` for `*.sql` files following `<version>_<description>.sql`.
    pub fn from_directory(directory: impl AsRef<Path>) -> Result<Self, MigrationEngineError> {
        let dir = directory.as_ref();
        let entries = fs::read_dir(dir).map_err(|source| MigrationEngineError::Io {
            path: dir.display().to_string(),
            source,
        })?;

        let mut by_version: BTreeMap<i64, MigrationScript> = BTreeMap::new();
        for entry in entries {
            let entry = entry.map_err(|source| MigrationEngineError::Io {
                path: dir.display().to_string(),
                source,
            })?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("sql") {
                continue;
            }
            let Some(filename) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let (version, description) = parse_migration_filename(filename)?;
            let raw_sql = fs::read_to_string(&path).map_err(|source| MigrationEngineError::Io {
                path: path.display().to_string(),
                source,
            })?;
            let normalized_sql = normalize_line_endings(&raw_sql);
            let checksum = fnv1a_64(normalized_sql.as_bytes());
            let script = MigrationScript {
                version,
                description,
                filename: filename.to_owned(),
                sql: normalized_sql,
                checksum,
            };

            if let Some(existing) = by_version.insert(version, script) {
                return Err(MigrationEngineError::DuplicateVersion {
                    version,
                    first: existing.filename,
                    second: filename.to_owned(),
                });
            }
        }

        Ok(Self {
            scripts: by_version.into_values().collect(),
        })
    }

    /// Constructs a plan from in-memory `(version, description, sql)` tuples.
    pub fn from_scripts<I, S1, S2>(scripts: I) -> Result<Self, MigrationEngineError>
    where
        I: IntoIterator<Item = (i64, S1, S2)>,
        S1: Into<String>,
        S2: Into<String>,
    {
        let mut by_version: BTreeMap<i64, MigrationScript> = BTreeMap::new();
        for (version, description, sql) in scripts {
            let description = description.into();
            if version <= 0 || description.trim().is_empty() {
                return Err(MigrationEngineError::InvalidFilename(format!(
                    "{version}_{description}.sql"
                )));
            }
            let filename = format!("{version}_{}.sql", description.replace(' ', "_"));
            let normalized = normalize_line_endings(&sql.into());
            let checksum = fnv1a_64(normalized.as_bytes());
            let script = MigrationScript {
                version,
                description,
                filename: filename.clone(),
                sql: normalized,
                checksum,
            };
            if let Some(existing) = by_version.insert(version, script) {
                return Err(MigrationEngineError::DuplicateVersion {
                    version,
                    first: existing.filename,
                    second: filename,
                });
            }
        }
        Ok(Self {
            scripts: by_version.into_values().collect(),
        })
    }

    /// Ordered slice of discovered migration scripts.
    pub fn scripts(&self) -> &[MigrationScript] {
        &self.scripts
    }

    /// Returns `true` when no `.sql` migrations exist.
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    /// Reconciles this plan against `applied_records` from `_linda_migrations`.
    pub fn reconcile(&self, applied_records: &[AppliedMigration]) -> MigrationStatusReport {
        let applied_map: BTreeMap<i64, &AppliedMigration> =
            applied_records.iter().map(|r| (r.version, r)).collect();
        let mut applied = Vec::new();
        let mut pending = Vec::new();
        let mut checksum_mismatches = Vec::new();

        for script in &self.scripts {
            match applied_map.get(&script.version) {
                Some(record) => {
                    let actual_hex = script.checksum_hex();
                    if !record.checksum_hex.eq_ignore_ascii_case(&actual_hex) {
                        checksum_mismatches.push(ChecksumMismatch {
                            version: script.version,
                            filename: script.filename.clone(),
                            expected_hex: record.checksum_hex.clone(),
                            actual_hex,
                        });
                    }
                    applied.push(script.clone());
                }
                None => pending.push(script.clone()),
            }
        }

        MigrationStatusReport {
            applied,
            pending,
            checksum_mismatches,
        }
    }

    /// Validates checksums and returns only the pending scripts in version order.
    pub fn verified_pending(
        &self,
        applied_records: &[AppliedMigration],
    ) -> Result<Vec<MigrationScript>, MigrationEngineError> {
        let report = self.reconcile(applied_records);
        if let Some(mismatch) = report.checksum_mismatches.into_iter().next() {
            return Err(MigrationEngineError::ChecksumDrift {
                version: mismatch.version,
                filename: mismatch.filename,
                expected_hex: mismatch.expected_hex,
                actual_hex: mismatch.actual_hex,
            });
        }
        Ok(report.pending)
    }

    /// Generates the idempotent `_linda_migrations` tracking table DDL for `dialect`.
    pub fn history_table_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, DialectError> {
        let quoted = dialect.quote_identifier(table_name)?;
        Ok(match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    \"version\" INTEGER PRIMARY KEY NOT NULL, \
                    \"description\" TEXT NOT NULL, \
                    \"checksum\" TEXT NOT NULL, \
                    \"applied_at_ms\" INTEGER NOT NULL\
                )"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    \"version\" BIGINT PRIMARY KEY, \
                    \"description\" TEXT NOT NULL, \
                    \"checksum\" VARCHAR(32) NOT NULL, \
                    \"applied_at_ms\" BIGINT NOT NULL\
                )"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {quoted} (\
                    `version` BIGINT NOT NULL PRIMARY KEY, \
                    `description` VARCHAR(255) NOT NULL, \
                    `checksum` VARCHAR(32) NOT NULL, \
                    `applied_at_ms` BIGINT NOT NULL\
                ) ENGINE=InnoDB"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'{quoted}', N'U') IS NULL \
                CREATE TABLE {quoted} (\
                    [version] BIGINT NOT NULL PRIMARY KEY, \
                    [description] NVARCHAR(255) NOT NULL, \
                    [checksum] NVARCHAR(32) NOT NULL, \
                    [applied_at_ms] BIGINT NOT NULL\
                );"
            ),
            SqlDialect::Oracle => format!(
                "BEGIN \
                    EXECUTE IMMEDIATE 'CREATE TABLE {quoted} (\
                        \"version\" NUMBER(19) PRIMARY KEY, \
                        \"description\" VARCHAR2(255 CHAR) NOT NULL, \
                        \"checksum\" VARCHAR2(32 CHAR) NOT NULL, \
                        \"applied_at_ms\" NUMBER(19) NOT NULL\
                    )'; \
                EXCEPTION \
                    WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; \
                END;"
            ),
        })
    }
}

fn parse_migration_filename(filename: &str) -> Result<(i64, String), MigrationEngineError> {
    let Some(stem) = filename.strip_suffix(".sql") else {
        return Err(MigrationEngineError::InvalidFilename(filename.to_owned()));
    };
    let Some((version_raw, description_raw)) = stem.split_once('_') else {
        return Err(MigrationEngineError::InvalidFilename(filename.to_owned()));
    };
    if version_raw.is_empty() || !version_raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(MigrationEngineError::InvalidFilename(filename.to_owned()));
    }
    let version = version_raw
        .parse::<i64>()
        .ok()
        .filter(|&v| v > 0)
        .ok_or_else(|| MigrationEngineError::InvalidFilename(filename.to_owned()))?;
    let description = description_raw.trim().replace('_', " ");
    if description.is_empty() {
        return Err(MigrationEngineError::InvalidFilename(filename.to_owned()));
    }
    Ok((version, description))
}

/// Converts Windows CRLF (`\r\n`) and lone `\r` line endings into LF (`\n`).
pub fn normalize_line_endings(input: &str) -> String {
    if !input.contains('\r') {
        return input.to_owned();
    }
    input.replace("\r\n", "\n").replace('\r', "\n")
}

/// Deterministic 64-bit FNV-1a hash.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Splits a SQL migration script into individual executable statements while
/// respecting string literals, comments, PostgreSQL `$$` dollar-quoting,
/// SQL Server `GO` batch lines, and Oracle PL/SQL `BEGIN ... END;` + `/` blocks.
pub fn split_sql_statements(script: &str, dialect: SqlDialect) -> Vec<String> {
    let normalized = normalize_line_endings(script);

    // First handle line-based batch separators (`GO` on MSSQL, `/` on Oracle).
    if matches!(dialect, SqlDialect::Mssql | SqlDialect::Oracle) {
        let mut batches = Vec::new();
        let mut current = String::new();
        for line in normalized.lines() {
            let trimmed = line.trim();
            let is_mssql_go = dialect == SqlDialect::Mssql && trimmed.eq_ignore_ascii_case("GO");
            let is_oracle_slash = dialect == SqlDialect::Oracle && trimmed == "/";
            if is_mssql_go || is_oracle_slash {
                let candidate = current.trim();
                if !candidate.is_empty() {
                    batches.push(candidate.to_owned());
                }
                current.clear();
            } else {
                current.push_str(line);
                current.push('\n');
            }
        }
        let tail = current.trim();
        if !tail.is_empty() {
            batches.push(tail.to_owned());
        }
        let mut statements = Vec::new();
        for batch in batches {
            let upper = batch.trim_start().to_ascii_uppercase();
            if dialect == SqlDialect::Oracle
                && (upper.starts_with("BEGIN")
                    || upper.starts_with("DECLARE")
                    || upper.starts_with("CREATE OR REPLACE PROCEDURE")
                    || upper.starts_with("CREATE OR REPLACE FUNCTION")
                    || upper.starts_with("CREATE OR REPLACE TRIGGER"))
            {
                statements.push(batch);
            } else {
                statements.extend(split_by_semicolons(&batch));
            }
        }
        return statements;
    }

    split_by_semicolons(&normalized)
}

fn split_by_semicolons(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_dollar = false;

    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();

        if !in_single && !in_double && !in_dollar {
            // Line comment `-- ...`
            if ch == '-' && next == Some('-') {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            // Block comment `/* ... */`
            if ch == '/' && next == Some('*') {
                i += 2;
                while i < chars.len() {
                    if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            // PostgreSQL `$$` dollar-quoted block
            if ch == '$' && next == Some('$') {
                in_dollar = true;
                current.push_str("$$");
                i += 2;
                continue;
            }
            if ch == ';' {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    statements.push(trimmed.to_owned());
                }
                current.clear();
                i += 1;
                continue;
            }
        } else if in_dollar && ch == '$' && next == Some('$') {
            in_dollar = false;
            current.push_str("$$");
            i += 2;
            continue;
        }

        if ch == '\'' && !in_double && !in_dollar {
            if in_single && next == Some('\'') {
                current.push_str("''");
                i += 2;
                continue;
            }
            in_single = !in_single;
        } else if ch == '"' && !in_single && !in_dollar {
            in_double = !in_double;
        }

        current.push(ch);
        i += 1;
    }

    let tail = current.trim();
    if !tail.is_empty() {
        statements.push(tail.to_owned());
    }
    statements
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_and_lf_migrations_produce_identical_checksums_across_windows_and_unix() {
        let unix = MigrationPlan::from_scripts([(
            1,
            "create_pets",
            "CREATE TABLE pets (\n  id BIGINT PRIMARY KEY\n);\n",
        )])
        .unwrap();
        let windows = MigrationPlan::from_scripts([(
            1,
            "create_pets",
            "CREATE TABLE pets (\r\n  id BIGINT PRIMARY KEY\r\n);\r\n",
        )])
        .unwrap();
        assert_eq!(
            unix.scripts()[0].checksum_hex(),
            windows.scripts()[0].checksum_hex()
        );
    }

    #[test]
    fn splits_mssql_go_batches_and_oracle_plsql_blocks_accurately() {
        let mssql_sql =
            "CREATE TABLE [pets] ([id] INT PRIMARY KEY);\nGO\nINSERT INTO [pets] VALUES (1);\nGO\n";
        let mssql_stmts = split_sql_statements(mssql_sql, SqlDialect::Mssql);
        assert_eq!(mssql_stmts.len(), 2);

        let oracle_sql = "BEGIN\n  EXECUTE IMMEDIATE 'CREATE TABLE \"PETS\" (\"ID\" NUMBER PRIMARY KEY)';\nEND;\n/\nINSERT INTO \"PETS\" VALUES (1);\n";
        let oracle_stmts = split_sql_statements(oracle_sql, SqlDialect::Oracle);
        assert_eq!(oracle_stmts.len(), 2);
        assert!(oracle_stmts[0].starts_with("BEGIN"));
        assert!(oracle_stmts[1].starts_with("INSERT INTO"));
    }

    #[test]
    fn detects_duplicate_versions_and_checksum_drift() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("01_init.sql"), "SELECT 1;").unwrap();
        fs::write(dir.path().join("1_other.sql"), "SELECT 2;").unwrap();
        assert!(matches!(
            MigrationPlan::from_directory(dir.path()),
            Err(MigrationEngineError::DuplicateVersion { version: 1, .. })
        ));

        let plan = MigrationPlan::from_scripts([(1, "init", "CREATE TABLE t (id INT);")]).unwrap();
        let tampered = vec![AppliedMigration {
            version: 1,
            description: "init".to_owned(),
            checksum_hex: "0000000000000000".to_owned(),
        }];
        assert!(matches!(
            plan.verified_pending(&tampered),
            Err(MigrationEngineError::ChecksumDrift { version: 1, .. })
        ));
    }
}
