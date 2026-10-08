use proc_macro2::TokenStream as TokenStream2;
use std::collections::BTreeMap;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Expr, ExprLit, Lit, Meta, Token};

pub(super) type Options = BTreeMap<String, Expr>;

pub(super) fn parse_options(tokens: TokenStream2) -> Result<Options, syn::Error> {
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
                let name = name.to_string();
                if options.contains_key(&name) {
                    return Err(syn::Error::new_spanned(
                        value.path,
                        format!("duplicate option `{name}`"),
                    ));
                }
                options.insert(name, value.value);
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

pub(super) fn validate_options(options: &Options, allowed: &[&str]) -> Result<(), syn::Error> {
    if let Some((name, value)) = options
        .iter()
        .find(|(name, _)| !allowed.contains(&name.as_str()))
    {
        return Err(syn::Error::new_spanned(
            value,
            format!("unknown option `{name}`"),
        ));
    }
    Ok(())
}

pub(super) fn string_option(options: &Options, key: &str) -> Result<Option<String>, syn::Error> {
    let Some(expression) = options.get(key) else {
        return Ok(None);
    };
    let Expr::Lit(ExprLit {
        lit: Lit::Str(value),
        ..
    }) = expression
    else {
        return Err(syn::Error::new_spanned(
            expression,
            format!("expected a string literal for option `{key}`"),
        ));
    };
    Ok(Some(value.value()))
}

pub(super) fn bool_option(options: &Options, key: &str) -> Result<Option<bool>, syn::Error> {
    let Some(expression) = options.get(key) else {
        return Ok(None);
    };
    let Expr::Lit(ExprLit {
        lit: Lit::Bool(value),
        ..
    }) = expression
    else {
        return Err(syn::Error::new_spanned(
            expression,
            format!("expected a boolean literal for option `{key}`"),
        ));
    };
    Ok(Some(value.value))
}

#[cfg(test)]
mod tests {
    use super::{bool_option, parse_options, string_option, validate_options};
    use proc_macro2::TokenStream as TokenStream2;

    fn parse(input: &str) -> Result<super::Options, syn::Error> {
        parse_options(input.parse::<TokenStream2>().expect("valid token stream"))
    }

    #[test]
    fn reads_supported_string_and_boolean_literals() {
        let options =
            parse("name = \"feature.cache\", having_value = \"ready\", match_if_missing = true")
                .expect("parse options");
        validate_options(&options, &["name", "having_value", "match_if_missing"])
            .expect("supported options");

        assert_eq!(
            string_option(&options, "name").unwrap().as_deref(),
            Some("feature.cache")
        );
        assert_eq!(
            string_option(&options, "having_value").unwrap().as_deref(),
            Some("ready")
        );
        assert_eq!(
            bool_option(&options, "match_if_missing").unwrap(),
            Some(true)
        );
        assert_eq!(bool_option(&options, "not_set").unwrap(), None);
    }

    #[test]
    fn rejects_duplicate_options() {
        let error = parse("name = \"first\", name = \"second\"")
            .expect_err("duplicate keys must be rejected");
        assert!(error.to_string().contains("duplicate option `name`"));
    }

    #[test]
    fn rejects_unknown_options() {
        let options = parse("name = \"cache\", match_if_mising = true").expect("parse options");
        let error = validate_options(&options, &["name", "match_if_missing"])
            .expect_err("unknown keys must be rejected");
        assert!(error
            .to_string()
            .contains("unknown option `match_if_mising`"));
    }

    #[test]
    fn rejects_non_string_values_for_string_options() {
        let options = parse("name = 42").expect("parse options");
        let error = string_option(&options, "name").expect_err("name must be a string");
        assert!(error.to_string().contains("expected a string literal"));
    }

    #[test]
    fn rejects_non_boolean_values_for_boolean_options() {
        let options = parse("match_if_missing = \"true\"").expect("parse options");
        let error = bool_option(&options, "match_if_missing")
            .expect_err("match_if_missing must be a boolean");
        assert!(error.to_string().contains("expected a boolean literal"));
    }
}
