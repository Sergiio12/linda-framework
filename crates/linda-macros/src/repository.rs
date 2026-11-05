use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields, Member};

pub(super) fn expand(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let mut generics = input.generics;

    let (id_type, member) = match input.data {
        Data::Struct(data) => match data.fields {
            Fields::Named(fields) => {
                let marked: Vec<_> = fields
                    .named
                    .iter()
                    .filter(|field| {
                        field
                            .attrs
                            .iter()
                            .any(|attribute| attribute.path().is_ident("id"))
                    })
                    .collect();
                if marked.len() > 1 {
                    return syn::Error::new_spanned(
                        name,
                        "a repository entity may have only one `#[id]` field",
                    )
                    .to_compile_error()
                    .into();
                }
                let field = marked.first().copied().or_else(|| {
                    fields
                        .named
                        .iter()
                        .find(|field| field.ident.as_ref().is_some_and(|ident| ident == "id"))
                });
                let Some(field) = field else {
                    return syn::Error::new_spanned(
                        name,
                        "expected a field named `id` or one field marked `#[id]`",
                    )
                    .to_compile_error()
                    .into();
                };
                let Some(ident) = field.ident.as_ref() else {
                    return syn::Error::new_spanned(
                        &field.ty,
                        "expected named struct field identifier",
                    )
                    .to_compile_error()
                    .into();
                };
                (field.ty.clone(), Member::Named(ident.clone()))
            }
            Fields::Unnamed(fields) => {
                let marked: Vec<_> = fields
                    .unnamed
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| {
                        field
                            .attrs
                            .iter()
                            .any(|attribute| attribute.path().is_ident("id"))
                    })
                    .collect();
                if marked.len() > 1 {
                    return syn::Error::new_spanned(
                        name,
                        "a repository entity may have only one `#[id]` field",
                    )
                    .to_compile_error()
                    .into();
                }
                let selected = marked
                    .first()
                    .copied()
                    .or_else(|| fields.unnamed.iter().next().map(|field| (0, field)));
                let Some((index, field)) = selected else {
                    return syn::Error::new_spanned(
                        name,
                        "tuple structs deriving `Repository` need at least one field",
                    )
                    .to_compile_error()
                    .into();
                };
                (field.ty.clone(), Member::Unnamed(syn::Index::from(index)))
            }
            Fields::Unit => {
                return syn::Error::new_spanned(
                    name,
                    "unit structs cannot derive `Repository`; add an `id` field",
                )
                .to_compile_error()
                .into();
            }
        },
        _other => {
            return syn::Error::new(
                proc_macro2::Span::call_site(),
                "`Repository` can only be derived for structs",
            )
            .to_compile_error()
            .into();
        }
    };

    generics
        .make_where_clause()
        .predicates
        .push(syn::parse_quote!(#id_type: ::core::clone::Clone));
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();

    quote! {
        impl #impl_generics ::linda::data::Entity<#id_type> for #name #type_generics #where_clause {
            fn id(&self) -> #id_type {
                self.#member.clone()
            }
        }
    }
    .into()
}
