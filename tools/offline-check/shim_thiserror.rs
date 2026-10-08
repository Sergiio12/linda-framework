//! A hand-written `derive(Error)` good enough for the workspace.
//!
//! The offline check has no crates.io, and `thiserror` is a proc-macro crate: a
//! plain `rustc` cannot download it. This is a real proc-macro crate that
//! implements the subset Linda uses, so `environment.rs`, `configuration.rs` and
//! the other modules that derive `Error` compile without cargo and their own
//! tests run against the real files.
//!
//! Supported:
//!
//! - `#[derive(Error)]` on enums (the shape all of Linda's error types use);
//! - `#[error("...")]` on a variant, with `{field}` and `{0}` interpolation
//!   (including a format spec such as `{names:?}`), and `#[error(transparent)]`;
//! - `#[from]` on a field, which also generates the `From` implementation;
//! - `#[source]` on a field, reported by `Error::source`.
//!
//! Not supported, and reported as a `compile_error!` instead of being guessed:
//! `struct` errors, generic error types, `#[error]` messages that mix positional
//! and named placeholders in one variant, and the `#[backtrace]`/`#[provide]`
//! machinery. The proc-macro parses tokens as text, which is acceptable because
//! it only ever sees the shapes listed above.

extern crate proc_macro;

use proc_macro::TokenStream;

#[proc_macro_derive(Error, attributes(error, source, from, backtrace))]
pub fn derive_error(input: TokenStream) -> TokenStream {
    match expand(&input.to_string()) {
        Ok(code) => code.parse().expect("the generated code is well formed"),
        Err(message) => format!("::core::compile_error!({message:?});")
            .parse()
            .expect("compile_error! is well formed"),
    }
}

/// One field of a variant: its binding name (positional fields get an internal
/// one), its type as written, and whether it is a source.
struct Field {
    name: String,
    is_named: bool,
    ty: String,
    is_source: bool,
    is_from: bool,
}

/// One variant with the message thiserror would render for it.
struct Variant {
    name: String,
    fields: Vec<Field>,
    /// `Some(template)` for a message, `None` for `#[error(transparent)]`.
    message: Option<String>,
}

fn expand(input: &str) -> Result<String, String> {
    let mut scanner = Scanner::new(input);
    // A doc comment written above the `#[derive]` reaches the macro as part of
    // the item text, so trivia comes off before anything else.
    scanner.skip_trivia();
    while scanner.peek() == Some('#') {
        scanner.attribute()?;
        scanner.skip_trivia();
    }
    if scanner.eat("pub") {
        scanner.skip_parenthesized_visibility()?;
        scanner.skip_trivia();
    }
    if !scanner.eat("enum") {
        return Err("the offline thiserror shim only derives `Error` for enums; add the shape to tools/offline-check/shim_thiserror.rs".to_owned());
    }
    scanner.skip_trivia();
    let name = scanner.identifier()?;
    scanner.skip_trivia();
    if scanner.peek() == Some('<') {
        return Err("the offline thiserror shim does not support generic error types".to_owned());
    }
    if scanner.eat("where") {
        while scanner.peek() != Some('{') {
            if scanner.bump().is_none() {
                return Err("unexpected end of item".to_owned());
            }
        }
    }
    if !scanner.eat("{") {
        return Err("expected the enum body".to_owned());
    }
    let variants = scanner.variants()?;
    if variants.is_empty() {
        return Err("the offline thiserror shim needs at least one variant".to_owned());
    }
    for variant in &variants {
        if variant.message.is_none() && variant.fields.len() != 1 {
            return Err(format!(
                "the variant `{}` is `#[error(transparent)]` and needs exactly one field",
                variant.name
            ));
        }
    }
    Ok(generate(&name, &variants))
}

fn generate(name: &str, variants: &[Variant]) -> String {
    let mut code = String::new();
    code.push_str("impl ::std::fmt::Display for ");
    code.push_str(name);
    code.push_str(" {\n    #[allow(unused_variables)]\n    fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {\n        match self {\n");
    for variant in variants {
        let pattern = pattern_of(variant, true);
        match &variant.message {
            Some(message) => {
                let message = if variant.fields.iter().any(|field| !field.is_named) {
                    rewrite_positional(message)
                } else {
                    message.clone()
                };
                code.push_str(&format!(
                    "            {pattern} => write!(formatter, {message:?}),\n"
                ));
            }
            None => {
                // `expand` rejected transparent variants without exactly one field.
                let inner = &variant.fields[0];
                code.push_str(&format!(
                    "            {pattern} => ::std::fmt::Display::fmt({}, formatter),\n",
                    inner.name
                ));
            }
        }
    }
    code.push_str("        }\n    }\n}\n");

    code.push_str("impl ::std::error::Error for ");
    code.push_str(name);
    code.push_str(" {\n    fn source(&self) -> Option<&(dyn ::std::error::Error + 'static)> {\n        match self {\n");
    for variant in variants {
        let pattern = pattern_of(variant, false);
        // A transparent variant reports its field's own source, which is what
        // thiserror does: the wrapper is not part of the chain.
        if variant.message.is_none() {
            code.push_str(&format!(
                "            {pattern} => ::std::error::Error::source({}),\n",
                variant.fields[0].name
            ));
            continue;
        }
        match variant
            .fields
            .iter()
            .find(|field| field.is_source || field.is_from)
        {
            Some(field) => {
                code.push_str(&format!("            {pattern} => Some({}),\n", field.name))
            }
            None => code.push_str(&format!("            {pattern} => None,\n")),
        }
    }
    code.push_str("        }\n    }\n}\n");

    for variant in variants {
        for field in variant.fields.iter().filter(|field| field.is_from) {
            let ty = &field.ty;
            let value = if field.is_named {
                format!("{}: value", field.name)
            } else {
                "value".to_owned()
            };
            code.push_str(&format!(
                "impl ::std::convert::From<{ty}> for {name} {{\n    fn from(value: {ty}) -> Self {{\n        Self::{}({value})\n    }}\n}}\n",
                variant.name
            ));
        }
    }
    code
}

/// Builds the pattern for a variant. `bind` keeps every field (Display needs the
/// values that appear in the message); otherwise unrelated fields are ignored,
/// which keeps `Error::source` free of unused bindings.
fn pattern_of(variant: &Variant, bind: bool) -> String {
    if variant.fields.is_empty() {
        return format!("Self::{}", variant.name);
    }
    if variant.fields[0].is_named {
        let fields = variant
            .fields
            .iter()
            .map(|field| {
                // A field carrying the source stays bound so `source()` can
                // return it; the rest are ignored to keep the arm warning-free.
                if bind || field.is_source || field.is_from {
                    field.name.clone()
                } else {
                    format!("{}: _", field.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("Self::{} {{ {fields} }}", variant.name)
    } else {
        let fields = variant
            .fields
            .iter()
            .map(|field| field.name.clone())
            .collect::<Vec<_>>()
            .join(", ");
        format!("Self::{}({fields})", variant.name)
    }
}

/// Rewrites `{0}` as `{__f0}` so a tuple variant reads its field by capture.
fn rewrite_positional(message: &str) -> String {
    let characters = message.chars().collect::<Vec<_>>();
    let mut rewritten = String::with_capacity(message.len());
    let mut position = 0;
    while position < characters.len() {
        match characters[position] {
            '{' if characters.get(position + 1) == Some(&'{') => {
                rewritten.push_str("{{");
                position += 2;
            }
            '}' if characters.get(position + 1) == Some(&'}') => {
                rewritten.push_str("}}");
                position += 2;
            }
            '{' => {
                let mut end = position + 1;
                while end < characters.len() && characters[end] != '}' {
                    end += 1;
                }
                let placeholder = characters[position + 1..end].iter().collect::<String>();
                let digits = placeholder
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>();
                if digits.is_empty() {
                    rewritten.push('{');
                    rewritten.push_str(&placeholder);
                    rewritten.push('}');
                } else {
                    let rest = &placeholder[digits.len()..];
                    rewritten.push_str(&format!("{{__f{digits}{rest}}}"));
                }
                position = if end < characters.len() { end + 1 } else { end };
            }
            character => {
                rewritten.push(character);
                position += 1;
            }
        }
    }
    rewritten
}

/// A character scanner over the token text: enough to walk an enum declaration
/// while respecting nesting and string literals.
struct Scanner {
    characters: Vec<char>,
    position: usize,
}

impl Scanner {
    fn new(text: &str) -> Self {
        Self {
            characters: text.chars().collect(),
            position: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek();
        if character.is_some() {
            self.position += 1;
        }
        character
    }

    /// Skips whitespace, line comments and block comments.
    ///
    /// Doc comments matter here: `TokenStream::to_string` hands them over as the
    /// `/// ...` text they were written as, not as `#[doc]` attributes.
    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(character) if character.is_whitespace() => self.position += 1,
                Some('/') if self.characters.get(self.position + 1) == Some(&'/') => {
                    while let Some(character) = self.bump() {
                        if character == '\n' {
                            break;
                        }
                    }
                }
                Some('/') if self.characters.get(self.position + 1) == Some(&'*') => {
                    self.position += 2;
                    let mut depth = 1;
                    while depth > 0 {
                        match self.bump() {
                            Some('*') if self.peek() == Some('/') => {
                                self.position += 1;
                                depth -= 1;
                            }
                            Some('/') if self.peek() == Some('*') => {
                                self.position += 1;
                                depth += 1;
                            }
                            Some(_) => {}
                            None => return,
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn eat(&mut self, text: &str) -> bool {
        let expected = text.chars().collect::<Vec<_>>();
        if self.characters[self.position..].starts_with(&expected) {
            self.position += expected.len();
            true
        } else {
            false
        }
    }

    fn identifier(&mut self) -> Result<String, String> {
        self.skip_trivia();
        let mut identifier = String::new();
        while let Some(character) = self.peek() {
            if character.is_alphanumeric() || character == '_' || character == '\'' {
                identifier.push(character);
                self.position += 1;
            } else {
                break;
            }
        }
        if identifier.is_empty() {
            Err(format!(
                "expected a name, found `{}`",
                self.peek().unwrap_or(' ')
            ))
        } else {
            Ok(identifier)
        }
    }

    /// Consumes `#[...]` and returns the text inside the brackets.
    fn attribute(&mut self) -> Result<String, String> {
        self.skip_trivia();
        if !self.eat("#") {
            return Err("expected an attribute".to_owned());
        }
        self.skip_trivia();
        if !self.eat("[") {
            return Err("expected `[` after `#`".to_owned());
        }
        let body = self.until_balanced_bracket(']')?;
        Ok(body)
    }

    /// Consumes up to the matching closing delimiter, returns the text before it.
    fn until_balanced_bracket(&mut self, closing: char) -> Result<String, String> {
        let mut depth = 0;
        let mut body = String::new();
        loop {
            let character = self.bump().ok_or_else(|| format!("expected `{closing}`"))?;
            match character {
                '"' => {
                    body.push(character);
                    body.push_str(&self.string_body()?);
                }
                '[' | '(' | '{' => {
                    depth += 1;
                    body.push(character);
                }
                ']' | ')' | '}' => {
                    if character == closing && depth == 0 {
                        return Ok(body);
                    }
                    depth -= 1;
                    body.push(character);
                }
                character => body.push(character),
            }
        }
    }

    /// Consumes a string literal after its opening quote and returns it with the
    /// closing quote, escapes preserved.
    fn string_body(&mut self) -> Result<String, String> {
        let mut body = String::new();
        loop {
            let character = self.bump().ok_or("the string literal never ends")?;
            body.push(character);
            match character {
                '\\' => {
                    if let Some(escaped) = self.bump() {
                        body.push(escaped);
                    }
                }
                '"' => return Ok(body),
                _ => {}
            }
        }
    }

    fn skip_parenthesized_visibility(&mut self) -> Result<(), String> {
        self.skip_trivia();
        if self.peek() != Some('(') {
            return Ok(());
        }
        self.bump();
        self.until_balanced_bracket(')')?;
        Ok(())
    }

    fn variants(&mut self) -> Result<Vec<Variant>, String> {
        let mut variants = Vec::new();
        loop {
            self.skip_trivia();
            let mut error_attribute = None;
            while self.peek() == Some('#') {
                let body = self.attribute()?;
                let body = body.trim();
                if let Some(rest) = body.strip_prefix("error") {
                    error_attribute = Some(parse_error_attribute(rest)?);
                }
                self.skip_trivia();
            }
            if self.peek() == Some('}') {
                self.bump();
                return Ok(variants);
            }
            if self.peek().is_none() {
                return Err("the enum body never closes".to_owned());
            }
            let name = self.identifier()?;
            self.skip_trivia();
            let fields = match self.peek() {
                Some('(') => self.tuple_fields()?,
                Some('{') => self.named_fields()?,
                _ => Vec::new(),
            };
            let message = error_attribute
                .ok_or_else(|| format!("variant `{name}` has no `#[error(...)]` attribute"))?;
            variants.push(Variant {
                name,
                fields,
                message,
            });
            self.skip_trivia();
            if self.peek() == Some(',') {
                self.bump();
            }
        }
    }

    fn tuple_fields(&mut self) -> Result<Vec<Field>, String> {
        if !self.eat("(") {
            return Err("expected `(`".to_owned());
        }
        let mut fields = Vec::new();
        loop {
            self.skip_trivia();
            if self.peek() == Some(')') {
                self.bump();
                return Ok(fields);
            }
            let attributes = self.field_attributes()?;
            let ty = self.until_field_ends(&[',', ')']);
            fields.push(Field {
                name: format!("__f{}", fields.len()),
                is_named: false,
                ty,
                is_source: attributes.source,
                is_from: attributes.from,
            });
            self.skip_trivia();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(')') => {
                    self.bump();
                    return Ok(fields);
                }
                Some(character) => {
                    return Err(format!("unexpected `{character}` in the field list"))
                }
                None => return Err("the field list never closes".to_owned()),
            }
        }
    }

    fn named_fields(&mut self) -> Result<Vec<Field>, String> {
        if !self.eat("{") {
            return Err("expected `{`".to_owned());
        }
        let mut fields = Vec::new();
        loop {
            self.skip_trivia();
            if self.peek() == Some('}') {
                self.bump();
                return Ok(fields);
            }
            let attributes = self.field_attributes()?;
            let name = self.identifier()?;
            self.skip_trivia();
            if !self.eat(":") {
                return Err(format!("expected `:` after the field `{name}`"));
            }
            let ty = self.until_field_ends(&[',', '}']);
            fields.push(Field {
                name,
                is_named: true,
                ty,
                is_source: attributes.source,
                is_from: attributes.from,
            });
            self.skip_trivia();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some('}') => {
                    self.bump();
                    return Ok(fields);
                }
                Some(character) => {
                    return Err(format!("unexpected `{character}` in the field list"))
                }
                None => return Err("the field list never closes".to_owned()),
            }
        }
    }

    fn field_attributes(&mut self) -> Result<FieldAttributes, String> {
        let mut attributes = FieldAttributes::default();
        self.skip_trivia();
        while self.peek() == Some('#') {
            let body = self.attribute()?;
            match body.trim() {
                "source" => attributes.source = true,
                "from" => attributes.from = true,
                "backtrace" => {
                    return Err(
                        "the offline thiserror shim does not model `#[backtrace]`".to_owned()
                    )
                }
                _ => {}
            }
            self.skip_trivia();
        }
        Ok(attributes)
    }

    /// Reads a type up to a top-level `,` or closing delimiter, nesting included.
    fn until_field_ends(&mut self, stops: &[char]) -> String {
        let mut depth = 0;
        let mut ty = String::new();
        while let Some(character) = self.peek() {
            if depth == 0 && stops.contains(&character) {
                break;
            }
            match character {
                '<' | '(' | '[' | '{' => depth += 1,
                '>' | ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
            ty.push(character);
            self.position += 1;
        }
        ty.trim().to_owned()
    }
}

#[derive(Default)]
struct FieldAttributes {
    source: bool,
    from: bool,
}

/// Parses what follows `error` inside the attribute: a message or `transparent`.
fn parse_error_attribute(rest: &str) -> Result<Option<String>, String> {
    let rest = rest.trim();
    let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) else {
        return Err("expected `#[error(\"...\")]` or `#[error(transparent)]`".to_owned());
    };
    let inner = inner.trim();
    if inner == "transparent" {
        return Ok(None);
    }
    if !inner.starts_with('"') || !inner.ends_with('"') || inner.len() < 2 {
        return Err("the offline thiserror shim only reads plain message strings".to_owned());
    }
    Ok(Some(inner[1..inner.len() - 1].to_owned()))
}
