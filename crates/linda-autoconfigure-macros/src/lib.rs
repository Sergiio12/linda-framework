//! Build-environment gates for optional auto-configuration items.
//!
//! These macros run while the compiler expands a consuming crate. Use the
//! runtime condition API when values should come from application TOML.

mod environment;
mod options;

use environment::{component_is_present, read_property};
use options::{bool_option, parse_options, string_option, validate_options};
use proc_macro::TokenStream;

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
    if let Err(error) = validate_options(&options, &["name", "having_value", "match_if_missing"]) {
        return error.to_compile_error().into();
    }
    let name = match string_option(&options, "name") {
        Ok(Some(name)) => name,
        Ok(None) => {
            return syn::Error::new(proc_macro2::Span::call_site(), "expected `name = \"...\"`")
                .to_compile_error()
                .into();
        }
        Err(error) => return error.to_compile_error().into(),
    };
    let expected = match string_option(&options, "having_value") {
        Ok(Some(value)) => value,
        Ok(None) => "true".to_owned(),
        Err(error) => return error.to_compile_error().into(),
    };
    let match_if_missing = match bool_option(&options, "match_if_missing") {
        Ok(Some(value)) => value,
        Ok(None) => false,
        Err(error) => return error.to_compile_error().into(),
    };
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
    if let Err(error) = validate_options(&options, &["name"]) {
        return error.to_compile_error().into();
    }
    let name = match string_option(&options, "name") {
        Ok(Some(name)) => name,
        Ok(None) => {
            return syn::Error::new(
                proc_macro2::Span::call_site(),
                "expected `name = \"ComponentName\"`",
            )
            .to_compile_error()
            .into();
        }
        Err(error) => return error.to_compile_error().into(),
    };

    let explicitly_present = component_is_present(&name);

    if explicitly_present {
        TokenStream::new()
    } else {
        item
    }
}
