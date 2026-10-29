//! 6-engine soft-delete (`deleted_at_millis`), GDPR tombstone purge, active-only
//! unique indexes, and optimistic concurrency `version + 1` SQL catalog
//! (`linda_starter_data::soft_delete`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// Default nullable epoch-millisecond tombstone column name.
pub const DEFAULT_DELETED_AT_COLUMN: &str = "deleted_at_millis";

/// 6-engine SQL catalog for soft-deletable and optimistically versioned records.
pub struct SoftDeleteCatalog;

impl SoftDeleteCatalog {
    /// Generates dialect-native unique index DDL enforcing uniqueness ONLY among active
    /// (`deleted_at_millis IS NULL`) rows where supported, so soft-deleted accounts do
    /// not block re-registration of the same email/slug.
    pub fn active_unique_index_ddl(
        dialect: SqlDialect,
        table_name: &str,
        index_name: &str,
        unique_column: &str,
    ) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_idx = dialect.quote_identifier(index_name)?;
        let q_col = dialect.quote_identifier(unique_column)?;
        let q_del = dialect.quote_identifier(DEFAULT_DELETED_AT_COLUMN)?;

        let ddl = match dialect {
            SqlDialect::Sqlite | SqlDialect::Postgres => format!(
                "CREATE UNIQUE INDEX IF NOT EXISTS {q_idx} ON {q_table} ({q_col}) WHERE {q_del} IS NULL"
            ),
            SqlDialect::Mssql => format!(
                "CREATE UNIQUE NONCLUSTERED INDEX {q_idx} ON [dbo].{q_table} ({q_col}) WHERE {q_del} IS NULL"
            ),
            SqlDialect::Oracle => format!(
                "CREATE UNIQUE INDEX {q_idx} ON {q_table} (CASE WHEN {q_del} IS NULL THEN {q_col} ELSE NULL END)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE UNIQUE INDEX {q_idx} ON {q_table} ({q_col}, {q_del})"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized `SELECT` returning an entity by `id` only if `deleted_at_millis IS NULL`.
    pub fn select_active_by_id_sql(
        dialect: SqlDialect,
        table_name: &str,
        id_column: &str,
        id_value: impl Into<SqlValue>,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier(id_column)?;
        let q_del = dialect.quote_identifier(DEFAULT_DELETED_AT_COLUMN)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!("SELECT * FROM {q_table} WHERE {q_id} = {p1} AND {q_del} IS NULL"),
            params: vec![id_value.into()],
        })
    }

    /// Marks an active row as soft-deleted (`SET deleted_at_millis = <ts> WHERE id = <id> AND deleted_at_millis IS NULL`).
    pub fn soft_delete_by_id_sql(
        dialect: SqlDialect,
        table_name: &str,
        id_column: &str,
        id_value: impl Into<SqlValue>,
        deleted_at_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier(id_column)?;
        let q_del = dialect.quote_identifier(DEFAULT_DELETED_AT_COLUMN)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_del} = {p1} WHERE {q_id} = {p2} AND {q_del} IS NULL"
            ),
            params: vec![SqlValue::Int64(deleted_at_millis), id_value.into()],
        })
    }

    /// Restores a soft-deleted row (`SET deleted_at_millis = NULL`).
    pub fn restore_by_id_sql(
        dialect: SqlDialect,
        table_name: &str,
        id_column: &str,
        id_value: impl Into<SqlValue>,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier(id_column)?;
        let q_del = dialect.quote_identifier(DEFAULT_DELETED_AT_COLUMN)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_del} = NULL WHERE {q_id} = {p1} AND {q_del} IS NOT NULL"
            ),
            params: vec![id_value.into()],
        })
    }

    /// Hard-deletes tombstoned rows older than `cutoff_millis` (GDPR retention purge).
    pub fn purge_tombstones_before_sql(
        dialect: SqlDialect,
        table_name: &str,
        cutoff_millis: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_del = dialect.quote_identifier(DEFAULT_DELETED_AT_COLUMN)?;
        let p1 = dialect.placeholder(1);
        Ok(BuiltQuery {
            dialect,
            sql: format!("DELETE FROM {q_table} WHERE {q_del} IS NOT NULL AND {q_del} < {p1}"),
            params: vec![SqlValue::Int64(cutoff_millis)],
        })
    }

    /// Optimistic concurrency compare-and-increment (`version = version + 1`) on an active row.
    pub fn optimistic_version_increment_sql(
        dialect: SqlDialect,
        table_name: &str,
        id_column: &str,
        id_value: impl Into<SqlValue>,
        expected_version: i64,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier(id_column)?;
        let q_ver = dialect.quote_identifier("version")?;
        let q_del = dialect.quote_identifier(DEFAULT_DELETED_AT_COLUMN)?;
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        Ok(BuiltQuery {
            dialect,
            sql: format!(
                "UPDATE {q_table} SET {q_ver} = {q_ver} + 1 \
                 WHERE {q_id} = {p1} AND {q_ver} = {p2} AND {q_del} IS NULL"
            ),
            params: vec![id_value.into(), SqlValue::Int64(expected_version)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_soft_delete_tombstone_purge_and_optimistic_version_sql_for_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let idx = SoftDeleteCatalog::active_unique_index_ddl(
                dialect,
                "users",
                "uq_users_active_email",
                "email",
            )
            .expect("active unique ddl");
            assert!(idx.contains("UNIQUE"));

            let sel = SoftDeleteCatalog::select_active_by_id_sql(dialect, "users", "id", "usr-1")
                .expect("select active");
            assert!(sel.sql.contains("IS NULL"));

            let del = SoftDeleteCatalog::soft_delete_by_id_sql(
                dialect,
                "users",
                "id",
                "usr-1",
                1_760_000_000_000,
            )
            .expect("soft delete");
            assert_eq!(del.params.len(), 2);

            let res =
                SoftDeleteCatalog::restore_by_id_sql(dialect, "users", "id", "usr-1").unwrap();
            assert!(res.sql.contains("IS NOT NULL"));

            let purge =
                SoftDeleteCatalog::purge_tombstones_before_sql(dialect, "users", 1_700_000_000_000)
                    .unwrap();
            assert!(purge.sql.starts_with("DELETE FROM"));

            let cas = SoftDeleteCatalog::optimistic_version_increment_sql(
                dialect, "users", "id", "usr-1", 4,
            )
            .unwrap();
            assert!(cas.sql.contains("+ 1"));
        }

        assert!(SoftDeleteCatalog::select_active_by_id_sql(
            SqlDialect::Postgres,
            "users; DROP TABLE users;--",
            "id",
            "1"
        )
        .is_err());
    }
}
