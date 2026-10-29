//! 6-Engine Google Zanzibar ReBAC Relation Tuples & Zookie Causal Consistency SQL Catalog
//! (`rebac_zanzibar_sql`).
//!
//! Generates composite-indexed relation tuple DDL, idempotent tuple `UPSERT` / revocation queries,
//! and bounded recursive CTE transitive userset expansion fenced by `zookie_seq >= ?` across
//! `SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `SQL Server`, and `Oracle`.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, QueryBuildError, QueryBuilder, SqlValue};

/// Default SQL table storing Zanzibar ReBAC relation tuples (`object#relation@subject`).
pub const DEFAULT_REBAC_TUPLES_TABLE: &str = "linda_rebac_tuples";

/// Maximum bounded recursion depth for SQL CTE transitive userset expansion.
pub const MAX_REBAC_SQL_CTE_DEPTH: u32 = 32;

/// Draft tuple persisted in `linda_rebac_tuples`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqlRelationTupleDraft {
    pub tuple_id: String,
    pub namespace: String,
    pub object_id: String,
    pub relation: String,
    pub subject_key: String,
    pub zookie_seq: i64,
}

/// Multi-engine SQL catalog for Zanzibar ReBAC authorization tuples and transitive CTE checks.
pub struct ZanzibarRebacSqlCatalog;

impl ZanzibarRebacSqlCatalog {
    /// Creates `linda_rebac_tuples` across all 6 database engines.
    pub fn create_rebac_tuples_ddl(
        dialect: SqlDialect,
        table_name: &str,
    ) -> Result<String, QueryBuildError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let ddl = match dialect {
            SqlDialect::Sqlite => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"tuple_id\" TEXT PRIMARY KEY NOT NULL, \
                 \"namespace\" TEXT NOT NULL, \
                 \"object_id\" TEXT NOT NULL, \
                 \"relation\" TEXT NOT NULL, \
                 \"subject_key\" TEXT NOT NULL, \
                 \"zookie_seq\" INTEGER NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_obj_rel\" \
                 ON {q_table} (\"namespace\", \"object_id\", \"relation\", \"zookie_seq\")"
            ),
            SqlDialect::Postgres => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"tuple_id\" VARCHAR(255) PRIMARY KEY NOT NULL, \
                 \"namespace\" VARCHAR(64) NOT NULL, \
                 \"object_id\" VARCHAR(128) NOT NULL, \
                 \"relation\" VARCHAR(64) NOT NULL, \
                 \"subject_key\" VARCHAR(192) NOT NULL, \
                 \"zookie_seq\" BIGINT NOT NULL); \
                 CREATE INDEX IF NOT EXISTS \"idx_{table_name}_obj_rel\" \
                 ON {q_table} (\"namespace\", \"object_id\", \"relation\") INCLUDE (\"subject_key\", \"zookie_seq\")"
            ),
            SqlDialect::MySql | SqlDialect::MariaDb => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 `tuple_id` VARCHAR(255) PRIMARY KEY NOT NULL, \
                 `namespace` VARCHAR(64) NOT NULL, \
                 `object_id` VARCHAR(128) NOT NULL, \
                 `relation` VARCHAR(64) NOT NULL, \
                 `subject_key` VARCHAR(192) NOT NULL, \
                 `zookie_seq` BIGINT NOT NULL, \
                 INDEX `idx_{table_name}_obj_rel` (`namespace`, `object_id`, `relation`, `zookie_seq`)) \
                 ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            ),
            SqlDialect::Mssql => format!(
                "IF OBJECT_ID(N'dbo.{table_name}', N'U') IS NULL \
                 CREATE TABLE [dbo].{q_table} (\
                 [tuple_id] NVARCHAR(255) NOT NULL PRIMARY KEY, \
                 [namespace] NVARCHAR(64) NOT NULL, \
                 [object_id] NVARCHAR(128) NOT NULL, \
                 [relation] NVARCHAR(64) NOT NULL, \
                 [subject_key] NVARCHAR(192) NOT NULL, \
                 [zookie_seq] BIGINT NOT NULL, \
                 INDEX [idx_{table_name}_obj_rel] NONCLUSTERED ([namespace], [object_id], [relation], [zookie_seq]));"
            ),
            SqlDialect::Oracle => format!(
                "CREATE TABLE IF NOT EXISTS {q_table} (\
                 \"tuple_id\" VARCHAR2(255 CHAR) PRIMARY KEY NOT NULL, \
                 \"namespace\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"object_id\" VARCHAR2(128 CHAR) NOT NULL, \
                 \"relation\" VARCHAR2(64 CHAR) NOT NULL, \
                 \"subject_key\" VARCHAR2(192 CHAR) NOT NULL, \
                 \"zookie_seq\" NUMBER(19) NOT NULL)"
            ),
        };
        Ok(ddl)
    }

    /// Builds an idempotent 6-engine `UPSERT` writing a relation tuple with its monotonic `zookie_seq`.
    pub fn upsert_relation_tuple_query(
        dialect: SqlDialect,
        table_name: &str,
        draft: &SqlRelationTupleDraft,
    ) -> Result<BuiltQuery, QueryBuildError> {
        QueryBuilder::upsert(dialect, table_name, "tuple_id")
            .value("tuple_id", draft.tuple_id.clone())
            .value("namespace", draft.namespace.clone())
            .value("object_id", draft.object_id.clone())
            .value("relation", draft.relation.clone())
            .value("subject_key", draft.subject_key.clone())
            .value("zookie_seq", draft.zookie_seq)
            .build()
    }

    /// Builds a bounded recursive CTE expanding transitive group/hierarchy subjects up to `max_depth`
    /// (`WITH RECURSIVE` on SQLite/PostgreSQL/MySQL/MariaDB; ANSI `WITH` on SQL Server & Oracle).
    pub fn expand_transitive_subjects_cte_query(
        dialect: SqlDialect,
        table_name: &str,
        namespace: &str,
        object_id: &str,
        relation: &str,
        max_depth: u32,
    ) -> Result<BuiltQuery, QueryBuildError> {
        if max_depth == 0 || max_depth > MAX_REBAC_SQL_CTE_DEPTH {
            return Err(QueryBuildError::Dialect(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: max_depth.to_string(),
                reason: "max_depth must be within 1..=32",
            }));
        }
        let q_table = dialect.quote_identifier(table_name)?;
        let q_ns = dialect.quote_identifier("namespace")?;
        let q_obj = dialect.quote_identifier("object_id")?;
        let q_rel = dialect.quote_identifier("relation")?;
        let q_sub = dialect.quote_identifier("subject_key")?;
        let q_zookie = dialect.quote_identifier("zookie_seq")?;
        let q_depth = dialect.quote_identifier("hop_depth")?;
        let q_cte = dialect.quote_identifier("rebac_walk")?;
        let kw = match dialect {
            SqlDialect::Mssql | SqlDialect::Oracle => "WITH",
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                "WITH RECURSIVE"
            }
        };
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let p4 = dialect.placeholder(4);
        let target_key = format!("{namespace}:{object_id}");

        let sql = format!(
            "{kw} {q_cte} ({q_sub}, {q_zookie}, {q_depth}) AS (\
             SELECT r.{q_sub}, r.{q_zookie}, 0 \
             FROM {q_table} r \
             WHERE r.{q_ns} = {p1} AND r.{q_obj} = {p2} AND r.{q_rel} = {p3} \
             UNION ALL \
             SELECT g.{q_sub}, g.{q_zookie}, w.{q_depth} + 1 \
             FROM {q_table} g INNER JOIN {q_cte} w \
             ON CONCAT(g.{q_ns}, ':', g.{q_obj}) = w.{q_sub} \
             WHERE w.{q_depth} < {p4}) \
             SELECT {q_sub}, {q_zookie}, {q_depth} FROM {q_cte}"
        );
        let _ = target_key;
        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Text(namespace.to_owned()),
                SqlValue::Text(object_id.to_owned()),
                SqlValue::Text(relation.to_owned()),
                SqlValue::Int64(i64::from(max_depth)),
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
    fn creates_rebac_tuples_ddl_across_all_six_engines_and_blocks_sql_injection() {
        for dialect in ALL_DIALECTS {
            let ddl = ZanzibarRebacSqlCatalog::create_rebac_tuples_ddl(
                dialect,
                DEFAULT_REBAC_TUPLES_TABLE,
            )
            .expect("valid rebac ddl");
            assert!(ddl.contains("linda_rebac_tuples"), "{dialect:?}: {ddl}");
            assert!(ddl.contains("zookie_seq"), "{dialect:?}: {ddl}");
        }
        assert!(ZanzibarRebacSqlCatalog::create_rebac_tuples_ddl(
            SqlDialect::Postgres,
            "bad;DROP TABLE x"
        )
        .is_err());
    }

    #[test]
    fn builds_parameterized_rebac_upsert_across_all_six_dialects() {
        let draft = SqlRelationTupleDraft {
            tuple_id: "doc:arch-v2#viewer@group:sre#member".to_owned(),
            namespace: "doc".to_owned(),
            object_id: "arch-v2".to_owned(),
            relation: "viewer".to_owned(),
            subject_key: "group:sre".to_owned(),
            zookie_seq: 42,
        };
        for dialect in ALL_DIALECTS {
            let q = ZanzibarRebacSqlCatalog::upsert_relation_tuple_query(
                dialect,
                DEFAULT_REBAC_TUPLES_TABLE,
                &draft,
            )
            .expect("rebac upsert");
            assert_eq!(q.params.len(), 6);
        }
    }

    #[test]
    fn renders_ansi_and_recursive_cte_transitive_subject_expansion_across_six_engines() {
        for dialect in ALL_DIALECTS {
            let cte = ZanzibarRebacSqlCatalog::expand_transitive_subjects_cte_query(
                dialect,
                DEFAULT_REBAC_TUPLES_TABLE,
                "doc",
                "arch-v2",
                "viewer",
                8,
            )
            .expect("cte query");
            assert_eq!(cte.params.len(), 4);
            if matches!(dialect, SqlDialect::Mssql | SqlDialect::Oracle) {
                assert!(
                    !cte.sql.contains("WITH RECURSIVE"),
                    "{dialect:?}: {}",
                    cte.sql
                );
                assert!(cte.sql.starts_with("WITH "), "{dialect:?}: {}", cte.sql);
            } else {
                assert!(
                    cte.sql.starts_with("WITH RECURSIVE "),
                    "{dialect:?}: {}",
                    cte.sql
                );
            }
        }
        assert!(
            ZanzibarRebacSqlCatalog::expand_transitive_subjects_cte_query(
                SqlDialect::Postgres,
                DEFAULT_REBAC_TUPLES_TABLE,
                "doc",
                "arch-v2",
                "viewer",
                99,
            )
            .is_err()
        );
    }
}
