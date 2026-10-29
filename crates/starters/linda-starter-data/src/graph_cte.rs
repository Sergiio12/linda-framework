//! 6-engine hierarchical tree & organizational graph SQL catalog (`WITH RECURSIVE` vs
//! ANSI `WITH (...)` CTEs for `SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, and `Oracle`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// Default hierarchical organization/category node table name.
pub const DEFAULT_HIERARCHY_NODES_TABLE: &str = "linda_hierarchy_nodes";

/// Maximum permitted recursive CTE traversal depth (`64` levels) preventing runaway cycles.
pub const MAX_RECURSIVE_CTE_DEPTH: u32 = 64;

/// 6-engine SQL catalog for nested organizational units, RBAC/ABAC hierarchy trees, and BOMs.
pub struct HierarchyGraphSqlCatalog;

impl HierarchyGraphSqlCatalog {
    /// Generates idempotent `CREATE TABLE` DDL for `table_name` (`id`, `parent_id`, `tenant_id`, `label`).
    pub fn create_table_ddl(dialect: SqlDialect, table_name: &str) -> Result<String, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" TEXT PRIMARY KEY NOT NULL, \
                 \"parent_id\" TEXT, \
                 \"tenant_id\" TEXT, \
                 \"label\" TEXT NOT NULL)"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" VARCHAR(128) PRIMARY KEY NOT NULL, \
                 \"parent_id\" VARCHAR(128), \
                 \"tenant_id\" VARCHAR(64), \
                 \"label\" VARCHAR(255) NOT NULL)"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `id` VARCHAR(128) PRIMARY KEY NOT NULL, \
                 `parent_id` VARCHAR(128) NULL, \
                 `tenant_id` VARCHAR(64) NULL, \
                 `label` VARCHAR(255) NOT NULL, \
                 INDEX `idx_{table_name}_parent` (`parent_id`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [id] NVARCHAR(128) NOT NULL PRIMARY KEY, \
                 [parent_id] NVARCHAR(128) NULL, \
                 [tenant_id] NVARCHAR(64) NULL, \
                 [label] NVARCHAR(255) NOT NULL);"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"id\" VARCHAR2(128 CHAR) PRIMARY KEY NOT NULL, \
                 \"parent_id\" VARCHAR2(128 CHAR), \
                 \"tenant_id\" VARCHAR2(64 CHAR), \
                 \"label\" VARCHAR2(255 CHAR) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Parameterized cycle-bounded **descendants** recursive CTE starting at `root_id`
    /// (`depth = 0..=bounded_depth`).
    pub fn descendants_cte_sql(
        dialect: SqlDialect,
        table_name: &str,
        root_id: impl Into<SqlValue>,
        max_depth: u32,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier("id")?;
        let q_pid = dialect.quote_identifier("parent_id")?;
        let q_lbl = dialect.quote_identifier("label")?;
        let q_depth = dialect.quote_identifier("depth")?;
        let q_cte = dialect.quote_identifier("linda_tree")?;
        let kw = cte_keyword(dialect);
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let bounded = i64::from(max_depth.clamp(1, MAX_RECURSIVE_CTE_DEPTH));

        let sql = format!(
            "{kw} {q_cte} ({q_id}, {q_pid}, {q_lbl}, {q_depth}) AS (\
             SELECT n.{q_id}, n.{q_pid}, n.{q_lbl}, 0 \
             FROM {q_table} n WHERE n.{q_id} = {p1} \
             UNION ALL \
             SELECT c.{q_id}, c.{q_pid}, c.{q_lbl}, t.{q_depth} + 1 \
             FROM {q_table} c INNER JOIN {q_cte} t ON c.{q_pid} = t.{q_id} \
             WHERE t.{q_depth} < {p2}) \
             SELECT {q_id}, {q_pid}, {q_lbl}, {q_depth} FROM {q_cte} ORDER BY {q_depth} ASC, {q_id} ASC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![root_id.into(), SqlValue::Int64(bounded)],
        })
    }

    /// Parameterized cycle-bounded **ancestors** recursive CTE climbing upward from `leaf_id`
    /// toward the root (`depth = 0..=bounded_depth`).
    pub fn ancestors_cte_sql(
        dialect: SqlDialect,
        table_name: &str,
        leaf_id: impl Into<SqlValue>,
        max_depth: u32,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_id = dialect.quote_identifier("id")?;
        let q_pid = dialect.quote_identifier("parent_id")?;
        let q_lbl = dialect.quote_identifier("label")?;
        let q_depth = dialect.quote_identifier("depth")?;
        let q_cte = dialect.quote_identifier("linda_chain")?;
        let kw = cte_keyword(dialect);
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let bounded = i64::from(max_depth.clamp(1, MAX_RECURSIVE_CTE_DEPTH));

        let sql = format!(
            "{kw} {q_cte} ({q_id}, {q_pid}, {q_lbl}, {q_depth}) AS (\
             SELECT n.{q_id}, n.{q_pid}, n.{q_lbl}, 0 \
             FROM {q_table} n WHERE n.{q_id} = {p1} \
             UNION ALL \
             SELECT p.{q_id}, p.{q_pid}, p.{q_lbl}, t.{q_depth} + 1 \
             FROM {q_table} p INNER JOIN {q_cte} t ON p.{q_id} = t.{q_pid} \
             WHERE t.{q_depth} < {p2}) \
             SELECT {q_id}, {q_pid}, {q_lbl}, {q_depth} FROM {q_cte} ORDER BY {q_depth} ASC"
        );
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![leaf_id.into(), SqlValue::Int64(bounded)],
        })
    }
}

const fn cte_keyword(dialect: SqlDialect) -> &'static str {
    match dialect {
        // MSSQL and Oracle forbid the `RECURSIVE` keyword on recursive CTEs
        SqlDialect::Mssql | SqlDialect::Oracle => "WITH",
        SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
            "WITH RECURSIVE"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_recursive_cte_ancestors_and_descendants_across_six_engines() {
        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let ddl =
                HierarchyGraphSqlCatalog::create_table_ddl(dialect, DEFAULT_HIERARCHY_NODES_TABLE)
                    .expect("hierarchy ddl");
            assert!(ddl.contains("parent_id"));

            let desc = HierarchyGraphSqlCatalog::descendants_cte_sql(
                dialect,
                DEFAULT_HIERARCHY_NODES_TABLE,
                "org-emea",
                12,
            )
            .expect("descendants cte");
            let anc = HierarchyGraphSqlCatalog::ancestors_cte_sql(
                dialect,
                DEFAULT_HIERARCHY_NODES_TABLE,
                "team-madrid",
                999, // clamped to MAX_RECURSIVE_CTE_DEPTH (64)
            )
            .expect("ancestors cte");

            if matches!(dialect, SqlDialect::Mssql | SqlDialect::Oracle) {
                assert!(desc.sql.starts_with("WITH ") && !desc.sql.starts_with("WITH RECURSIVE"));
            } else {
                assert!(desc.sql.starts_with("WITH RECURSIVE "));
            }
            assert_eq!(
                anc.params[1],
                SqlValue::Int64(i64::from(MAX_RECURSIVE_CTE_DEPTH))
            );
        }
    }
}
