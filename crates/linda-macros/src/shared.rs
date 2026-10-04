use proc_macro::TokenStream;
use quote::quote;
use syn::{Attribute, GenericArgument, PathArguments, Type};

pub(super) fn take_inject_attribute(attributes: &mut Vec<Attribute>) -> bool {
    let mut found = false;
    attributes.retain(|attribute| {
        if attribute.path().is_ident("inject") {
            found = true;
            false
        } else {
            true
        }
    });
    found
}

pub(super) fn arc_inner_type(ty: &Type) -> Option<&Type> {
    let Type::Path(type_path) = ty else {
        return None;
    };
    let segment = type_path.path.segments.last()?;
    if segment.ident != "Arc" {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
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
