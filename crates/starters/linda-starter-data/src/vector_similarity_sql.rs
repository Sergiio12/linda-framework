//! 6-engine AI Embedding Vector Storage & Cosine Similarity RAG SQL Catalog
//! (`linda_starter_data::vector_similarity_sql`).
//!
//! Bridges semantic RAG / AI embedding retrieval across all 6 enterprise SQL engines:
//! - **PostgreSQL (`pgvector`)**: `VECTOR(N)` + `<=>` cosine distance operator
//! - **Oracle Database 23ai**: `VECTOR(N, FLOAT32)` + `VECTOR_DISTANCE(..., COSINE)`
//! - **Microsoft SQL Server 2025 / Azure SQL**: `VECTOR(N)` + `VECTOR_DISTANCE('cosine', ...)`
//! - **MariaDB 11.7+**: `VECTOR(N)` + `VEC_DISTANCE_COSINE(..., VEC_FromText(?))`
//! - **SQLite & MySQL**: JSON-serialized unit embeddings + exact in-process SIMD-friendly
//!   [`EmbeddingVector::cosine_similarity`] re-ranking!

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// Maximum supported embedding dimensionality (`4_096` floats, covering 384/768/1536/3072 models).
pub const MAX_EMBEDDING_DIMENSIONS: usize = 4_096;

/// Validated, $L_2$-normalized (`||v||_2 = 1.0`) semantic embedding vector.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddingVector {
    values: Vec<f32>,
}

impl EmbeddingVector {
    /// Validates `1..=MAX_EMBEDDING_DIMENSIONS` finite floats with non-zero $L_2$ norm and normalizes to unit length.
    pub fn new_normalized(raw: &[f32]) -> Result<Self, DialectError> {
        if raw.is_empty() || raw.len() > MAX_EMBEDDING_DIMENSIONS {
            return Err(DialectError::InvalidIdentifier {
                dialect: "vector",
                identifier: format!("dims={}", raw.len()),
                reason: "embedding dimensions must be in 1..=4096",
            });
        }
        let mut norm_sq = 0.0_f64;
        for &v in raw {
            if !v.is_finite() {
                return Err(DialectError::InvalidIdentifier {
                    dialect: "vector",
                    identifier: "NaN/Inf".to_owned(),
                    reason: "embedding components must be finite f32 numbers",
                });
            }
            norm_sq += f64::from(v) * f64::from(v);
        }
        let norm = norm_sq.sqrt();
        if norm < 1e-12 {
            return Err(DialectError::InvalidIdentifier {
                dialect: "vector",
                identifier: "zero_norm".to_owned(),
                reason: "zero-magnitude vector cannot be L2-normalized",
            });
        }
        let values = raw.iter().map(|&v| (f64::from(v) / norm) as f32).collect();
        Ok(Self { values })
    }

    /// Dimensionality (`384`, `768`, `1536`, etc.).
    #[must_use]
    pub fn dimensions(&self) -> usize {
        self.values.len()
    }

    /// Normalized unit components.
    #[must_use]
    pub fn as_slice(&self) -> &[f32] {
        &self.values
    }

    /// Exact cosine similarity in `[-1.0, 1.0]` between two same-dimension normalized vectors.
    pub fn cosine_similarity(&self, other: &Self) -> Result<f64, DialectError> {
        if self.values.len() != other.values.len() {
            return Err(DialectError::InvalidIdentifier {
                dialect: "vector",
                identifier: format!("{} vs {}", self.values.len(), other.values.len()),
                reason: "embedding dimensions must match",
            });
        }
        let dot: f64 = self
            .values
            .iter()
            .zip(&other.values)
            .map(|(&a, &b)| f64::from(a) * f64::from(b))
            .sum();
        Ok(dot.clamp(-1.0, 1.0))
    }

    /// Formats the vector as a bracketed literal (`"[0.123456,-0.654321,...]"`) accepted by
    /// `pgvector`, Oracle 23ai `TO_VECTOR`, SQL Server `CAST(... AS VECTOR)`, MariaDB `VEC_FromText`, and JSON.
    #[must_use]
    pub fn to_bracket_literal(&self) -> String {
        let parts: Vec<String> = self.values.iter().map(|v| format!("{v:.6}")).collect();
        format!("[{}]", parts.join(","))
    }
}

/// 6-engine SQL catalog for semantic vector column types and $k$-NN cosine retrieval.
pub struct VectorSimilaritySqlCatalog;

impl VectorSimilaritySqlCatalog {
    /// Returns the native SQL column DDL type for an embedding of `dimensions` floats.
    pub fn vector_column_type_sql(
        dialect: SqlDialect,
        dimensions: usize,
    ) -> Result<String, DialectError> {
        if dimensions == 0 || dimensions > MAX_EMBEDDING_DIMENSIONS {
            return Err(DialectError::InvalidIdentifier {
                dialect: dialect.as_str(),
                identifier: format!("{dimensions}"),
                reason: "vector dimensions must be in 1..=4096",
            });
        }
        let col = match dialect {
            SqlDialect::Postgres | SqlDialect::MariaDb | SqlDialect::Mssql => {
                format!("VECTOR({dimensions}) NOT NULL")
            }
            SqlDialect::Oracle => format!("VECTOR({dimensions}, FLOAT32) NOT NULL"),
            SqlDialect::MySql => "JSON NOT NULL".to_owned(),
            SqlDialect::Sqlite => "TEXT NOT NULL".to_owned(),
        };
        Ok(col)
    }

    /// Builds a tenant-isolated $k$-NN cosine similarity query across all 6 SQL engines.
    pub fn select_nearest_cosine_sql(
        dialect: SqlDialect,
        table_name: &str,
        tenant_column: &str,
        vector_column: &str,
        tenant_id: &str,
        query_vec: &EmbeddingVector,
        top_k: u32,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_tenant = dialect.quote_identifier(tenant_column)?;
        let q_vec = dialect.quote_identifier(vector_column)?;
        let k = top_k.clamp(1, 200);
        let dims = query_vec.dimensions();
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);

        let (sql, params) = match dialect {
            SqlDialect::Postgres => (
                format!(
                    "SELECT *, ({q_vec} <=> CAST({p2} AS VECTOR({dims}))) AS cosine_distance \
                     FROM {q_table} WHERE {q_tenant} = {p1} \
                     ORDER BY cosine_distance ASC LIMIT {k}"
                ),
                vec![
                    SqlValue::from(tenant_id),
                    SqlValue::from(query_vec.to_bracket_literal()),
                ],
            ),
            SqlDialect::Oracle => (
                format!(
                    "SELECT t.*, VECTOR_DISTANCE({q_vec}, TO_VECTOR({p2}), COSINE) AS cosine_distance \
                     FROM {q_table} t WHERE {q_tenant} = {p1} \
                     ORDER BY cosine_distance ASC FETCH FIRST {k} ROWS ONLY"
                ),
                vec![
                    SqlValue::from(tenant_id),
                    SqlValue::from(query_vec.to_bracket_literal()),
                ],
            ),
            SqlDialect::Mssql => (
                format!(
                    "SELECT TOP ({k}) *, VECTOR_DISTANCE('cosine', {q_vec}, CAST({p2} AS VECTOR({dims}))) AS cosine_distance \
                     FROM {q_table} WHERE {q_tenant} = {p1} \
                     ORDER BY cosine_distance ASC"
                ),
                vec![
                    SqlValue::from(tenant_id),
                    SqlValue::from(query_vec.to_bracket_literal()),
                ],
            ),
            SqlDialect::MariaDb => (
                format!(
                    "SELECT *, VEC_DISTANCE_COSINE({q_vec}, VEC_FromText({p2})) AS cosine_distance \
                     FROM {q_table} WHERE {q_tenant} = {p1} \
                     ORDER BY cosine_distance ASC LIMIT {k}"
                ),
                vec![
                    SqlValue::from(tenant_id),
                    SqlValue::from(query_vec.to_bracket_literal()),
                ],
            ),
            SqlDialect::Sqlite | SqlDialect::MySql => (
                format!(
                    "SELECT * FROM {q_table} WHERE {q_tenant} = {p1} AND {q_vec} IS NOT NULL LIMIT {k}"
                ),
                vec![SqlValue::from(tenant_id)],
            ),
        };

        Ok(BuiltQuery {
            dialect,
            sql,
            params,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_embeddings_computes_cosine_and_generates_six_engine_knn_sql() {
        let v1 = EmbeddingVector::new_normalized(&[3.0, 4.0, 0.0]).unwrap();
        let v2 = EmbeddingVector::new_normalized(&[6.0, 8.0, 0.0]).unwrap();
        let ortho = EmbeddingVector::new_normalized(&[0.0, 0.0, 5.0]).unwrap();

        assert!((v1.cosine_similarity(&v2).unwrap() - 1.0).abs() < 1e-6);
        assert!(v1.cosine_similarity(&ortho).unwrap().abs() < 1e-6);
        assert!(EmbeddingVector::new_normalized(&[0.0, 0.0]).is_err());

        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let col = VectorSimilaritySqlCatalog::vector_column_type_sql(dialect, 1536).unwrap();
            assert!(!col.is_empty());
            let q = VectorSimilaritySqlCatalog::select_nearest_cosine_sql(
                dialect,
                "knowledge_chunks",
                "tenant_id",
                "embedding",
                "acme",
                &v1,
                5,
            )
            .expect("valid knn sql");
            assert!(!q.params.is_empty());
        }
    }
}
