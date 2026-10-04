use crate::shared::{arc_inner_type, combine_errors, take_inject_attribute};
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Fields, FnArg, ImplItem, Item, ItemImpl, ItemStruct, LitStr};

pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let path = if attributes.is_empty() {
        LitStr::new("", proc_macro2::Span::call_site())
    } else {
        parse_macro_input!(attributes as LitStr)
    };
    let item = parse_macro_input!(item as Item);
    match item {
        Item::Struct(item) => expand_rest_controller_struct(path, item),
        Item::Impl(item) => expand_rest_controller_impl(path, item),
        other => syn::Error::new_spanned(
            other,
            "`rest_controller` must be applied to a struct or inherent impl block",
        )
        .to_compile_error()
        .into(),
    }
}

fn expand_rest_controller_struct(path: LitStr, mut item: ItemStruct) -> TokenStream {
    let struct_name = item.ident.clone();
    let (impl_generics, type_generics, where_clause) = item.generics.split_for_impl();
    let mut arguments = Vec::new();
    let mut values = Vec::new();
    let mut errors = Vec::new();

    match &mut item.fields {
        Fields::Named(fields) => {
            for field in &mut fields.named {
                let field_name = field.ident.clone().expect("named field has an identifier");
                if take_inject_attribute(&mut field.attrs) {
                    match arc_inner_type(&field.ty) {
                        Some(inner) => values.push(quote! {
                            #field_name: context.get::<#inner>()?
                        }),
                        None => errors.push(syn::Error::new_spanned(
                            &field.ty,
                            "injected controller fields must have type Arc<T>",
                        )),
                    }
                } else {
                    let field_type = field.ty.clone();
                    arguments.push(quote!(#field_name: #field_type));
                    values.push(quote!(#field_name));
                }
            }
            if !errors.is_empty() {
                return combine_errors(errors);
            }
            quote! {
                #item
                impl #impl_generics #struct_name #type_generics #where_clause {
                    /// Base route declared by `#[rest_controller]`.
                    pub const LINDA_BASE_PATH: &'static str = #path;

                    /// Builds this controller by resolving its `#[inject]` fields.
                    #[allow(unused_variables)]
                    pub fn from_context(
                        context: &::linda::core::ApplicationContext,
                        #(#arguments),*
                    ) -> Result<Self, ::linda::core::ContextError> {
                        Ok(Self { #(#values),* })
                    }
                }
            }
            .into()
        }
        Fields::Unnamed(fields) => {
            for (index, field) in fields.unnamed.iter_mut().enumerate() {
                let argument_name = format_ident!("field_{index}");
                if take_inject_attribute(&mut field.attrs) {
                    match arc_inner_type(&field.ty) {
                        Some(inner) => values.push(quote!(context.get::<#inner>()?)),
                        None => errors.push(syn::Error::new_spanned(
                            &field.ty,
                            "injected controller fields must have type Arc<T>",
                        )),
                    }
                } else {
                    let field_type = field.ty.clone();
                    arguments.push(quote!(#argument_name: #field_type));
                    values.push(quote!(#argument_name));
                }
            }
            if !errors.is_empty() {
                return combine_errors(errors);
            }
            quote! {
                #item
                impl #impl_generics #struct_name #type_generics #where_clause {
                    pub const LINDA_BASE_PATH: &'static str = #path;
                    #[allow(unused_variables)]
                    pub fn from_context(
                        context: &::linda::core::ApplicationContext,
                        #(#arguments),*
                    ) -> Result<Self, ::linda::core::ContextError> {
                        Ok(Self( #(#values),* ))
                    }
                }
            }
            .into()
        }
        Fields::Unit => quote! {
            #item
            impl #impl_generics #struct_name #type_generics #where_clause {
                pub const LINDA_BASE_PATH: &'static str = #path;
                #[allow(unused_variables)]
                pub fn from_context(
                    _context: &::linda::core::ApplicationContext,
                ) -> Result<Self, ::linda::core::ContextError> {
                    Ok(Self)
                }
            }
        }
        .into(),
    }
}

fn expand_rest_controller_impl(path: LitStr, mut item: ItemImpl) -> TokenStream {
    if item.trait_.is_some() {
        return syn::Error::new_spanned(
            &item.self_ty,
            "`rest_controller` supports inherent impl blocks, not trait impls",
        )
        .to_compile_error()
        .into();
    }

    let base_path = path.value();
    let mut route_registrations = Vec::new();
    let mut route_metadata = Vec::new();
    let mut errors = Vec::new();

    for impl_item in &mut item.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };
        let mut route = None;
        let mut authorization_attribute = None;
        let mut kept_attributes = Vec::new();
        for attribute in std::mem::take(&mut method.attrs) {
            if attribute.path().is_ident("pre_authorize") {
                if authorization_attribute.is_some() {
                    errors.push(syn::Error::new_spanned(
                        attribute,
                        "a controller method may declare only one `pre_authorize` policy",
                    ));
                } else {
                    authorization_attribute = Some(attribute);
                }
                continue;
            }
            let method_kind = if attribute.path().is_ident("get") {
                Some("get")
            } else if attribute.path().is_ident("post") {
                Some("post")
            } else if attribute.path().is_ident("put") {
                Some("put")
            } else if attribute.path().is_ident("patch") {
                Some("patch")
            } else if attribute.path().is_ident("delete") {
                Some("delete")
            } else {
                None
            };
            let Some(method_kind) = method_kind else {
                kept_attributes.push(attribute);
                continue;
            };
            if route.is_some() {
                errors.push(syn::Error::new_spanned(
                    attribute,
                    "a controller method may declare only one HTTP route",
                ));
                continue;
            }
            let endpoint = match attribute.parse_args::<LitStr>() {
                Ok(endpoint) => endpoint,
                Err(_) if matches!(attribute.meta, syn::Meta::Path(_)) => LitStr::new(
                    &method.sig.ident.to_string(),
                    proc_macro2::Span::call_site(),
                ),
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
            route = Some((method_kind, endpoint));
        }

        let Some((method_kind, endpoint)) = route else {
            if let Some(attribute) = authorization_attribute {
                kept_attributes.push(attribute);
            }
            method.attrs = kept_attributes;
            continue;
        };
        method.attrs = kept_attributes;

        let required_roles = if let Some(attribute) = authorization_attribute {
            match attribute.parse_args::<LitStr>() {
                Ok(role_list) => {
                    let value = role_list.value();
                    let roles = value
                        .split(',')
                        .map(str::trim)
                        .filter(|role| !role.is_empty())
                        .map(|role| LitStr::new(role, proc_macro2::Span::call_site()))
                        .collect::<Vec<_>>();
                    if roles.is_empty() {
                        errors.push(syn::Error::new_spanned(
                            role_list,
                            "`pre_authorize` requires one or more comma-separated roles",
                        ));
                        continue;
                    }
                    Some(roles)
                }
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            }
        } else {
            None
        };
        if method.sig.asyncness.is_none() {
            errors.push(syn::Error::new_spanned(
                &method.sig,
                "controller route methods must be async",
            ));
            continue;
        }
        if !method.sig.generics.params.is_empty() {
            errors.push(syn::Error::new_spanned(
                &method.sig.generics,
                "generic controller route methods are not supported",
            ));
            continue;
        }
        let receiver = method.sig.inputs.first();
        let has_shared_receiver = matches!(
            receiver,
            Some(FnArg::Receiver(receiver))
                if receiver.reference.is_some()
                    && receiver.mutability.is_none()
                    && receiver.colon_token.is_none()
        );
        if !has_shared_receiver {
            errors.push(syn::Error::new_spanned(
                &method.sig,
                "controller route methods must have an `&self` receiver",
            ));
            continue;
        }

        let mut argument_names = Vec::new();
        let mut argument_declarations = Vec::new();
        let mut invalid_argument = false;
        for (index, input) in method.sig.inputs.iter().skip(1).enumerate() {
            let FnArg::Typed(argument) = input else {
                errors.push(syn::Error::new_spanned(
                    input,
                    "route method arguments must be typed extractors",
                ));
                invalid_argument = true;
                continue;
            };
            let argument_name = format_ident!("__linda_arg_{index}");
            let argument_type = &argument.ty;
            argument_names.push(argument_name.clone());
            argument_declarations.push(quote!(#argument_name: #argument_type));
        }
        if invalid_argument {
            continue;
        }

        let full_path = LitStr::new(
            &join_route_paths(&base_path, &endpoint.value()),
            proc_macro2::Span::call_site(),
        );
        let method_name = &method.sig.ident;
        let route_builder = match method_kind {
            "get" => quote!(::linda::web::get),
            "post" => quote!(::linda::web::post),
            "put" => quote!(::linda::web::put),
            "patch" => quote!(::linda::web::patch),
            "delete" => quote!(::linda::web::delete),
            _ => {
                errors.push(syn::Error::new_spanned(
                    &method.sig,
                    "unsupported HTTP route method",
                ));
                continue;
            }
        };
        let route_index = route_registrations.len();
        let captured_controller = format_ident!("__linda_controller_{route_index}");
        let handler_controller = format_ident!("__linda_handler_controller_{route_index}");
        route_metadata.push(quote! {
            ::linda::web::RouteDescription {
                path: #full_path.to_owned(),
                method: #method_kind.to_owned(),
            }
        });
        if let Some(required_roles) = required_roles {
            let mut handler_arguments = argument_declarations.clone();
            handler_arguments.insert(
                0,
                quote! {
                    __linda_auth: ::core::option::Option<
                        ::linda::web::extract::Extension<::linda::security::Claims>
                    >
                },
            );
            route_registrations.push(quote! {
                let #captured_controller = ::std::sync::Arc::clone(&controller);
                router = router.route(
                    #full_path,
                    #route_builder(move |#(#handler_arguments),*| {
                        let #handler_controller = ::std::sync::Arc::clone(&#captured_controller);
                        async move {
                            let Some(
                                ::linda::web::extract::Extension(__linda_claims)
                            ) = __linda_auth else {
                                return ::linda::web::response::IntoResponse::into_response(
                                    ::linda::web::StatusCode::UNAUTHORIZED
                                );
                            };
                            let __linda_required_roles = [#(#required_roles),*];
                            if !__linda_claims.roles.iter().any(|__linda_role| {
                                __linda_required_roles.contains(&__linda_role.as_str())
                            }) {
                                return ::linda::web::response::IntoResponse::into_response(
                                    ::linda::web::StatusCode::FORBIDDEN
                                );
                            }
                            let __linda_response = #handler_controller
                                .#method_name(#(#argument_names),*)
                                .await;
                            ::linda::web::response::IntoResponse::into_response(__linda_response)
                        }
                    }),
                );
            });
        } else {
            route_registrations.push(quote! {
                let #captured_controller = ::std::sync::Arc::clone(&controller);
                router = router.route(
                    #full_path,
                    #route_builder(move |#(#argument_declarations),*| {
                        let #handler_controller = ::std::sync::Arc::clone(&#captured_controller);
                        async move {
                            #handler_controller.#method_name(#(#argument_names),*).await
                        }
                    }),
                );
            });
        }
    }

    if !errors.is_empty() {
        return combine_errors(errors);
    }

    let (impl_generics, _, where_clause) = item.generics.split_for_impl();
    let self_type = &item.self_ty;
    quote! {
        #item
        impl #impl_generics #self_type #where_clause {
            /// Base route declared by `#[rest_controller]`.
            pub const LINDA_BASE_PATH: &'static str = #path;

            /// Registers all GET, POST, PUT, PATCH, and DELETE methods in this impl block.
            #[allow(unused_mut, unused_variables)]
            #[allow(dead_code)]
            pub fn linda_register_routes(
                mut router: ::linda::web::Router,
                controller: ::std::sync::Arc<Self>,
            ) -> ::linda::web::Router
            where
                Self: Send + Sync + 'static,
            {
                #(#route_registrations)*
                router
            }

            #[allow(dead_code)]
            pub fn linda_route_descriptions() -> Vec<::linda::web::RouteDescription> {
                vec![#(#route_metadata),*]
            }
        }
    }
    .into()
}

fn join_route_paths(base: &str, endpoint: &str) -> String {
    let base = base.trim_matches('/');
    let endpoint = endpoint.trim_matches('/');
    match (base.is_empty(), endpoint.is_empty()) {
        (true, true) => "/".to_owned(),
        (true, false) => format!("/{endpoint}"),
        (false, true) => format!("/{base}"),
        (false, false) => format!("/{base}/{endpoint}"),
    }
}

pub(super) fn validate_optional_path(attributes: TokenStream, item: TokenStream) -> TokenStream {
    if !attributes.is_empty() {
        let parsed = syn::parse::<LitStr>(attributes);
        if let Err(error) = parsed {
            return error.to_compile_error().into();
        }
    }
    item
}

#[cfg(test)]
mod tests {
    use super::join_route_paths;

    #[test]
    fn route_paths_are_absolute_and_normalize_boundary_slashes() {
        let cases = [
            ("api/v1/", "pets/", "/api/v1/pets"),
            ("/api/v1/", "/pets/", "/api/v1/pets"),
            ("", "", "/"),
            ("/api/v1", "", "/api/v1"),
            ("", "pets", "/pets"),
            ("/", "/", "/"),
        ];

        for (base, endpoint, expected) in cases {
            assert_eq!(join_route_paths(base, endpoint), expected);
        }
    }
}
