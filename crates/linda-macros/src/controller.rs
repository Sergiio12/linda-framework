mod implementation;
mod path;
mod structure;

use proc_macro::TokenStream;
use syn::{parse_macro_input, Item, LitStr};

pub(super) fn validate_optional_path(attributes: TokenStream, item: TokenStream) -> TokenStream {
    path::validate_optional_path(attributes, item)
}

pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let path = if attributes.is_empty() {
        LitStr::new("", proc_macro2::Span::call_site())
    } else {
        parse_macro_input!(attributes as LitStr)
    };
    let item = parse_macro_input!(item as Item);
    match item {
        Item::Struct(item) => structure::expand(path, item),
        Item::Impl(item) => implementation::expand(path, item),
        other => syn::Error::new_spanned(
            other,
            "`rest_controller` must be applied to a struct or inherent impl block",
        )
        .to_compile_error()
        .into(),
    }
}
