use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Expr, ExprLit, GenericArgument, Lit, LitStr, Meta, PathArguments, Token, Type,
};

pub(super) struct InjectOptions {
    pub(super) name: Option<LitStr>,
}

#[derive(Clone, Copy)]
pub(super) enum InjectionKind {
    Required,
    Optional,
    All,
}

pub(super) fn take_inject_attribute(
    attributes: &mut Vec<Attribute>,
) -> syn::Result<Option<InjectOptions>> {
    let mut inject_attributes = Vec::new();
    attributes.retain(|attribute| {
        if attribute.path().is_ident("inject") {
            inject_attributes.push(attribute.clone());
            false
        } else {
            true
        }
    });

    match inject_attributes.as_slice() {
        [] => Ok(None),
        [attribute] => parse_inject_attribute(attribute).map(Some),
        [_, duplicate, ..] => Err(syn::Error::new_spanned(
            duplicate,
            "a field may only have one #[inject] attribute",
        )),
    }
}

fn parse_inject_attribute(attribute: &Attribute) -> syn::Result<InjectOptions> {
    let mut options = InjectOptions { name: None };
    let Meta::List(list) = &attribute.meta else {
        return match &attribute.meta {
            Meta::Path(_) => Ok(options),
            _ => Err(syn::Error::new_spanned(
                attribute,
                "inject options use the form #[inject(name = \"bean_name\")]",
            )),
        };
    };
    if list.tokens.is_empty() {
        return Ok(options);
    }

    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    for entry in parser.parse2(list.tokens.clone())? {
        let Meta::NameValue(name_value) = &entry else {
            return Err(syn::Error::new_spanned(
                entry,
                "inject options must be string-valued name-value pairs",
            ));
        };
        if !name_value.path.is_ident("name") {
            return Err(syn::Error::new_spanned(
                &entry,
                "unknown inject option; the supported option is `name`",
            ));
        }
        if options.name.is_some() {
            return Err(syn::Error::new_spanned(
                &entry,
                "duplicate inject `name` option",
            ));
        }
        let Expr::Lit(ExprLit {
            lit: Lit::Str(name),
            ..
        }) = &name_value.value
        else {
            return Err(syn::Error::new_spanned(
                &name_value.value,
                "the injected bean name must be a string literal",
            ));
        };
        if name.value().trim().is_empty() {
            return Err(syn::Error::new_spanned(
                name,
                "bean names must not be empty",
            ));
        }
        options.name = Some(name.clone());
    }

    Ok(options)
}

pub(super) fn inject_value(
    inner: &Type,
    options: &InjectOptions,
    kind: InjectionKind,
) -> syn::Result<TokenStream2> {
    match (&options.name, kind) {
        (Some(name), InjectionKind::Required) => {
            Ok(quote!(context.get_named::<#inner>(#name)?))
        }
        (Some(name), InjectionKind::Optional) => {
            Ok(quote!(context.get_optional_named::<#inner>(#name)))
        }
        (Some(name), InjectionKind::All) => Err(syn::Error::new_spanned(
            name,
            "`name` cannot be used with Vec<Arc<T>> injection; use `#[inject]` to collect all beans",
        )),
        (None, InjectionKind::Required) => Ok(quote!(context.get::<#inner>()?)),
        (None, InjectionKind::Optional) => Ok(quote!(context.get_optional::<#inner>())),
        (None, InjectionKind::All) => Ok(quote!(context.get_all::<#inner>())),
    }
}

pub(super) fn injected_arc_type(ty: &Type) -> Option<(&Type, InjectionKind)> {
    let Type::Path(type_path) = ty else {
        return None;
    };
    let segment = type_path.path.segments.last()?;
    if segment.ident == "Arc" {
        return generic_type_argument(&segment.arguments)
            .map(|inner| (inner, InjectionKind::Required));
    }
    let kind = if segment.ident == "Option" {
        InjectionKind::Optional
    } else if segment.ident == "Vec" {
        InjectionKind::All
    } else {
        return None;
    };
    let wrapped_inner = generic_type_argument(&segment.arguments)?;
    let Type::Path(wrapped_path) = wrapped_inner else {
        return None;
    };
    let arc_segment = wrapped_path.path.segments.last()?;
    if arc_segment.ident != "Arc" {
        return None;
    }
    generic_type_argument(&arc_segment.arguments).map(|inner| (inner, kind))
}

fn generic_type_argument(arguments: &PathArguments) -> Option<&Type> {
    let PathArguments::AngleBracketed(arguments) = arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    })
}

pub(super) fn combine_errors(errors: Vec<syn::Error>) -> TokenStream {
    let errors = errors
        .into_iter()
        .map(|error| error.to_compile_error())
        .collect::<Vec<_>>();
    quote!(#(#errors)*).into()
}
