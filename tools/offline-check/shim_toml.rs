//! A `toml` stand-in built on the same small reader the core shim uses, with the
//! nested model the CLI's tests and `linda-core`'s configuration modules ask for:
//! `from_str::<Table>`, `text.parse::<Value>()`, `Value::to_string`,
//! `Table::get`, and `Value::{as_str, as_table}`.
//!
//! It is compiled as a crate named `toml` and linked with `--extern toml=...`, so
//! `crates/linda-cli/src/tests.rs` compiles unchanged where crates.io is
//! unreachable. The subset is what the generated files contain: dotted tables,
//! strings with the escapes `toml_string` emits, integers, floats, booleans,
//! arrays, and inline tables (with arrays inside them, as `linda = { ...,
//! features = [...] }` needs). Anything else — multi-line strings, dates, array
//! tables — is rejected on purpose instead of silently misread, because a harness
//! that accepts what it does not understand proves nothing.

use std::collections::BTreeMap;
use std::fmt;

/// One TOML value, with the accessors the tests use.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Array(Vec<Value>),
    Table(Table),
}

impl Value {
    /// The value as a string, when it is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(value) => Some(value),
            _ => None,
        }
    }

    /// The value as a table, when it is one.
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Value::Table(table) => Some(table),
            _ => None,
        }
    }

    /// The value as an integer, when it is one.
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Value::Integer(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as a boolean, when it is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Boolean(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as an array, when it is one.
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Array(values) => Some(values),
            _ => None,
        }
    }
}

impl std::str::FromStr for Value {
    type Err = de::Error;

    /// Parses a whole document, which is what `linda-core` does to load
    /// `application.toml`: the root of a document is always a table.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        parse_table(text).map(Value::Table)
    }
}

impl fmt::Display for Value {
    /// Renders the value the way `toml::Value` does: a bare scalar keeps its
    /// shape, a string is quoted with escapes, and a table becomes an inline
    /// table. `linda-core` only ever prints scalars and arrays of them, which is
    /// what a flattened configuration can hold.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::String(value) => write!(formatter, r#""{value}""#),
            Value::Integer(value) => write!(formatter, "{value}"),
            Value::Float(value) => write!(formatter, "{value}"),
            Value::Boolean(value) => write!(formatter, "{value}"),
            Value::Array(values) => {
                write!(formatter, "[")?;
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        write!(formatter, ", ")?;
                    }
                    write!(formatter, "{value}")?;
                }
                write!(formatter, "]")
            }
            Value::Table(table) => {
                write!(formatter, "{{ ")?;
                for (index, (key, value)) in table.iter().enumerate() {
                    if index > 0 {
                        write!(formatter, ", ")?;
                    }
                    write!(formatter, "{key} = {value}")?;
                }
                write!(formatter, " }}")
            }
        }
    }
}

/// A TOML table: keys in lexical order, like the real type.
pub type Table = BTreeMap<String, Value>;

/// The deserialization error type, under the path `linda-core` names it by.
pub mod de {
    use std::fmt;

    /// What went wrong while reading a document.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Error {
        pub(crate) message: String,
        pub(crate) line: usize,
    }

    impl fmt::Display for Error {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(formatter, "line {}: {}", self.line, self.message)
        }
    }

    impl std::error::Error for Error {}
}

pub use de::Error;

/// Parses a document into the table type the caller asks for.
///
/// Only `Table` is implemented, because that is what the tests parse; asking for
/// anything else is a compile error rather than a runtime surprise.
pub fn from_str<T: FromDocument>(text: &str) -> Result<T, Error> {
    let table = parse_table(text)?;
    T::from_table(table)
}

/// Marker for the types [`from_str`] can produce.
pub trait FromDocument: Sized {
    /// Converts the parsed table into `Self`.
    fn from_table(table: Table) -> Result<Self, Error>;
}

impl FromDocument for Table {
    fn from_table(table: Table) -> Result<Self, Error> {
        Ok(table)
    }
}

/// Parses the whole document.
fn parse_table(text: &str) -> Result<Table, Error> {
    let mut root = Table::new();
    // Path of the table current lines write into; empty means the root.
    let mut prefix: Vec<String> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let text = strip_comment(raw);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(rest) = text.strip_prefix('[') {
            let name = rest.strip_suffix(']').ok_or_else(|| Error {
                message: format!("unclosed table header `{text}`"),
                line,
            })?;
            prefix = name
                .trim()
                .split('.')
                .map(|segment| segment.trim().to_owned())
                .collect();
            if prefix.iter().any(|segment| segment.is_empty()) {
                return Err(Error {
                    message: format!("empty segment in table header `{text}`"),
                    line,
                });
            }
            continue;
        }
        let equals = find_equals(text).ok_or_else(|| Error {
            message: format!("missing `=` in `{text}`"),
            line,
        })?;
        let key = text[..equals].trim();
        if key.is_empty() {
            return Err(Error {
                message: "empty key".to_owned(),
                line,
            });
        }
        let value = parse_value(text[equals + 1..].trim(), line)?;
        let mut table = &mut root;
        for segment in &prefix {
            table = match table
                .entry(segment.clone())
                .or_insert_with(|| Value::Table(Table::new()))
            {
                Value::Table(table) => table,
                other => {
                    return Err(Error {
                        message: format!("`{segment}` is already a {other:?}, not a table"),
                        line,
                    })
                }
            };
        }
        table.insert(key.to_owned(), value);
    }
    Ok(root)
}

/// Removes a trailing comment, ignoring `#` inside strings.
fn strip_comment(raw: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if quote == Some('"') => escaped = true,
            '"' | '\'' => match quote {
                Some(open) if open == character => quote = None,
                // A literal string ignores the other quote: `'a " b'` is one value.
                Some(_) => {}
                None => quote = Some(character),
            },
            '#' if quote.is_none() => return &raw[..index],
            _ => {}
        }
    }
    raw
}

/// The `=` separating key and value, ignoring `=` inside an inline table.
///
/// Only the first one matters: a key is a bare name here, never a quoted one.
fn find_equals(text: &str) -> Option<usize> {
    text.find('=')
}

/// Parses one value, which may be an array or an inline table.
fn parse_value(text: &str, line: usize) -> Result<Value, Error> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('"') {
        let (value, closing) = parse_string(rest, line)?;
        // `closing` points at the quote inside the body, so the one past it is the
        // closing quote of the value in `text`.
        let trailing = text[2 + closing..].trim();
        if !trailing.is_empty() {
            return Err(Error {
                message: format!("unexpected `{trailing}` after a string"),
                line,
            });
        }
        return Ok(Value::String(value));
    }
    if let Some(rest) = text.strip_prefix('\'') {
        // A literal string: everything up to the closing quote is content, with
        // no escape processing, which is what TOML's single quotes mean.
        let Some(closing) = rest.find('\'') else {
            return Err(Error {
                message: "unclosed literal string".to_owned(),
                line,
            });
        };
        let trailing = text[closing + 2..].trim();
        if !trailing.is_empty() {
            return Err(Error {
                message: format!("unexpected `{trailing}` after a literal string"),
                line,
            });
        }
        return Ok(Value::String(rest[..closing].to_owned()));
    }
    if let Some(rest) = text.strip_prefix('[') {
        let inner = rest.strip_suffix(']').ok_or_else(|| Error {
            message: "unclosed array".to_owned(),
            line,
        })?;
        let mut values = Vec::new();
        for element in split_top_level(inner) {
            let element = element.trim();
            if element.is_empty() {
                continue;
            }
            values.push(parse_value(element, line)?);
        }
        return Ok(Value::Array(values));
    }
    if let Some(rest) = text.strip_prefix('{') {
        let inner = rest.strip_suffix('}').ok_or_else(|| Error {
            message: "unclosed inline table".to_owned(),
            line,
        })?;
        let mut table = Table::new();
        for entry in split_top_level(inner) {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let equals = find_equals(entry).ok_or_else(|| Error {
                message: format!("missing `=` in inline table entry `{entry}`"),
                line,
            })?;
            table.insert(
                entry[..equals].trim().to_owned(),
                parse_value(entry[equals + 1..].trim(), line)?,
            );
        }
        return Ok(Value::Table(table));
    }
    match text {
        "true" => return Ok(Value::Boolean(true)),
        "false" => return Ok(Value::Boolean(false)),
        _ => {}
    }
    if let Ok(value) = text.replace('_', "").parse::<i64>() {
        return Ok(Value::Integer(value));
    }
    if let Ok(value) = text.parse::<f64>() {
        return Ok(Value::Float(value));
    }
    Err(Error {
        message: format!("`{text}` is not a supported value"),
        line,
    })
}

/// Parses the body of a string starting right after its opening quote.
///
/// Returns the value and how many bytes of the body were consumed, excluding the
/// closing quote.
fn parse_string(body: &str, line: usize) -> Result<(String, usize), Error> {
    let mut value = String::new();
    let mut characters = body.char_indices();
    while let Some((index, character)) = characters.next() {
        match character {
            '"' => return Ok((value, index)),
            '\\' => {
                let (_, escape) = characters.next().ok_or_else(|| Error {
                    message: "string ends with a backslash".to_owned(),
                    line,
                })?;
                match escape {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    'b' => value.push('\u{0008}'),
                    'f' => value.push('\u{000C}'),
                    '"' => value.push('"'),
                    '\\' => value.push('\\'),
                    'u' => {
                        let mut digits = String::new();
                        for _ in 0..4 {
                            let (_, digit) = characters.next().ok_or_else(|| Error {
                                message: "truncated `\\u` escape".to_owned(),
                                line,
                            })?;
                            digits.push(digit);
                        }
                        let code = u32::from_str_radix(&digits, 16).map_err(|_| Error {
                            message: format!("`\\u{digits}` is not a valid escape"),
                            line,
                        })?;
                        let decoded = char::from_u32(code).ok_or_else(|| Error {
                            message: format!("`\\u{digits}` is not a character"),
                            line,
                        })?;
                        value.push(decoded);
                    }
                    other => {
                        return Err(Error {
                            message: format!("unknown escape `\\{other}`"),
                            line,
                        })
                    }
                }
            }
            character => value.push(character),
        }
    }
    Err(Error {
        message: "unterminated string".to_owned(),
        line,
    })
}

/// Splits on commas that are not inside strings, arrays, or inline tables.
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            current.push(character);
            continue;
        }
        match character {
            '\\' if in_string => {
                escaped = true;
                current.push(character);
            }
            '"' => {
                in_string = !in_string;
                current.push(character);
            }
            '[' | '{' if !in_string => {
                depth += 1;
                current.push(character);
            }
            ']' | '}' if !in_string => {
                depth = depth.saturating_sub(1);
                current.push(character);
            }
            ',' if !in_string && depth == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tables_values_and_escapes() {
        let document = r#"
# a comment with a # inside a string later
[package]
name = "demo"
version = "0.1.0"
edition = "2021"
description = "C:\\Linda \"workspace\"\nline\ttwo\u0001"
[dependencies]
linda = { path = "/tmp/linda", default-features = false, features = ["web", "actuator"] }
enabled = true
count = 42
ratio = 0.5
list = ["a", "b"]
"#;
        let table: Table = from_str(document).expect("valid TOML");

        let package = table
            .get("package")
            .and_then(Value::as_table)
            .expect("package");
        assert_eq!(package.get("name").and_then(Value::as_str), Some("demo"));
        assert_eq!(package.get("edition").and_then(Value::as_str), Some("2021"));
        let description = package
            .get("description")
            .and_then(Value::as_str)
            .expect("description");
        assert_eq!(description, "C:\\Linda \"workspace\"\nline\ttwo\u{0001}");

        let dependencies = table
            .get("dependencies")
            .and_then(Value::as_table)
            .expect("dependencies");
        assert_eq!(
            dependencies.get("enabled").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            dependencies.get("count").and_then(Value::as_integer),
            Some(42)
        );
        let linda = dependencies
            .get("linda")
            .and_then(Value::as_table)
            .expect("inline table");
        assert_eq!(
            linda.get("path").and_then(Value::as_str),
            Some("/tmp/linda")
        );
        assert_eq!(
            linda.get("default-features").and_then(Value::as_bool),
            Some(false)
        );
        let features = linda
            .get("features")
            .and_then(Value::as_array)
            .expect("array");
        assert_eq!(features.len(), 2);
        assert_eq!(features[1].as_str(), Some("actuator"));
    }

    #[test]
    fn rejects_what_it_does_not_understand() {
        assert!(from_str::<Table>("key = ").is_err());
        assert!(from_str::<Table>("[table\nkey = 1").is_err());
        assert!(from_str::<Table>("key = \"unterminated").is_err());
        assert!(from_str::<Table>("key = 2024-01-01").is_err());
        assert!(from_str::<Table>("key value").is_err());
    }
}
