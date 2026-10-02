//! Build-environment gates for optional auto-configuration items.
//!
//! These macros run while the compiler expands a consuming crate. Use the
//! runtime condition API when values should come from application TOML.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use std::collections::BTreeMap;
use std::env;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Expr, ExprLit, Lit, Meta, Token};

/// Keeps an item when a build-time environment property matches a value.
///
/// Example: `#[conditional_on_property(name = "LINDA_CACHE", having_value = "true")]`.
/// A dotted property is also checked as `LINDA_` plus its upper-case underscore form.
#[proc_macro_attribute]
pub fn conditional_on_property(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let options = match parse_options(attributes.into()) {
        Ok(options) => options,
        Err(error) => return error.to_compile_error().into(),
    };
    let Some(name) = string_option(&options, "name") else {
        return syn::Error::new(proc_macro2::Span::call_site(), "expected `name = \"...\"`")
            .to_compile_error()
            .into();
    };
    let expected = string_option(&options, "having_value").unwrap_or_else(|| "true".to_owned());
    let match_if_missing = bool_option(&options, "match_if_missing").unwrap_or(false);
    let is_enabled = read_property(&name)
        .map(|value| value == expected)
        .unwrap_or(match_if_missing);
    if is_enabled {
        item
    } else {
        TokenStream::new()
    }
}

/// Keeps an item when the named build-time component is not declared present.
///
/// `LINDA_COMPONENT_<NAME>=true` marks a component as present. Alternatively,
/// `LINDA_COMPONENTS` accepts a comma-separated set of present component names.
#[proc_macro_attribute]
pub fn conditional_on_missing_component(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let options = match parse_options(attributes.into()) {
        Ok(options) => options,
        Err(error) => return error.to_compile_error().into(),
    };
    let Some(name) = string_option(&options, "name") else {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "expected `name = \"ComponentName\"`",
        )
        .to_compile_error()
        .into();
    };

    let marker_name = format!("LINDA_COMPONENT_{}", normalize(&name));
    let explicitly_present = env::var(&marker_name)
        .map(|value| {
            matches!(
                value.to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
        || env::var("LINDA_COMPONENTS")
            .map(|components| {
                components
                    .split(',')
                    .map(str::trim)
                    .any(|component| normalize(component) == normalize(&name))
            })
            .unwrap_or(false);

    if explicitly_present {
        TokenStream::new()
    } else {
        item
    }
}

fn parse_options(tokens: TokenStream2) -> Result<BTreeMap<String, Expr>, syn::Error> {
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let metas = parser.parse2(tokens)?;
    let mut options = BTreeMap::new();
    for meta in metas {
        match meta {
            Meta::NameValue(value) => {
                let Some(name) = value.path.get_ident() else {
                    return Err(syn::Error::new_spanned(
                        value.path,
                        "expected a simple option name",
                    ));
                };
                options.insert(name.to_string(), value.value);
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "expected options in `key = value` form",
                ));
            }
        }
    }
    Ok(options)
}

fn string_option(options: &BTreeMap<String, Expr>, key: &str) -> Option<String> {
    let Expr::Lit(ExprLit {
        lit: Lit::Str(value),
        ..
    }) = options.get(key)?
    else {
        return None;
    };
    Some(value.value())
}

fn bool_option(options: &BTreeMap<String, Expr>, key: &str) -> Option<bool> {
    let Expr::Lit(ExprLit {
        lit: Lit::Bool(value),
        ..
    }) = options.get(key)?
    else {
        return None;
    };
    Some(value.value)
}

fn read_property(name: &str) -> Option<String> {
    env::var(name).ok().or_else(|| {
        let normalized = normalize(name);
        let key = if normalized.starts_with("LINDA_") {
            normalized
        } else {
            format!("LINDA_{normalized}")
        };
        env::var(key).ok()
    })
}

fn normalize(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '.' | '-' => '_',
            other => other.to_ascii_uppercase(),
        })
        .collect()
}
