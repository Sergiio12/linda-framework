use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, parse_quote, Attribute, ItemFn};

pub(super) fn application(_attributes: TokenStream, item: TokenStream) -> TokenStream {
    let mut function = parse_macro_input!(item as ItemFn);
    if function.sig.ident == "main"
        && function.sig.asyncness.is_some()
        && !has_tokio_attribute(&function.attrs, "main")
    {
        function
            .attrs
            .push(parse_quote!(#[::linda::tokio::main(crate = "linda::tokio")]));
    }
    quote!(#function).into()
}

pub(super) fn tokio_test_attribute(attributes: TokenStream, item: TokenStream) -> TokenStream {
    if !attributes.is_empty() {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "test attribute takes no arguments",
        )
        .to_compile_error()
        .into();
    }
    let mut function = parse_macro_input!(item as ItemFn);
    if function.sig.asyncness.is_none() {
        return syn::Error::new_spanned(
            &function.sig,
            "Linda test attributes require an async function",
        )
        .to_compile_error()
        .into();
    }
    function
        .attrs
        .retain(|attribute| !is_plain_test_attribute(attribute));
    if !has_tokio_attribute(&function.attrs, "test") {
        function
            .attrs
            .push(parse_quote!(#[::linda::tokio::test(crate = "linda::tokio")]));
    }
    quote!(#function).into()
}

fn has_tokio_attribute(attributes: &[Attribute], name: &str) -> bool {
    attributes.iter().any(|attribute| {
        let path = attribute.path();
        path.segments
            .last()
            .is_some_and(|segment| segment.ident == name)
            && path.segments.iter().any(|segment| segment.ident == "tokio")
    })
}

fn is_plain_test_attribute(attribute: &Attribute) -> bool {
    let path = attribute.path();
    path.is_ident("test")
        || (path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "test")
            && !path.segments.iter().any(|segment| segment.ident == "tokio"))
}
