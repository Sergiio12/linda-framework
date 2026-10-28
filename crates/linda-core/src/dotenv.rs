//! `.env` files: the variables a checkout provides without exporting them.
//!
//! A `.env` file next to the configuration files is read by
//! [`Environment`](crate::Environment) as variables that are not really in the
//! process environment: real `LINDA_*` variables still win, and everything the
//! file provides outranks `application*.toml`. `cargo linda run` passes the same
//! file to the child process, so one file covers the CLI and the application.
//!
//! The parser accepts what a `.env` file normally contains and rejects what it
//! cannot read instead of guessing: comments and blank lines, an optional
//! `export` prefix, single-quoted literal values, double-quoted values with the
//! escapes below, and unquoted values that end at a comment. Variable names are
//! variable names (a letter or `_` first, then letters, digits, `_`, and `-`), so
//! a typo is an error with a line number rather than a property nobody reads.
//! The hyphen is allowed on purpose: `cache.default-ttl` is a real property, and
//! `LINDA_CACHE__DEFAULT-TTL` is the only name that names it.
//!
//! Multiline values are not supported: a quoted value must close on its line.
//!
//! [`quote`](crate::dotenv::quote) renders a value the way [`parse`](crate::dotenv::parse) reads it back, which is what lets
//! the effective configuration be written out as a `.env` that reproduces it.
//! The module has no dependencies, which is what lets the CLI use it without
//! linking anything else and its tests run against the real file.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Reads a `.env` file, returning its variables in name order.
pub fn read(path: impl AsRef<Path>) -> Result<BTreeMap<String, String>, DotEnvError> {
    let path = path.as_ref();
    let content = fs::read_to_string(path).map_err(|source| DotEnvError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse(&content)
}

/// Reads a `.env` file when it exists; an absent file is not an error.
///
/// This is what makes `.env` optional: a checkout without one keeps the values
/// the configuration files and the process environment provide.
pub fn read_if_exists(path: impl AsRef<Path>) -> Result<BTreeMap<String, String>, DotEnvError> {
    let path = path.as_ref();
    match fs::read_to_string(path) {
        Ok(content) => parse(&content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(source) => Err(DotEnvError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Parses `.env` content.
///
/// A name defined twice keeps the last value, like every other configuration
/// source: the file is read top to bottom and later lines override earlier ones.
pub fn parse(content: &str) -> Result<BTreeMap<String, String>, DotEnvError> {
    let mut variables = BTreeMap::new();
    for (index, raw_line) in content.lines().enumerate() {
        let number = index + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = strip_export(line);
        let Some(separator) = line.find('=') else {
            return Err(DotEnvError::MissingEquals { line: number });
        };
        let name = line[..separator].trim_end();
        validate_name(name, number)?;
        let value = parse_value(&line[separator + 1..], number)?;
        variables.insert(name.to_owned(), value);
    }
    Ok(variables)
}

/// Removes the `export ` prefix a shell-style file may carry.
fn strip_export(line: &str) -> &str {
    match line.strip_prefix("export") {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => line,
    }
}

fn validate_name(name: &str, line: usize) -> Result<(), DotEnvError> {
    // A letter or `_` starts a name; digits, `_`, and `-` may follow. The hyphen
    // is not a shell name, but it is a TOML key (`cache.default-ttl`), and the
    // exported configuration has to be readable by the same parser that reads the
    // file by hand — rejecting it would make a real property inexpressible.
    let mut characters = name.chars();
    let valid = matches!(characters.next(), Some(character) if character.is_ascii_alphabetic() || character == '_')
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        });
    if valid {
        Ok(())
    } else {
        Err(DotEnvError::InvalidName {
            line,
            name: name.to_owned(),
        })
    }
}

fn parse_value(raw: &str, line: usize) -> Result<String, DotEnvError> {
    let raw = raw.trim_start();
    match raw.chars().next() {
        Some('\'') => {
            let Some(end) = raw[1..].find('\'') else {
                return Err(DotEnvError::UnterminatedValue { line });
            };
            expect_nothing_after(&raw[end + 2..], line)?;
            Ok(raw[1..end + 1].to_owned())
        }
        Some('"') => {
            let (value, end) = unescape(&raw[1..], line)?;
            expect_nothing_after(&raw[end + 2..], line)?;
            Ok(value)
        }
        _ => Ok(drop_comment(raw).trim_end().to_owned()),
    }
}

/// Expands the escapes a double-quoted value understands and returns the value
/// with the index of its closing quote.
///
/// `\\`, `\"`, `\n`, `\r`, `\t` and `\$` are expanded; any other escape keeps its
/// backslash, which is what a shell does outside `echo -e` and keeps a Windows
/// path such as `"C:\dir"` readable.
fn unescape(raw: &str, line: usize) -> Result<(String, usize), DotEnvError> {
    let mut value = String::with_capacity(raw.len());
    let mut characters = raw.char_indices();
    while let Some((index, character)) = characters.next() {
        match character {
            '"' => return Ok((value, index)),
            '\\' => match characters.next() {
                Some((_, 'n')) => value.push('\n'),
                Some((_, 'r')) => value.push('\r'),
                Some((_, 't')) => value.push('\t'),
                Some((_, escaped)) => {
                    if !matches!(escaped, '"' | '\\' | '$') {
                        value.push('\\');
                    }
                    value.push(escaped);
                }
                None => return Err(DotEnvError::UnterminatedValue { line }),
            },
            character => value.push(character),
        }
    }
    Err(DotEnvError::UnterminatedValue { line })
}

/// Truncates at a `#` that starts a comment: one at the beginning of the value or
/// preceded by whitespace. A `#` inside a value (`TOKEN=abc#1`) is kept.
fn drop_comment(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    for (index, character) in raw.char_indices() {
        if character != '#' {
            continue;
        }
        if index == 0 || bytes[index - 1].is_ascii_whitespace() {
            return &raw[..index];
        }
    }
    raw
}

/// Renders `value` as a double-quoted `.env` value that [`parse`] reads back
/// unchanged.
///
/// The value is always quoted, so whitespace, `#`, and `=` need no special case;
/// the escapes are the ones [`parse`] expands, which keeps the round trip exact
/// for quotes, backslashes, and the line breaks a `.env` cannot hold literally.
pub fn quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '$' => quoted.push_str("\\$"),
            character => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

fn expect_nothing_after(raw: &str, line: usize) -> Result<(), DotEnvError> {
    let rest = raw.trim_start();
    if rest.is_empty() || rest.starts_with('#') {
        Ok(())
    } else {
        Err(DotEnvError::TrailingCharacters { line })
    }
}

/// Why a `.env` file could not be read.
#[derive(Debug)]
pub enum DotEnvError {
    /// The file exists but could not be read.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// A line has no `=`, so it names nothing.
    MissingEquals { line: usize },
    /// A line defines a name a shell could not export.
    InvalidName { line: usize, name: String },
    /// A quoted value never closes on its line.
    UnterminatedValue { line: usize },
    /// Text follows the closing quote of a value.
    TrailingCharacters { line: usize },
}

impl fmt::Display for DotEnvError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(formatter, "failed to read `.env` file `{path:?}`: {source}")
            }
            Self::MissingEquals { line } => {
                write!(formatter, "line {line}: expected `NAME=value`")
            }
            Self::InvalidName { line, name } => write!(
                formatter,
                "line {line}: `{name}` is not a variable name; start with a letter or `_`, then letters, digits, `_`, or `-`"
            ),
            Self::UnterminatedValue { line } => {
                write!(formatter, "line {line}: the quoted value never closes")
            }
            Self::TrailingCharacters { line } => write!(
                formatter,
                "line {line}: unexpected text after the quoted value; only a comment may follow"
            ),
        }
    }
}

impl std::error::Error for DotEnvError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(document: &str, name: &str) -> String {
        parse(document).expect("valid document")[name].clone()
    }

    #[test]
    fn reads_pairs_ignoring_comments_and_blank_lines() {
        let variables = parse(
            "# what this checkout needs\n\nSERVER_PORT=8080\nLINDA_DATABASE__URL=sqlite::memory:\n",
        )
        .expect("valid document");

        assert_eq!(variables.len(), 2);
        assert_eq!(variables["SERVER_PORT"], "8080");
        assert_eq!(variables["LINDA_DATABASE__URL"], "sqlite::memory:");
    }

    #[test]
    fn strips_the_export_prefix_and_surrounding_whitespace() {
        let variables = parse("export LINDA_PROFILE = dev \n\tNAME= value \n").expect("valid");

        assert_eq!(variables["LINDA_PROFILE"], "dev");
        assert_eq!(variables["NAME"], "value");
    }

    #[test]
    fn single_quotes_keep_their_contents_literal() {
        // No escapes and no comment inside single quotes: the value is the text
        // between the quotes, dollar signs and backslashes included.
        assert_eq!(
            value("PATH='C:\\dir #1 $HOME'\n", "PATH"),
            "C:\\dir #1 $HOME"
        );
    }

    #[test]
    fn double_quotes_expand_the_supported_escapes() {
        assert_eq!(
            value("MESSAGE=\"one\\ntwo\\t\\\"three\\\"\\\\\"\n", "MESSAGE"),
            "one\ntwo\t\"three\"\\"
        );
        // An escape that is not in the list keeps its backslash.
        assert_eq!(value("PATH=\"C:\\dir\"\n", "PATH"), "C:\\dir");
    }

    #[test]
    fn a_comment_only_starts_after_whitespace() {
        assert_eq!(value("TOKEN=abc#1\n", "TOKEN"), "abc#1");
        assert_eq!(value("TOKEN=abc # trailing\n", "TOKEN"), "abc");
        assert_eq!(value("TOKEN=\"abc\" # trailing\n", "TOKEN"), "abc");
        assert_eq!(value("TOKEN=\n", "TOKEN"), "");
    }

    #[test]
    fn the_last_definition_wins() {
        assert_eq!(
            value("LINDA_PROFILE=dev\nLINDA_PROFILE=prod\n", "LINDA_PROFILE"),
            "prod"
        );
    }

    #[test]
    fn rejects_lines_and_names_it_cannot_read() {
        let missing = parse("SERVER_PORT=8080\njust some text\n").expect_err("no `=`");
        assert!(matches!(missing, DotEnvError::MissingEquals { line: 2 }));
        assert_eq!(missing.to_string(), "line 2: expected `NAME=value`");

        let invalid = parse("1PORT=8080\n").expect_err("digit first");
        assert!(matches!(invalid, DotEnvError::InvalidName { line: 1, .. }));
        assert!(invalid
            .to_string()
            .contains("`1PORT` is not a variable name"));

        let empty = parse("=8080\n").expect_err("empty name");
        assert!(matches!(empty, DotEnvError::InvalidName { name, .. } if name.is_empty()));
    }

    #[test]
    fn rejects_quotes_that_never_close_or_leave_text_behind() {
        let unterminated = parse("MESSAGE=\"one\n").expect_err("never closes");
        assert!(matches!(
            unterminated,
            DotEnvError::UnterminatedValue { line: 1 }
        ));

        let trailing = parse("MESSAGE='one' two\n").expect_err("text after the quote");
        assert!(matches!(
            trailing,
            DotEnvError::TrailingCharacters { line: 1 }
        ));
        assert!(trailing
            .to_string()
            .contains("unexpected text after the quoted value"));
    }

    #[test]
    fn accepsts_hyphens_because_they_name_real_properties() {
        // `cache.default-ttl` is generated by the CLI, so the variable that names
        // it must be readable here: `_` becomes a dot, `-` stays.
        let variables = parse("LINDA_CACHE__DEFAULT-TTL=30s\n").expect("valid name");
        assert_eq!(variables["LINDA_CACHE__DEFAULT-TTL"], "30s");
        // What may not start a name still may not.
        assert!(parse("-PORT=8080\n").is_err());
        assert!(parse("PORT =8080\n").is_ok(), "whitespace is trimmed");
    }

    #[test]
    fn quote_round_trips_every_value_through_parse() {
        for value in [
            "",
            "plain",
            "with spaces",
            "trailing ",
            " leading",
            "# not a comment",
            "hash # mid",
            "equals=inside",
            "single 'quote'",
            "double \"quote\"",
            "back\\slash",
            "new\nline",
            "carriage\rreturn",
            "tab\there",
            "$HOME stays literal",
            "unicode: ñ é 漢",
            "control\u{1}char",
        ] {
            let document = format!("VALUE={}\n", quote(value));
            let parsed =
                parse(&document).unwrap_or_else(|error| panic!("{value:?} did not parse: {error}"));
            assert_eq!(parsed["VALUE"], value, "round trip of {value:?}");
        }
    }

    #[test]
    fn reads_a_file_and_treats_a_missing_one_as_empty() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let missing = directory.path().join(".env");
        assert!(read_if_exists(&missing).expect("absent file").is_empty());
        assert!(
            read(&missing).is_err(),
            "an explicit read reports the error"
        );

        fs::write(&missing, "LINDA_PROFILE=dev\n").expect("write file");
        assert_eq!(
            read_if_exists(&missing).expect("existing file")["LINDA_PROFILE"],
            "dev"
        );
        assert_eq!(read(&missing).expect("existing file").len(), 1);
    }
}
