//! $O(1)$ Keyset (cursor / seek) pagination across all 6 SQL dialects and
//! composable Clean Architecture [`Specification`] predicates.
//!
//! Traditional `OFFSET` pagination scans and discards $O(\text{offset})$ rows on
//! large tables. [`build_keyset_select`] emits indexed lexicographic seek queries
//! (`(sort_col > ? OR (sort_col = ? AND id > ?))`) with `limit + 1` lookahead across
//! SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (T-SQL), and Oracle SQL,
//! paired with integrity-checked URL-safe [`SeekCursor`] tokens.

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SortDirection, SqlValue};
use std::sync::Arc;
use thiserror::Error;

/// Maximum page size accepted by [`KeysetPageRequest::new`].
pub const MAX_KEYSET_LIMIT: usize = 1_000;

/// Typed scalar sort value carried inside a [`SeekCursor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeekValue {
    /// 64-bit signed integer sort key (e.g. epoch millis or sequence number).
    Int64(i64),
    /// UTF-8 string sort key (e.g. ISO-8601 timestamp, slug, or UUID).
    Text(String),
}

impl From<i64> for SeekValue {
    fn from(value: i64) -> Self {
        Self::Int64(value)
    }
}

impl From<&str> for SeekValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for SeekValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<SeekValue> for SqlValue {
    fn from(value: SeekValue) -> Self {
        match value {
            SeekValue::Int64(n) => Self::Int64(n),
            SeekValue::Text(s) => Self::Text(s),
        }
    }
}

/// Errors raised when decoding a [`SeekCursor`] or constructing a keyset query.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CursorError {
    #[error(transparent)]
    Dialect(#[from] DialectError),
    #[error("keyset page limit must be in 1..={MAX_KEYSET_LIMIT}, got {0}")]
    InvalidLimit(usize),
    #[error("keyset tie-breaker ID must not be empty")]
    EmptyTieBreaker,
    #[error("keyset select requires at least one projected column")]
    EmptyProjection,
    #[error("malformed seek cursor token")]
    MalformedToken,
    #[error("seek cursor integrity checksum mismatch")]
    IntegrityCheckFailed,
}

/// Opaque, integrity-checked cursor pointing at the last item of a keyset page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeekCursor {
    sort_value: SeekValue,
    tie_breaker_id: String,
}

impl SeekCursor {
    /// Constructs a validated cursor from a primary sort value and unique tie-breaker ID.
    pub fn new(
        sort_value: impl Into<SeekValue>,
        tie_breaker_id: impl Into<String>,
    ) -> Result<Self, CursorError> {
        let tie_breaker_id = tie_breaker_id.into();
        if tie_breaker_id.is_empty() {
            return Err(CursorError::EmptyTieBreaker);
        }
        Ok(Self {
            sort_value: sort_value.into(),
            tie_breaker_id,
        })
    }

    /// Primary sort key value.
    pub fn sort_value(&self) -> &SeekValue {
        &self.sort_value
    }

    /// Unique tie-breaker identifier (`id`).
    pub fn tie_breaker_id(&self) -> &str {
        &self.tie_breaker_id
    }

    /// Encodes the cursor as an unpadded URL-safe Base64 (`RFC 4648 §5`) token
    /// protected by a 32-bit FNV-1a integrity checksum.
    pub fn encode(&self) -> String {
        let payload = match &self.sort_value {
            SeekValue::Int64(n) => {
                let s = n.to_string();
                format!("i:{}:{s}:{}", s.len(), self.tie_breaker_id)
            }
            SeekValue::Text(t) => {
                format!("t:{}:{t}:{}", t.len(), self.tie_breaker_id)
            }
        };
        let checksum = fnv1a_32(payload.as_bytes());
        let framed = format!("v1:{checksum:08x}:{payload}");
        base64url_encode(framed.as_bytes())
    }

    /// Decodes and verifies a URL-safe Base64 token previously produced by [`Self::encode`].
    pub fn decode(token: &str) -> Result<Self, CursorError> {
        let bytes = base64url_decode(token.trim())?;
        let text = std::str::from_utf8(&bytes).map_err(|_| CursorError::MalformedToken)?;
        let rest = text
            .strip_prefix("v1:")
            .ok_or(CursorError::MalformedToken)?;
        let (hex_crc, payload) = rest.split_once(':').ok_or(CursorError::MalformedToken)?;
        if hex_crc.len() != 8 {
            return Err(CursorError::MalformedToken);
        }
        let expected_crc =
            u32::from_str_radix(hex_crc, 16).map_err(|_| CursorError::MalformedToken)?;
        if fnv1a_32(payload.as_bytes()) != expected_crc {
            return Err(CursorError::IntegrityCheckFailed);
        }

        let (kind, after_kind) = payload.split_once(':').ok_or(CursorError::MalformedToken)?;
        let (len_str, after_len) = after_kind
            .split_once(':')
            .ok_or(CursorError::MalformedToken)?;
        let sort_len = len_str
            .parse::<usize>()
            .map_err(|_| CursorError::MalformedToken)?;
        if after_len.len() <= sort_len || after_len.as_bytes().get(sort_len) != Some(&b':') {
            return Err(CursorError::MalformedToken);
        }
        let sort_raw = &after_len[..sort_len];
        let tie_breaker_id = &after_len[sort_len + 1..];
        if tie_breaker_id.is_empty() {
            return Err(CursorError::EmptyTieBreaker);
        }

        let sort_value = match kind {
            "i" => {
                let n = sort_raw
                    .parse::<i64>()
                    .map_err(|_| CursorError::MalformedToken)?;
                SeekValue::Int64(n)
            }
            "t" => SeekValue::Text(sort_raw.to_owned()),
            _ => return Err(CursorError::MalformedToken),
        };

        Ok(Self {
            sort_value,
            tie_breaker_id: tie_breaker_id.to_owned(),
        })
    }
}

/// Validated forward keyset pagination request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysetPageRequest {
    limit: usize,
    after: Option<SeekCursor>,
    direction: SortDirection,
}

impl KeysetPageRequest {
    /// Creates a validated keyset request (`limit` in `1..=1_000`).
    pub fn new(limit: usize, direction: SortDirection) -> Result<Self, CursorError> {
        if limit == 0 || limit > MAX_KEYSET_LIMIT {
            return Err(CursorError::InvalidLimit(limit));
        }
        Ok(Self {
            limit,
            after: None,
            direction,
        })
    }

    /// Resumes pagination strictly after `cursor`.
    pub fn after(mut self, cursor: SeekCursor) -> Self {
        self.after = Some(cursor);
        self
    }

    /// Decodes an optional client `?after=...` token when present and non-empty.
    pub fn after_token(mut self, token: Option<&str>) -> Result<Self, CursorError> {
        if let Some(raw) = token {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                self.after = Some(SeekCursor::decode(trimmed)?);
            }
        }
        Ok(self)
    }

    /// Requested page size (`1..=1_000`).
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// Number of rows to fetch from SQL (`limit + 1`) to detect `has_more` in $O(1)$.
    pub const fn sql_fetch_limit(&self) -> usize {
        self.limit + 1
    }

    /// Optional decoded cursor.
    pub fn cursor(&self) -> Option<&SeekCursor> {
        self.after.as_ref()
    }

    /// Sort direction.
    pub const fn direction(&self) -> SortDirection {
        self.direction
    }
}

/// Keyset page slice returned to Clean Architecture use cases and REST APIs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysetPage<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

impl<T> KeysetPage<T> {
    /// Trims a `limit + 1` SQL result vector into `limit` items and computes `next_cursor`.
    pub fn from_plus_one<F>(
        mut fetched: Vec<T>,
        limit: usize,
        cursor_of: F,
    ) -> Result<Self, CursorError>
    where
        F: Fn(&T) -> Result<SeekCursor, CursorError>,
    {
        if limit == 0 || limit > MAX_KEYSET_LIMIT {
            return Err(CursorError::InvalidLimit(limit));
        }
        let has_more = fetched.len() > limit;
        if has_more {
            fetched.truncate(limit);
        }
        let next_cursor = if has_more {
            match fetched.last() {
                Some(last) => Some(cursor_of(last)?.encode()),
                None => None,
            }
        } else {
            None
        };
        Ok(Self {
            items: fetched,
            next_cursor,
            has_more,
        })
    }
}

/// Generates an injection-safe, parameterized keyset `SELECT` statement for any of
/// the 6 supported SQL dialects (`SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`,
/// `MSSQL`, `Oracle`) with `limit + 1` lookahead.
pub fn build_keyset_select(
    dialect: SqlDialect,
    table: &str,
    columns: &[&str],
    sort_column: &str,
    tie_breaker_column: &str,
    request: &KeysetPageRequest,
) -> Result<BuiltQuery, CursorError> {
    if columns.is_empty() {
        return Err(CursorError::EmptyProjection);
    }
    let quoted_table = dialect.quote_identifier(table)?;
    let mut quoted_cols = Vec::with_capacity(columns.len());
    for &col in columns {
        quoted_cols.push(dialect.quote_identifier(col)?);
    }
    let q_sort = dialect.quote_identifier(sort_column)?;
    let q_tie = dialect.quote_identifier(tie_breaker_column)?;

    let (cmp, dir_sql) = match request.direction {
        SortDirection::Asc => (">", "ASC"),
        SortDirection::Desc => ("<", "DESC"),
    };

    let mut params = Vec::new();
    let where_clause = if let Some(cursor) = &request.after {
        let p1 = dialect.placeholder(1);
        let p2 = dialect.placeholder(2);
        let p3 = dialect.placeholder(3);
        let sort_sql_val: SqlValue = cursor.sort_value.clone().into();
        params.push(sort_sql_val.clone());
        params.push(sort_sql_val);
        params.push(SqlValue::Text(cursor.tie_breaker_id.clone()));
        format!(" WHERE ({q_sort} {cmp} {p1} OR ({q_sort} = {p2} AND {q_tie} {cmp} {p3}))")
    } else {
        String::new()
    };

    let fetch_n = request.sql_fetch_limit();
    let limit_clause = match dialect {
        SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
            format!(" LIMIT {fetch_n}")
        }
        SqlDialect::Mssql | SqlDialect::Oracle => {
            format!(" OFFSET 0 ROWS FETCH NEXT {fetch_n} ROWS ONLY")
        }
    };

    let sql = format!(
        "SELECT {} FROM {quoted_table}{where_clause} ORDER BY {q_sort} {dir_sql}, {q_tie} {dir_sql}{limit_clause}",
        quoted_cols.join(", ")
    );

    Ok(BuiltQuery {
        dialect,
        sql,
        params,
    })
}

/// Composable Clean Architecture business rule predicate (`DDD Specification` pattern).
pub trait Specification<T>: Send + Sync {
    /// Returns `true` when `candidate` satisfies this business specification.
    fn is_satisfied_by(&self, candidate: &T) -> bool;
}

/// Ergonomic composable wrapper supporting boolean algebra (`and`, `or`, `not`) over [`Specification`]s.
pub struct Spec<T> {
    inner: Arc<dyn Specification<T>>,
}

impl<T> Clone for Spec<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

struct FnSpec<F>(F);

impl<T, F> Specification<T> for FnSpec<F>
where
    F: Fn(&T) -> bool + Send + Sync,
{
    fn is_satisfied_by(&self, candidate: &T) -> bool {
        (self.0)(candidate)
    }
}

impl<T: 'static> Spec<T> {
    /// Wraps a predicate closure into a composable [`Spec`].
    pub fn from_fn<F>(predicate: F) -> Self
    where
        F: Fn(&T) -> bool + Send + Sync + 'static,
    {
        Self {
            inner: Arc::new(FnSpec(predicate)),
        }
    }

    /// Evaluates the specification against `candidate`.
    pub fn is_satisfied_by(&self, candidate: &T) -> bool {
        self.inner.is_satisfied_by(candidate)
    }

    /// Logical conjunction (`self && other`).
    pub fn and(&self, other: &Self) -> Self {
        let left = Arc::clone(&self.inner);
        let right = Arc::clone(&other.inner);
        Self::from_fn(move |item| left.is_satisfied_by(item) && right.is_satisfied_by(item))
    }

    /// Logical disjunction (`self || other`).
    pub fn or(&self, other: &Self) -> Self {
        let left = Arc::clone(&self.inner);
        let right = Arc::clone(&other.inner);
        Self::from_fn(move |item| left.is_satisfied_by(item) || right.is_satisfied_by(item))
    }

    /// Logical negation (`!self`).
    #[allow(clippy::should_implement_trait)]
    pub fn not(&self) -> Self {
        let inner = Arc::clone(&self.inner);
        Self::from_fn(move |item| !inner.is_satisfied_by(item))
    }

    /// Returns references to every element in `items` satisfying this specification.
    pub fn filter<'a>(&self, items: &'a [T]) -> Vec<&'a T> {
        items
            .iter()
            .filter(|candidate| self.is_satisfied_by(candidate))
            .collect()
    }
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for &b in bytes {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

const B64_URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_URL_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_URL_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_URL_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64_URL_ALPHABET[(triple & 0x3f) as usize] as char);
        }
    }
    out
}

fn base64url_decode(token: &str) -> Result<Vec<u8>, CursorError> {
    let clean = token.trim_end_matches('=');
    if clean.is_empty() || clean.len() % 4 == 1 {
        return Err(CursorError::MalformedToken);
    }
    let mut vals = Vec::with_capacity(clean.len());
    for byte in clean.bytes() {
        let v = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return Err(CursorError::MalformedToken),
        };
        vals.push(u32::from(v));
    }

    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        match chunk.len() {
            4 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12) | (chunk[2] << 6) | chunk[3];
                out.push(((n >> 16) & 0xff) as u8);
                out.push(((n >> 8) & 0xff) as u8);
                out.push((n & 0xff) as u8);
            }
            3 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12) | (chunk[2] << 6);
                out.push(((n >> 16) & 0xff) as u8);
                out.push(((n >> 8) & 0xff) as u8);
            }
            2 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12);
                out.push(((n >> 16) & 0xff) as u8);
            }
            _ => return Err(CursorError::MalformedToken),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_cursor_roundtrips_and_rejects_tampered_tokens() {
        let cursor = SeekCursor::new(1_730_200_000_000_i64, "ord_01JBC9Z").expect("valid cursor");
        let encoded = cursor.encode();
        assert!(
            encoded
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "must be unpadded URL-safe Base64: {encoded}"
        );
        let decoded = SeekCursor::decode(&encoded).expect("decode");
        assert_eq!(decoded, cursor);

        // Flip a character inside the payload portion to trigger checksum failure
        let mut tampered_bytes = encoded.into_bytes();
        let last_idx = tampered_bytes.len() - 2;
        tampered_bytes[last_idx] = if tampered_bytes[last_idx] == b'A' {
            b'B'
        } else {
            b'A'
        };
        let tampered = String::from_utf8(tampered_bytes).unwrap();
        let err = SeekCursor::decode(&tampered).expect_err("tampered token must fail");
        assert!(
            matches!(
                err,
                CursorError::IntegrityCheckFailed | CursorError::MalformedToken
            ),
            "{err:?}"
        );
    }

    #[test]
    fn keyset_select_renders_all_six_sql_dialects_and_slices_plus_one_page() {
        let cursor = SeekCursor::new("2026-10-29T08:00:00Z", "inv-0042").expect("cursor");
        let req = KeysetPageRequest::new(25, SortDirection::Desc)
            .expect("req")
            .after(cursor);

        let pg = build_keyset_select(
            SqlDialect::Postgres,
            "invoices",
            &["id", "created_at", "total_cents"],
            "created_at",
            "id",
            &req,
        )
        .expect("pg query");
        assert!(pg.sql.contains("$1") && pg.sql.contains("$3") && pg.sql.contains("LIMIT 26"));

        let mssql = build_keyset_select(
            SqlDialect::Mssql,
            "invoices",
            &["id", "created_at"],
            "created_at",
            "id",
            &req,
        )
        .expect("mssql query");
        assert!(
            mssql.sql.contains("[invoices]")
                && mssql.sql.contains("@P1")
                && mssql.sql.contains("OFFSET 0 ROWS FETCH NEXT 26 ROWS ONLY"),
            "{}",
            mssql.sql
        );

        let oracle = build_keyset_select(
            SqlDialect::Oracle,
            "invoices",
            &["id", "created_at"],
            "created_at",
            "id",
            &req,
        )
        .expect("oracle query");
        assert!(
            oracle.sql.contains(":1")
                && oracle.sql.contains("OFFSET 0 ROWS FETCH NEXT 26 ROWS ONLY")
        );

        for dialect in [SqlDialect::Sqlite, SqlDialect::MySql, SqlDialect::MariaDb] {
            let q = build_keyset_select(
                dialect,
                "invoices",
                &["id", "created_at"],
                "created_at",
                "id",
                &req,
            )
            .expect("dialect query");
            assert_eq!(q.params.len(), 3);
            assert!(q.sql.contains("LIMIT 26"));
        }

        // Verify limit + 1 slicing without COUNT(*)
        let rows = vec![(100_i64, "a"), (90, "b"), (80, "c")];
        let page =
            KeysetPage::from_plus_one(rows, 2, |(ts, id)| SeekCursor::new(*ts, *id)).expect("page");
        assert_eq!(page.items.len(), 2);
        assert!(page.has_more);
        let next = SeekCursor::decode(page.next_cursor.as_deref().expect("next")).unwrap();
        assert_eq!(next.tie_breaker_id(), "b");
    }

    #[test]
    fn specification_combinators_compose_boolean_domain_rules() {
        #[derive(Debug)]
        struct Account {
            active: bool,
            balance_cents: i64,
            frozen: bool,
        }

        let active = Spec::from_fn(|a: &Account| a.active);
        let solvent = Spec::from_fn(|a: &Account| a.balance_cents >= 10_00);
        let frozen = Spec::from_fn(|a: &Account| a.frozen);
        let eligible = active.and(&solvent).and(&frozen.not());

        let accounts = [
            Account {
                active: true,
                balance_cents: 50_00,
                frozen: false,
            },
            Account {
                active: true,
                balance_cents: 50_00,
                frozen: true,
            },
            Account {
                active: false,
                balance_cents: 99_00,
                frozen: false,
            },
        ];
        let matched = eligible.filter(&accounts);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].balance_cents, 50_00);
    }
}
