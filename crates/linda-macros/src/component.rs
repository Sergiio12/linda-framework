use crate::shared::{combine_errors, inject_value, injected_arc_type, take_inject_attribute};
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Fields, ItemStruct};

pub(super) fn expand(item: TokenStream) -> TokenStream {
    let mut item = parse_macro_input!(item as ItemStruct);
    let struct_name = item.ident.clone();
    let generics = item.generics.clone();
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    let mut arguments = Vec::new();
    let mut values = Vec::new();
    let mut errors = Vec::new();

    match &mut item.fields {
        Fields::Named(fields) => {
            for field in &mut fields.named {
                let Some(field_name) = field.ident.clone() else {
                    errors.push(syn::Error::new_spanned(
                        &field.ty,
                        "expected named struct field identifier",
                    ));
                    continue;
                };
                match take_inject_attribute(&mut field.attrs) {
                    Ok(Some(options)) => match injected_arc_type(&field.ty) {
                        Some((inner, kind)) => match inject_value(inner, &options, kind) {
                            Ok(value) => values.push(quote!(#field_name: #value)),
                            Err(error) => errors.push(error),
                        },
                        None => errors.push(syn::Error::new_spanned(
                            &field.ty,
                            "injected component fields must have type Arc<T>, Option<Arc<T>>, or Vec<Arc<T>>",
                        )),
                    },
                    Ok(None) => {
                        let field_type = field.ty.clone();
                        arguments.push(quote!(#field_name: #field_type));
                        values.push(quote!(#field_name));
                    }
                    Err(error) => errors.push(error),
                }
            }
            if !errors.is_empty() {
                return combine_errors(errors);
            }
            let expansion = quote! {
                #item
                impl #impl_generics #struct_name #type_generics #where_clause {
                    /// Builds this component by resolving its `#[inject]` fields.
                    #[allow(unused_variables)]
                    pub fn from_context(
                        context: &::linda::core::ApplicationContext,
                        #(#arguments),*
                    ) -> Result<Self, ::linda::core::ContextError> {
                        Ok(Self { #(#values),* })
                    }
                }
            };
            expansion.into()
        }
        Fields::Unnamed(fields) => {
            for (index, field) in fields.unnamed.iter_mut().enumerate() {
                let argument_name = format_ident!("field_{index}");
                match take_inject_attribute(&mut field.attrs) {
                    Ok(Some(options)) => match injected_arc_type(&field.ty) {
                        Some((inner, kind)) => match inject_value(inner, &options, kind) {
                            Ok(value) => values.push(value),
                            Err(error) => errors.push(error),
                        },
                        None => errors.push(syn::Error::new_spanned(
                            &field.ty,
                            "injected component fields must have type Arc<T>, Option<Arc<T>>, or Vec<Arc<T>>",
                        )),
                    },
                    Ok(None) => {
                        let field_type = field.ty.clone();
                        arguments.push(quote!(#argument_name: #field_type));
                        values.push(quote!(#argument_name));
                    }
                    Err(error) => errors.push(error),
                }
            }
            if !errors.is_empty() {
                return combine_errors(errors);
            }
            let expansion = quote! {
                #item
                impl #impl_generics #struct_name #type_generics #where_clause {
                    /// Builds this component by resolving its `#[inject]` fields.
                    #[allow(unused_variables)]
                    pub fn from_context(
                        context: &::linda::core::ApplicationContext,
                        #(#arguments),*
                    ) -> Result<Self, ::linda::core::ContextError> {
                        Ok(Self( #(#values),* ))
                    }
                }
            };
            expansion.into()
        }
        Fields::Unit => {
            let expansion = quote! {
                #item
                impl #impl_generics #struct_name #type_generics #where_clause {
                    /// Builds this stateless component from an application context.
                    #[allow(unused_variables)]
                    pub fn from_context(
                        _context: &::linda::core::ApplicationContext,
                    ) -> Result<Self, ::linda::core::ContextError> {
                        Ok(Self)
                    }
                }
            };
            expansion.into()
        }
    }
}
