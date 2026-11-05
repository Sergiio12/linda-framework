use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use std::collections::HashSet;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, Data, DeriveInput, Expr, ExprLit, Fields, Lit, Meta, Token, Type,
};

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum Rule {
    Required,
    Email,
    Uuid,
    Url,
    Slug,
    Length {
        min: Option<usize>,
        max: Option<usize>,
    },
    Range {
        min: Option<Expr>,
        max: Option<Expr>,
    },
}

pub(super) fn expand(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let fields = match input.data {
        Data::Struct(data) => match data.fields {
            Fields::Named(fields) => fields.named,
            _ => {
                return syn::Error::new_spanned(
                    name,
                    "Validate can currently be derived only for structs with named fields",
                )
                .to_compile_error()
                .into();
            }
        },
        _ => {
            return syn::Error::new_spanned(name, "Validate can only be derived for structs")
                .to_compile_error()
                .into();
        }
    };

    let mut checks = Vec::new();
    for field in fields {
        let Some(field_name) = field.ident else {
            continue;
        };
        let rules = match parse_field_rules(&field.attrs) {
            Ok(rules) => rules,
            Err(error) => return error.to_compile_error().into(),
        };
        for rule in rules {
            checks.push(expand_rule(&field_name, &field.ty, rule));
        }
    }

    quote! {
        impl #impl_generics ::linda::validation::Validate for #name #type_generics #where_clause {
            fn validate(&self) -> ::linda::validation::ValidationErrors {
                let mut __linda_validation_errors = ::linda::validation::ValidationErrors::new();
                #(#checks)*
                __linda_validation_errors
            }
        }
    }
    .into()
}

fn parse_field_rules(attributes: &[Attribute]) -> syn::Result<Vec<Rule>> {
    let mut rules = Vec::new();
    let mut seen = HashSet::new();

    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("validate"))
    {
        let Meta::List(list) = &attribute.meta else {
            return Err(syn::Error::new_spanned(
                attribute,
                "validation constraints use #[validate(...)]",
            ));
        };
        let entries =
            Punctuated::<Meta, Token![,]>::parse_terminated.parse2(list.tokens.clone())?;
        for meta in entries {
            let rule = match &meta {
                Meta::Path(path) if path.is_ident("required") => Rule::Required,
                Meta::Path(path) if path.is_ident("email") => Rule::Email,
                Meta::Path(path) if path.is_ident("uuid") => Rule::Uuid,
                Meta::Path(path) if path.is_ident("url") => Rule::Url,
                Meta::Path(path) if path.is_ident("slug") => Rule::Slug,
                Meta::List(list) if list.path.is_ident("length") => {
                    let (min, max) = parse_length_bounds(list)?;
                    if min.is_none() && max.is_none() {
                        return Err(syn::Error::new_spanned(
                            list,
                            "length needs at least one of min or max",
                        ));
                    }
                    Rule::Length { min, max }
                }
                Meta::List(list) if list.path.is_ident("range") => {
                    let (min, max) = parse_range_bounds(list)?;
                    if min.is_none() && max.is_none() {
                        return Err(syn::Error::new_spanned(
                            list,
                            "range needs at least one of min or max",
                        ));
                    }
                    Rule::Range { min, max }
                }
                _ => {
                    return Err(syn::Error::new_spanned(
                        meta,
                        "supported validation constraints are required, email, uuid, url, slug, length(...), and range(...)",
                    ));
                }
            };
            let rule_name = match &rule {
                Rule::Required => "required",
                Rule::Email => "email",
                Rule::Uuid => "uuid",
                Rule::Url => "url",
                Rule::Slug => "slug",
                Rule::Length { .. } => "length",
                Rule::Range { .. } => "range",
            };
            if !seen.insert(rule_name.to_owned()) {
                return Err(syn::Error::new_spanned(
                    meta,
                    format!("the `{rule_name}` constraint may only be declared once per field"),
                ));
            }
            rules.push(rule);
        }
    }
    Ok(rules)
}

fn parse_length_bounds(list: &syn::MetaList) -> syn::Result<(Option<usize>, Option<usize>)> {
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let mut min = None;
    let mut max = None;
    for meta in parser.parse2(list.tokens.clone())? {
        let Meta::NameValue(value) = &meta else {
            return Err(syn::Error::new_spanned(
                meta,
                "length bounds use min = <integer> and max = <integer>",
            ));
        };
        let bound = if value.path.is_ident("min") {
            &mut min
        } else if value.path.is_ident("max") {
            &mut max
        } else {
            return Err(syn::Error::new_spanned(
                &value.path,
                "length supports only min and max",
            ));
        };
        if bound.is_some() {
            return Err(syn::Error::new_spanned(meta, "duplicate length bound"));
        }
        let Expr::Lit(ExprLit {
            lit: Lit::Int(literal),
            ..
        }) = &value.value
        else {
            return Err(syn::Error::new_spanned(
                &value.value,
                "length bounds must be non-negative integer literals",
            ));
        };
        *bound = Some(literal.base10_parse::<usize>()?);
    }
    if let (Some(minimum), Some(maximum)) = (min, max) {
        if minimum > maximum {
            return Err(syn::Error::new_spanned(
                list,
                "length min must not exceed max",
            ));
        }
    }
    Ok((min, max))
}

fn parse_range_bounds(list: &syn::MetaList) -> syn::Result<(Option<Expr>, Option<Expr>)> {
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let mut min = None;
    let mut max = None;
    for meta in parser.parse2(list.tokens.clone())? {
        let Meta::NameValue(value) = &meta else {
            return Err(syn::Error::new_spanned(
                meta,
                "range bounds use min = <number> and max = <number>",
            ));
        };
        let bound = if value.path.is_ident("min") {
            &mut min
        } else if value.path.is_ident("max") {
            &mut max
        } else {
            return Err(syn::Error::new_spanned(
                &value.path,
                "range supports only min and max",
            ));
        };
        if bound.is_some() {
            return Err(syn::Error::new_spanned(meta, "duplicate range bound"));
        }
        if !is_numeric_literal(&value.value) {
            return Err(syn::Error::new_spanned(
                &value.value,
                "range bounds must be numeric literals",
            ));
        }
        *bound = Some(value.value.clone());
    }
    Ok((min, max))
}

fn is_numeric_literal(expression: &Expr) -> bool {
    match expression {
        Expr::Lit(ExprLit { lit, .. }) => matches!(lit, Lit::Int(_) | Lit::Float(_)),
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => {
            is_numeric_literal(&unary.expr)
        }
        _ => false,
    }
}

fn expand_rule(field: &syn::Ident, field_type: &Type, rule: Rule) -> TokenStream2 {
    let field_name = syn::LitStr::new(&field.to_string(), field.span());
    match rule {
        Rule::Required => quote! {
            if !::linda::validation::RequiredValue::is_present(&self.#field) {
                __linda_validation_errors.push(#field_name, "required", "es obligatorio");
            }
        },
        Rule::Email => quote! {
            if !::linda::validation::EmailValue::has_valid_email_shape(&self.#field) {
                __linda_validation_errors.push(
                    #field_name,
                    "email",
                    "no tiene un formato básico de correo electrónico válido",
                );
            }
        },
        Rule::Uuid => quote! {
            if !::linda::validation::UuidValue::has_valid_uuid_shape(&self.#field) {
                __linda_validation_errors.push(
                    #field_name,
                    "uuid",
                    "no tiene un formato UUID canónico válido",
                );
            }
        },
        Rule::Url => quote! {
            if !::linda::validation::UrlValue::has_valid_url_shape(&self.#field) {
                __linda_validation_errors.push(
                    #field_name,
                    "url",
                    "no es una URL HTTP/HTTPS válida",
                );
            }
        },
        Rule::Slug => quote! {
            if !::linda::validation::SlugValue::has_valid_slug_shape(&self.#field) {
                __linda_validation_errors.push(
                    #field_name,
                    "slug",
                    "solo admite minúsculas ASCII, dígitos y guiones intermedios",
                );
            }
        },
        Rule::Length { min, max } => {
            let minimum_check = min.map(|minimum| {
                quote! {
                    if __linda_length < #minimum {
                        __linda_validation_errors.push(
                            #field_name,
                            "min_length",
                            format!("debe tener al menos {} caracteres o elementos", #minimum),
                        );
                    }
                }
            });
            let maximum_check = max.map(|maximum| {
                quote! {
                    if __linda_length > #maximum {
                        __linda_validation_errors.push(
                            #field_name,
                            "max_length",
                            format!("no debe superar {} caracteres o elementos", #maximum),
                        );
                    }
                }
            });
            quote! {
                if let Some(__linda_length) =
                    ::linda::validation::LengthValue::validation_length(&self.#field)
                {
                    #minimum_check
                    #maximum_check
                }
            }
        }
        Rule::Range { min, max } => {
            let minimum_check = min.map(|minimum| {
                quote! {
                    let __linda_minimum = #minimum;
                    if __linda_value < &__linda_minimum {
                        __linda_validation_errors.push(
                            #field_name,
                            "min",
                            format!("debe ser mayor o igual que {}", __linda_minimum),
                        );
                    }
                }
            });
            let maximum_check = max.map(|maximum| {
                quote! {
                    let __linda_maximum = #maximum;
                    if __linda_value > &__linda_maximum {
                        __linda_validation_errors.push(
                            #field_name,
                            "max",
                            format!("debe ser menor o igual que {}", __linda_maximum),
                        );
                    }
                }
            });
            let checks = quote! {
                #minimum_check
                #maximum_check
            };
            if option_inner(field_type).is_some() {
                quote! {
                    if let Some(__linda_value) = self.#field.as_ref() {
                        #checks
                    }
                }
            } else {
                quote! {
                    let __linda_value = &self.#field;
                    #checks
                }
            }
        }
    }
}

fn option_inner(field_type: &Type) -> Option<&Type> {
    let Type::Path(type_path) = field_type else {
        return None;
    };
    let segment = type_path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        syn::GenericArgument::Type(inner) => Some(inner),
        _ => None,
    })
}
