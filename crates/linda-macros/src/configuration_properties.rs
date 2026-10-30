use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, Expr, ExprLit, Field, Fields, ItemStruct, Lit, LitStr, Meta,
    PathArguments, Token, Type,
};

/// Names generated bindings rely on; field identifiers may not use them.
const RESERVED_PREFIX: &str = "__linda_";

struct PropertiesOptions {
    prefix: LitStr,
}

struct FieldOptions {
    /// `name` override; the field identifier is used when absent.
    segment: Option<String>,
    default: Option<LitStr>,
}

/// How one field is read from the environment.
enum Binding {
    /// A `FromStr` scalar such as `String`, `bool`, or a number.
    Scalar(Type),
    /// `Option<scalar>`.
    OptionalScalar(Type),
    /// `Vec<scalar>` read from a comma-separated value.
    List(Type),
    /// `Option<Vec<scalar>>`.
    OptionalList(Type),
    /// A nested struct bound one level deeper.
    Nested(Type),
    /// `Option<nested struct>`, bound only when the nested table exists.
    OptionalNested(Type),
}

pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let options = match parse_options(attributes) {
        Ok(options) => options,
        Err(error) => return error.to_compile_error().into(),
    };
    let mut item = parse_macro_input!(item as ItemStruct);
    let name = item.ident.clone();
    if !item.generics.params.is_empty() {
        return syn::Error::new_spanned(
            &item.generics,
            "configuration property structs cannot be generic",
        )
        .to_compile_error()
        .into();
    }
    if let Some(attribute) = item
        .attrs
        .iter()
        .find(|attribute| attribute.path().is_ident("property"))
    {
        return syn::Error::new_spanned(
            attribute,
            "`#[property(...)]` belongs on fields; declare the struct prefix with `#[configuration_properties(prefix = \"...\")]`",
        )
        .to_compile_error()
        .into();
    }

    let mut bindings = Vec::new();
    let mut field_names = Vec::new();
    {
        let Fields::Named(fields) = &mut item.fields else {
            return syn::Error::new_spanned(
                &name,
                "`configuration_properties` requires a struct with named fields",
            )
            .to_compile_error()
            .into();
        };
        for field in fields.named.iter_mut() {
            let Some(field_name) = field.ident.clone() else {
                return syn::Error::new_spanned(
                    &field.ty,
                    "expected named struct field identifier",
                )
                .to_compile_error()
                .into();
            };
            if field_name.to_string().starts_with(RESERVED_PREFIX) {
                return syn::Error::new_spanned(
                    &field_name,
                    format!(
                        "configuration property fields must not start with `{RESERVED_PREFIX}`"
                    ),
                )
                .to_compile_error()
                .into();
            }
            match expand_field(field) {
                Ok(binding) => bindings.push(binding),
                Err(error) => return error.to_compile_error().into(),
            }
            field_names.push(field_name);
        }
    }

    let prefix = options.prefix;
    let bind_at_allow = if bindings.is_empty() {
        quote!(#[allow(unused_variables)])
    } else {
        TokenStream2::new()
    };
    let expanded = quote! {
        #item

        impl ::linda::core::ConfigurationProperties for #name {
            const PREFIX: &'static str = #prefix;

            #bind_at_allow
            fn bind_at(
                __linda_environment: &::linda::core::Environment,
                __linda_prefix: &str,
            ) -> ::std::result::Result<Self, ::linda::core::ConfigurationPropertiesError> {
                #(#bindings)*
                ::std::result::Result::Ok(Self {
                    #(#field_names,)*
                })
            }
        }

        impl #name {
            /// Binds this configuration struct from an environment.
            ///
            /// Equivalent to `<Self as ConfigurationProperties>::bind`, provided
            /// so callers do not need the trait in scope. The name is reserved by
            /// the `configuration_properties` macro.
            pub fn from_environment(
                environment: &::linda::core::Environment,
            ) -> ::std::result::Result<Self, ::linda::core::ConfigurationPropertiesError> {
                <Self as ::linda::core::ConfigurationProperties>::bind(environment)
            }
        }
    };
    expanded.into()
}

/// Generates `let <field> = <expression>;` and removes the `#[property]` helper.
fn expand_field(field: &mut Field) -> syn::Result<TokenStream2> {
    let Some(field_name) = field.ident.clone() else {
        return Err(syn::Error::new_spanned(
            &field.ty,
            "expected named struct field identifier",
        ));
    };
    let options = parse_field_options(&field.attrs)?;
    field
        .attrs
        .retain(|attribute| !attribute.path().is_ident("property"));
    let segment = options
        .segment
        .clone()
        .unwrap_or_else(|| field_name.to_string());

    let binding = classify(&field.ty)?;
    if options.default.is_some() {
        let message = match &binding {
            Binding::Nested(_) => {
                "a default value is not supported for nested configuration structs"
            }
            Binding::OptionalScalar(_) | Binding::OptionalList(_) | Binding::OptionalNested(_) => {
                "a default value is redundant for `Option<T>` fields; use `#[property(default = \"\")]` on a plain `Vec<T>` for an empty list"
            }
            _ => "",
        };
        if !message.is_empty() {
            return Err(syn::Error::new_spanned(&field.ty, message));
        }
    }

    let key = quote!(
        <Self as ::linda::core::ConfigurationProperties>::property_key(__linda_prefix, #segment)
    );
    let default = options.default;
    let value = match &binding {
        Binding::Scalar(ty) => expand_scalar(&key, ty, &default),
        Binding::OptionalScalar(ty) => expand_optional_scalar(&key, ty),
        Binding::List(ty) => expand_list(&key, ty, &default),
        Binding::OptionalList(ty) => expand_optional_list(&key, ty),
        Binding::Nested(ty) => expand_nested(&key, ty),
        Binding::OptionalNested(ty) => expand_optional_nested(&key, ty),
    };
    Ok(quote! {
        let #field_name = #value;
    })
}

/// Renders `source` as a value of `ty`, or a detailed binding error.
///
/// `bool` fields share Linda's relaxed spellings through
/// [`linda::core::parse_boolean`]; every other type parses with `FromStr`.
fn parse_expression(_key: &TokenStream2, ty: &Type, source: TokenStream2) -> TokenStream2 {
    if is_bool_type(ty) {
        quote!(::linda::core::parse_boolean(key.as_str(), #source)?)
    } else {
        quote!(
            <#ty as ::std::str::FromStr>::from_str(#source).map_err(|_| {
                ::linda::core::ConfigurationPropertiesError::InvalidValue {
                    key: key.clone(),
                    value: ::std::string::ToString::to_string(&#source),
                    expected: ::std::stringify!(#ty),
                }
            })?
        )
    }
}

fn expand_scalar(key: &TokenStream2, ty: &Type, default: &Option<LitStr>) -> TokenStream2 {
    let parsed = parse_expression(key, ty, quote!(raw));
    let missing = match default {
        Some(default) => parse_expression(key, ty, quote!(#default)),
        None => quote!({
            return ::std::result::Result::Err(
                ::linda::core::ConfigurationPropertiesError::MissingProperty { key },
            );
        }),
    };
    quote!({
        let key = #key;
        match __linda_environment.get(key.as_str()) {
            ::std::option::Option::Some(raw) => #parsed,
            ::std::option::Option::None => #missing,
        }
    })
}

fn expand_optional_scalar(key: &TokenStream2, ty: &Type) -> TokenStream2 {
    let parsed = parse_expression(key, ty, quote!(raw));
    quote!({
        let key = #key;
        match __linda_environment.get(key.as_str()) {
            ::std::option::Option::Some(raw) => ::std::option::Option::Some(#parsed),
            ::std::option::Option::None => ::std::option::Option::None,
        }
    })
}

fn expand_list(key: &TokenStream2, ty: &Type, default: &Option<LitStr>) -> TokenStream2 {
    let parsed = parse_list(key, ty, quote!(raw));
    let missing = match default {
        Some(default) => parse_list(key, ty, quote!(#default)),
        None => quote!({
            return ::std::result::Result::Err(
                ::linda::core::ConfigurationPropertiesError::MissingProperty { key },
            );
        }),
    };
    quote!({
        let key = #key;
        match __linda_environment.get(key.as_str()) {
            ::std::option::Option::Some(raw) => #parsed,
            ::std::option::Option::None => #missing,
        }
    })
}

fn expand_optional_list(key: &TokenStream2, ty: &Type) -> TokenStream2 {
    let parsed = parse_list(key, ty, quote!(raw));
    quote!({
        let key = #key;
        match __linda_environment.get(key.as_str()) {
            ::std::option::Option::Some(raw) => ::std::option::Option::Some(#parsed),
            ::std::option::Option::None => ::std::option::Option::None,
        }
    })
}

/// Parses a comma-separated value into `Vec<ty>`, ignoring empty segments.
///
/// The element expression is the `Result` itself, never a `?`: it runs inside
/// `.map()`, whose closure returns the element type, and `?` is only legal in a
/// closure that returns a `Result`. Collecting then assembles the `Vec`.
fn parse_list(key: &TokenStream2, ty: &Type, source: TokenStream2) -> TokenStream2 {
    let element = parse_list_element(key, ty, quote!(segment));
    quote!(
        #source
            .split(',')
            .map(|segment| segment.trim())
            .filter(|segment| !segment.is_empty())
            .map(|segment| #element)
            .collect::<::std::result::Result<
                ::std::vec::Vec<#ty>,
                ::linda::core::ConfigurationPropertiesError,
            >>()?
    )
}

/// Renders one comma-separated segment as a `Result<ty, ConfigurationPropertiesError>`.
///
/// Same spellings as [`parse_expression`], but without the trailing `?`.
fn parse_list_element(_key: &TokenStream2, ty: &Type, source: TokenStream2) -> TokenStream2 {
    if is_bool_type(ty) {
        quote!(::linda::core::parse_boolean(key.as_str(), #source))
    } else {
        quote!(
            <#ty as ::std::str::FromStr>::from_str(#source).map_err(|_| {
                ::linda::core::ConfigurationPropertiesError::InvalidValue {
                    key: key.clone(),
                    value: ::std::string::ToString::to_string(&#source),
                    expected: ::std::stringify!(#ty),
                }
            })
        )
    }
}

fn expand_nested(key: &TokenStream2, ty: &Type) -> TokenStream2 {
    quote!({
        let key = #key;
        if __linda_environment.contains(key.as_str()) {
            return ::std::result::Result::Err(
                ::linda::core::ConfigurationPropertiesError::ExpectedObject { key },
            );
        }
        <#ty as ::linda::core::ConfigurationProperties>::bind_at(__linda_environment, &key)?
    })
}

fn expand_optional_nested(key: &TokenStream2, ty: &Type) -> TokenStream2 {
    quote!({
        let key = #key;
        if __linda_environment.contains(key.as_str()) {
            return ::std::result::Result::Err(
                ::linda::core::ConfigurationPropertiesError::ExpectedObject { key },
            );
        }
        if __linda_environment.contains_prefix(key.as_str()) {
            ::std::option::Option::Some(
                <#ty as ::linda::core::ConfigurationProperties>::bind_at(
                    __linda_environment,
                    &key,
                )?,
            )
        } else {
            ::std::option::Option::None
        }
    })
}

fn classify(ty: &Type) -> syn::Result<Binding> {
    let Type::Path(type_path) = ty else {
        return Err(unsupported_type(ty));
    };
    let Some(segment) = type_path.path.segments.last() else {
        return Err(unsupported_type(ty));
    };
    match segment.ident.to_string().as_str() {
        "Option" => match generic_argument(&segment.arguments) {
            Some(inner) => match classify(inner)? {
                Binding::Scalar(ty) => Ok(Binding::OptionalScalar(ty)),
                Binding::List(ty) => Ok(Binding::OptionalList(ty)),
                Binding::Nested(ty) => Ok(Binding::OptionalNested(ty)),
                _ => Err(syn::Error::new_spanned(
                    inner,
                    "nested `Option` fields are not supported",
                )),
            },
            None => Err(unsupported_type(ty)),
        },
        "Vec" => match generic_argument(&segment.arguments) {
            Some(inner) => match classify(inner)? {
                Binding::Scalar(ty) => Ok(Binding::List(ty)),
                _ => Err(syn::Error::new_spanned(
                    inner,
                    "only vectors of scalar values are supported; `Vec<T>` elements must implement `FromStr`",
                )),
            },
            None => Err(unsupported_type(ty)),
        },
        "String" | "bool" | "f32" | "f64" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize"
        | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => Ok(Binding::Scalar(ty.clone())),
        "Arc" | "Box" | "Rc" | "Cell" | "RefCell" | "Cow" => Err(syn::Error::new_spanned(
            ty,
            "wrapped configuration fields are not supported; bind an owned value instead",
        )),
        _ => Ok(Binding::Nested(ty.clone())),
    }
}

fn is_bool_type(ty: &Type) -> bool {
    matches!(ty, Type::Path(type_path)
        if type_path
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "bool"))
}

fn generic_argument(arguments: &PathArguments) -> Option<&Type> {
    let PathArguments::AngleBracketed(arguments) = arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        syn::GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}

fn unsupported_type(ty: &Type) -> syn::Error {
    syn::Error::new_spanned(
        ty,
        "unsupported configuration property type; use `String`, `bool`, a numeric type, `Option<T>`, `Vec<T>`, or a nested struct that implements `ConfigurationProperties`",
    )
}

fn parse_options(attributes: TokenStream) -> syn::Result<PropertiesOptions> {
    if attributes.is_empty() {
        return Ok(PropertiesOptions {
            prefix: LitStr::new("", proc_macro2::Span::call_site()),
        });
    }
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let entries = parser.parse2(attributes.into())?;
    let mut prefix: Option<LitStr> = None;
    for entry in entries {
        let Meta::NameValue(name_value) = &entry else {
            return Err(syn::Error::new_spanned(
                entry,
                "configuration properties options use the form #[configuration_properties(prefix = \"app\")]",
            ));
        };
        if !name_value.path.is_ident("prefix") {
            return Err(syn::Error::new_spanned(
                &entry,
                "unknown configuration properties option; the supported option is `prefix`",
            ));
        }
        if prefix.is_some() {
            return Err(syn::Error::new_spanned(&entry, "duplicate `prefix` option"));
        }
        let Expr::Lit(ExprLit {
            lit: Lit::Str(value),
            ..
        }) = &name_value.value
        else {
            return Err(syn::Error::new_spanned(
                &name_value.value,
                "the configuration prefix must be a string literal",
            ));
        };
        prefix = Some(normalized_prefix(value)?);
    }
    Ok(PropertiesOptions {
        prefix: prefix.unwrap_or_else(|| LitStr::new("", proc_macro2::Span::call_site())),
    })
}

fn normalized_prefix(prefix: &LitStr) -> syn::Result<LitStr> {
    let value = prefix.value();
    if value.is_empty() {
        return Ok(LitStr::new("", prefix.span()));
    }
    let segments = value.split('.').map(str::trim).collect::<Vec<_>>();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Err(syn::Error::new_spanned(
            prefix,
            "the configuration prefix must not contain empty segments",
        ));
    }
    Ok(LitStr::new(&segments.join("."), prefix.span()))
}

fn parse_field_options(attributes: &[Attribute]) -> syn::Result<FieldOptions> {
    let mut name: Option<LitStr> = None;
    let mut default: Option<LitStr> = None;
    let mut found = false;
    for attribute in attributes {
        if !attribute.path().is_ident("property") {
            continue;
        }
        if found {
            return Err(syn::Error::new_spanned(
                attribute,
                "a field may only have one `#[property(...)]` attribute",
            ));
        }
        found = true;
        let Meta::List(list) = &attribute.meta else {
            return Err(syn::Error::new_spanned(
                attribute,
                "field options use the form #[property(name = \"key\", default = \"value\")]",
            ));
        };
        if list.tokens.is_empty() {
            continue;
        }
        let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
        for entry in parser.parse2(list.tokens.clone())? {
            let Meta::NameValue(name_value) = &entry else {
                return Err(syn::Error::new_spanned(
                    entry,
                    "field options must be string-valued name-value pairs",
                ));
            };
            let value = match &name_value.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(value),
                    ..
                }) => value.clone(),
                other => {
                    return Err(syn::Error::new_spanned(
                        other,
                        "field option values must be string literals",
                    ))
                }
            };
            if name_value.path.is_ident("name") {
                if name.is_some() {
                    return Err(syn::Error::new_spanned(&entry, "duplicate `name` option"));
                }
                let trimmed = value.value().trim().to_owned();
                if trimmed.is_empty() {
                    return Err(syn::Error::new_spanned(
                        &value,
                        "the property segment must not be empty",
                    ));
                }
                if trimmed.contains('.') {
                    return Err(syn::Error::new_spanned(
                        &value,
                        "a `name` override must be a single property segment; nest structs instead",
                    ));
                }
                name = Some(LitStr::new(&trimmed, value.span()));
            } else if name_value.path.is_ident("default") {
                if default.is_some() {
                    return Err(syn::Error::new_spanned(
                        &entry,
                        "duplicate `default` option",
                    ));
                }
                default = Some(value);
            } else {
                return Err(syn::Error::new_spanned(
                    &entry,
                    "unknown field option; the supported options are `name` and `default`",
                ));
            }
        }
    }
    Ok(FieldOptions {
        segment: name.map(|name| name.value()),
        default,
    })
}
