use crate::{Entity, RepositoryError, SqlxError};
use serde::de::DeserializeOwned;
use serde::Serialize;
use thiserror::Error;

/// Maximum identifier length supported by the SQLx JSON repository adapters.
pub(crate) const MAX_SQLX_JSON_ID_BYTES: usize = 512;
/// Maximum number of IDs bound to one batch query.
pub(crate) const SQLX_JSON_ID_BATCH_SIZE: usize = 500;

pub(crate) fn numbered_placeholders(count: usize) -> String {
    (1..=count)
        .map(|index| format!("${index}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn anonymous_placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

/// Construction errors shared by the PostgreSQL and MySQL JSON repositories.
#[derive(Debug, Error)]
pub enum SqlxJsonRepositoryError {
    /// The table name is not a safe identifier supported by the selected engine.
    #[error("invalid SQLx JSON repository table name `{0}`")]
    InvalidTableName(String),
    /// The table could not be created or accessed.
    #[error(transparent)]
    Sqlx(#[from] SqlxError),
}

pub(crate) fn is_valid_table_name(
    name: &str,
    max_bytes: usize,
    reserved_prefix: Option<&str>,
) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    let has_reserved_prefix = reserved_prefix.is_some_and(|prefix| {
        name.get(..prefix.len())
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(prefix))
    });

    name.len() <= max_bytes
        && (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !has_reserved_prefix
}

pub(crate) fn canonical_id<Id: ToString>(
    id: &Id,
    database: &str,
) -> Result<String, RepositoryError> {
    let id = id.to_string();
    if id.len() > MAX_SQLX_JSON_ID_BYTES {
        return Err(RepositoryError::Storage(format!(
            "{database} JSON repository identifier exceeds the {MAX_SQLX_JSON_ID_BYTES}-byte limit"
        )));
    }
    Ok(id)
}

pub(crate) fn entity_id<T, Id>(
    entity: &T,
    database: &str,
) -> Result<String, RepositoryError>
where
    T: Entity<Id>,
    Id: ToString,
{
    canonical_id(&entity.id(), database)
}

pub(crate) fn serialize_json<T: Serialize>(
    entity: &T,
    database: &str,
) -> Result<String, RepositoryError> {
    serde_json::to_string(entity).map_err(|error| {
        RepositoryError::Storage(format!(
            "{database} JSON repository serialization failed: {error}"
        ))
    })
}

pub(crate) fn deserialize_json<T: DeserializeOwned>(
    payload: &str,
    database: &str,
) -> Result<T, RepositoryError> {
    serde_json::from_str(payload).map_err(|error| {
        RepositoryError::Storage(format!(
            "{database} JSON repository deserialization failed: {error}"
        ))
    })
}

pub(crate) fn map_repository_error(
    database: &str,
    operation: &str,
    error: impl std::fmt::Display,
) -> RepositoryError {
    RepositoryError::Storage(format!(
        "{database} JSON repository {operation} failed: {error}"
    ))
}

pub(crate) fn map_sqlx_error(
    database: &str,
    operation: &str,
    error: sqlx::Error,
) -> RepositoryError {
    map_repository_error(database, operation, SqlxError::from(error))
}

#[cfg(test)]
mod tests {
    use super::{
        anonymous_placeholders, canonical_id, is_valid_table_name, numbered_placeholders,
        MAX_SQLX_JSON_ID_BYTES,
    };
    use crate::RepositoryError;

    #[test]
    fn validates_engine_safe_table_names() {
        assert!(is_valid_table_name("customer_records", 63, Some("pg_")));
        assert!(!is_valid_table_name("9records", 63, Some("pg_")));
        assert!(!is_valid_table_name("records; DROP TABLE users", 63, Some("pg_")));
        assert!(!is_valid_table_name("pg_shadow", 63, Some("pg_")));
        assert!(!is_valid_table_name("a".repeat(64).as_str(), 63, Some("pg_")));
        assert!(is_valid_table_name("records", 64, None));
    }

    #[test]
    fn creates_engine_parameter_placeholders() {
        assert_eq!(numbered_placeholders(3), "$1, $2, $3");
        assert_eq!(anonymous_placeholders(3), "?, ?, ?");
    }

    #[test]
    fn bounds_external_repository_identifiers() {
        assert_eq!(canonical_id(&"id".to_owned(), "MySQL").unwrap(), "id");
        assert!(matches!(
            canonical_id(&"x".repeat(MAX_SQLX_JSON_ID_BYTES + 1), "MySQL"),
            Err(RepositoryError::Storage(_))
        ));
    }
}
