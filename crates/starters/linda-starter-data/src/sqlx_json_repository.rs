use crate::{Entity, RepositoryError, SqlxError};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::HashMap;
use std::hash::Hash;
use thiserror::Error;

/// Maximum identifier length supported by the SQLx JSON repository adapters.
pub(crate) const MAX_SQLX_JSON_ID_BYTES: usize = 512;
/// Maximum number of IDs bound to one batch query.
pub(crate) const SQLX_JSON_ID_BATCH_SIZE: usize = 500;

/// `$1, $2, …` placeholders, the spelling PostgreSQL numbers its parameters in.
///
/// Numbering is per dialect, so a build that selects only the other engine
/// still compiles this module with no caller for this helper: the attribute
/// keeps that build warning-free instead of reporting dead code.
#[cfg_attr(not(feature = "postgres"), allow(dead_code))]
pub(crate) fn numbered_placeholders(count: usize) -> String {
    (1..=count)
        .map(|index| format!("${index}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `?, ?, …` placeholders, the spelling MySQL, MariaDB, and SQLite use.
#[cfg_attr(not(any(feature = "mysql", feature = "mariadb")), allow(dead_code))]
pub(crate) fn anonymous_placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

/// `($1, $2), ($3, $4), …` value tuples, one per PostgreSQL row.
#[cfg_attr(not(feature = "postgres"), allow(dead_code))]
pub(crate) fn numbered_value_pairs(count: usize) -> String {
    (0..count)
        .map(|index| {
            let id_parameter = index * 2 + 1;
            format!("(${id_parameter}, ${})", id_parameter + 1)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `(?, ?), (?, ?), …` value tuples, one per MySQL/MariaDB row.
#[cfg_attr(not(any(feature = "mysql", feature = "mariadb")), allow(dead_code))]
pub(crate) fn anonymous_value_pairs(count: usize) -> String {
    vec!["(?, ?)"; count].join(", ")
}

/// Collapses repeated identifiers inside a batch so a multi-row upsert carries
/// each key once, keeping the payload of the last occurrence and the position
/// of the first one.
pub(crate) fn collapse_batch_rows<T, Id, Payload>(
    batch: &[T],
    mut map_entity: impl FnMut(&T) -> Result<(Id, Payload), RepositoryError>,
) -> Result<Vec<(Id, Payload)>, RepositoryError>
where
    Id: Eq + Hash + Clone,
{
    let mut rows = Vec::<(Id, Payload)>::with_capacity(batch.len());
    let mut positions: HashMap<Id, usize> = HashMap::with_capacity(batch.len());
    for entity in batch {
        let (id, payload) = map_entity(entity)?;
        if let Some(position) = positions.get(&id).copied() {
            rows[position].1 = payload;
        } else {
            positions.insert(id.clone(), rows.len());
            rows.push((id, payload));
        }
    }
    Ok(rows)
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

pub(crate) fn entity_id<T, Id>(entity: &T, database: &str) -> Result<String, RepositoryError>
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
        anonymous_placeholders, anonymous_value_pairs, canonical_id, collapse_batch_rows,
        is_valid_table_name, numbered_placeholders, numbered_value_pairs, MAX_SQLX_JSON_ID_BYTES,
    };
    use crate::RepositoryError;

    #[test]
    fn validates_engine_safe_table_names() {
        assert!(is_valid_table_name("customer_records", 63, Some("pg_")));
        assert!(!is_valid_table_name("9records", 63, Some("pg_")));
        assert!(!is_valid_table_name(
            "records; DROP TABLE users",
            63,
            Some("pg_")
        ));
        assert!(!is_valid_table_name("pg_shadow", 63, Some("pg_")));
        assert!(!is_valid_table_name(
            "a".repeat(64).as_str(),
            63,
            Some("pg_")
        ));
        assert!(is_valid_table_name("records", 64, None));
    }

    #[test]
    fn creates_engine_parameter_placeholders() {
        assert_eq!(numbered_placeholders(3), "$1, $2, $3");
        assert_eq!(anonymous_placeholders(3), "?, ?, ?");
        assert_eq!(numbered_value_pairs(2), "($1, $2), ($3, $4)");
        assert_eq!(anonymous_value_pairs(2), "(?, ?), (?, ?)");
    }

    /// Borrowed identifiers mirror the PostgreSQL batch-upsert mapping, whose
    /// `Id` is `&str` tied to the entity slice. Declaring the lifetimes
    /// explicitly keeps the closure usable as `FnMut(&T)` for every borrow of
    /// the batch instead of pinning it to a single inferred lifetime.
    fn borrowed_identifier<'a>(id: &&'a str) -> Result<(&'a str, usize), RepositoryError> {
        Ok((*id, id.len()))
    }

    #[test]
    fn collapses_repeated_batch_identifiers() {
        let batch = vec!["alpha", "beta", "alpha", "gamma", "beta"];
        let collapsed = collapse_batch_rows(&batch, borrowed_identifier);
        assert_eq!(
            collapsed.expect("collapse batch identifiers"),
            vec![("alpha", 5), ("beta", 4), ("gamma", 5)]
        );
    }

    #[test]
    fn propagates_batch_mapping_errors() {
        let batch = vec!["alpha", ""];
        let collapsed = collapse_batch_rows(&batch, |id| {
            if id.is_empty() {
                return Err(RepositoryError::Storage("invalid identifier".to_owned()));
            }
            Ok((*id, id.len()))
        });
        assert!(matches!(collapsed, Err(RepositoryError::Storage(_))));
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
