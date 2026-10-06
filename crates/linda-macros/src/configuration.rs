use crate::shared::combine_errors;
use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use std::collections::HashSet;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, Expr, ExprLit, FnArg, ImplItem, ImplItemFn, ItemImpl, Lit, Meta,
    ReturnType, Token, Type,
};

struct BeanOptions {
    name: String,
    dependencies: Vec<String>,
}

struct FactoryCall {
    takes_context: bool,
    uses_mutable_receiver: bool,
}

pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    if !attributes.is_empty() {
        return syn::Error::new(
            Span::call_site(),
            "#[configuration] does not accept arguments",
        )
        .to_compile_error()
        .into();
    }

    let mut implementation = parse_macro_input!(item as ItemImpl);
    if implementation.trait_.is_some() {
        return syn::Error::new_spanned(
            &implementation,
            "#[configuration] must be applied to an inherent impl block",
        )
        .to_compile_error()
        .into();
    }

    let mut errors = Vec::new();
    let mut registrations = Vec::new();
    let mut registered_names = HashSet::new();
    let mut is_async = false;
    let mut needs_mutable_receiver = false;

    for implementation_item in &mut implementation.items {
        let ImplItem::Fn(method) = implementation_item else {
            continue;
        };

        if method.sig.ident == "register_beans" {
            errors.push(syn::Error::new_spanned(
                &method.sig.ident,
                "#[configuration] generates `register_beans`; choose a different method name",
            ));
        }

        let bean_attribute_positions = method
            .attrs
            .iter()
            .enumerate()
            .filter_map(|(index, attribute)| is_bean_attribute(attribute).then_some(index))
            .collect::<Vec<_>>();
        if bean_attribute_positions.is_empty() {
            continue;
        }
        if bean_attribute_positions.len() > 1 {
            errors.push(syn::Error::new_spanned(
                method,
                "a bean factory may only have one #[bean] attribute",
            ));
            continue;
        }

        let bean_attribute = method.attrs.remove(bean_attribute_positions[0]);
        let options = match parse_bean_options(&bean_attribute, &method.sig.ident.to_string()) {
            Ok(options) => options,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let bean_name = options.name;
        if !registered_names.insert(bean_name.clone()) {
            errors.push(syn::Error::new_spanned(
                &method.sig.ident,
                format!("duplicate bean name `{bean_name}` in this configuration"),
            ));
            continue;
        }

        let factory_call = match validate_factory(method) {
            Ok(factory_call) => factory_call,
            Err(mut factory_errors) => {
                errors.append(&mut factory_errors);
                continue;
            }
        };
        needs_mutable_receiver |= factory_call.uses_mutable_receiver;
        is_async |= method.sig.asyncness.is_some();

        let method_name = &method.sig.ident;
        let has_receiver = method
            .sig
            .inputs
            .iter()
            .any(|argument| matches!(argument, FnArg::Receiver(_)));
        let call = match (has_receiver, factory_call.takes_context) {
            (true, true) => quote!(self.#method_name(context)),
            (true, false) => quote!(self.#method_name()),
            (false, true) => quote!(Self::#method_name(context)),
            (false, false) => quote!(Self::#method_name()),
        };
        let await_call = method.sig.asyncness.is_some().then_some(quote!(.await));
        let try_call = returns_result(&method.sig.output).then_some(quote!(?));
        let bean_name = syn::LitStr::new(&bean_name, method.sig.ident.span());
        let registration = if options.dependencies.is_empty() {
            quote! {
                context.register_named(#bean_name, #call #await_call #try_call)?;
            }
        } else {
            let dependencies = options
                .dependencies
                .iter()
                .map(|dependency| syn::LitStr::new(dependency, method.sig.ident.span()));
            quote! {
                context.register_with_dependencies(
                    #bean_name,
                    #call #await_call #try_call,
                    [#(#dependencies),*],
                )?;
            }
        };
        let cfg_attributes = method
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("cfg"))
            .collect::<Vec<_>>();
        registrations.push(quote! {
            #(#cfg_attributes)*
            {
                #registration
            }
        });
    }

    if !errors.is_empty() {
        return combine_errors(errors);
    }

    let receiver = if needs_mutable_receiver {
        quote!(&mut self)
    } else {
        quote!(&self)
    };
    let asyncness = is_async.then_some(quote!(async));
    let implementation_cfg_attributes = implementation
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("cfg"))
        .collect::<Vec<_>>();
    let self_type = &implementation.self_ty;
    let (impl_generics, _, where_clause) = implementation.generics.split_for_impl();
    let expansion = quote! {
        #implementation

        #(#implementation_cfg_attributes)*
        impl #impl_generics #self_type #where_clause {
            /// Registers every `#[bean]` factory declared in this configuration.
            pub #asyncness fn register_beans(
                #receiver,
                context: &::linda::core::ApplicationContext,
            ) -> ::std::result::Result<
                (),
                ::std::boxed::Box<dyn ::std::error::Error + Send + Sync>,
            > {
                #(#registrations)*
                Ok(())
            }
        }
    };
    expansion.into()
}

fn is_bean_attribute(attribute: &Attribute) -> bool {
    attribute
        .path()
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "bean")
}

fn parse_bean_options(attribute: &Attribute, default_name: &str) -> syn::Result<BeanOptions> {
    let mut options = BeanOptions {
        name: default_name.to_owned(),
        dependencies: Vec::new(),
    };
    let Meta::List(list) = &attribute.meta else {
        return match &attribute.meta {
            Meta::Path(_) => Ok(options),
            _ => Err(syn::Error::new_spanned(
                attribute,
                "bean options use the form #[bean(name = \"...\", depends_on = \"...\")]",
            )),
        };
    };
    if list.tokens.is_empty() {
        return Ok(options);
    }

    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let entries = parser.parse2(list.tokens.clone())?;
    let mut has_name = false;
    let mut has_dependencies = false;

    for entry in entries {
        let Meta::NameValue(name_value) = &entry else {
            return Err(syn::Error::new_spanned(
                entry,
                "bean options must be string-valued name-value pairs",
            ));
        };
        let option_name = name_value
            .path
            .get_ident()
            .map(ToString::to_string)
            .unwrap_or_default();
        let value = string_literal(&name_value.value).ok_or_else(|| {
            syn::Error::new_spanned(
                &name_value.value,
                "bean option values must be string literals",
            )
        })?;

        match option_name.as_str() {
            "name" => {
                if has_name {
                    return Err(syn::Error::new_spanned(
                        &entry,
                        "duplicate bean `name` option",
                    ));
                }
                if value.value().trim().is_empty() {
                    return Err(syn::Error::new_spanned(
                        value,
                        "bean names must not be empty",
                    ));
                }
                options.name = value.value();
                has_name = true;
            }
            "depends_on" => {
                if has_dependencies {
                    return Err(syn::Error::new_spanned(
                        &entry,
                        "duplicate bean `depends_on` option",
                    ));
                }
                options.dependencies = parse_dependencies(&value)?;
                has_dependencies = true;
            }
            _ => {
                return Err(syn::Error::new_spanned(
                    &entry,
                    "unknown bean option; supported options are `name` and `depends_on`",
                ));
            }
        }
    }

    Ok(options)
}

fn string_literal(expression: &Expr) -> Option<&syn::LitStr> {
    let Expr::Lit(ExprLit {
        lit: Lit::Str(value),
        ..
    }) = expression
    else {
        return None;
    };
    Some(value)
}

fn parse_dependencies(value: &syn::LitStr) -> syn::Result<Vec<String>> {
    let content = value.value();
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }

    let mut dependencies = Vec::new();
    let mut unique_dependencies = HashSet::new();
    for dependency in content.split(',').map(str::trim) {
        if dependency.is_empty() {
            return Err(syn::Error::new_spanned(
                value,
                "bean dependencies must be non-empty names separated by commas",
            ));
        }
        if !unique_dependencies.insert(dependency.to_owned()) {
            return Err(syn::Error::new_spanned(
                value,
                format!("duplicate bean dependency `{dependency}`"),
            ));
        }
        dependencies.push(dependency.to_owned());
    }
    Ok(dependencies)
}

fn validate_factory(method: &ImplItemFn) -> Result<FactoryCall, Vec<syn::Error>> {
    let mut errors = Vec::new();
    if !method.sig.generics.params.is_empty() {
        errors.push(syn::Error::new_spanned(
            &method.sig.generics,
            "generic bean factory methods are not supported",
        ));
    }
    if method.sig.variadic.is_some() {
        errors.push(syn::Error::new_spanned(
            &method.sig,
            "variadic bean factory methods are not supported",
        ));
    }
    if method.sig.unsafety.is_some() {
        errors.push(syn::Error::new_spanned(
            &method.sig,
            "unsafe bean factory methods are not supported",
        ));
    }
    if matches!(&method.sig.output, ReturnType::Default) {
        errors.push(syn::Error::new_spanned(
            &method.sig,
            "bean factory methods must return a value",
        ));
    }

    let mut takes_context = false;
    let mut uses_mutable_receiver = false;
    for argument in &method.sig.inputs {
        match argument {
            FnArg::Receiver(receiver) => {
                if receiver.reference.is_none() {
                    errors.push(syn::Error::new_spanned(
                        receiver,
                        "bean factory receivers must be `&self` or `&mut self`",
                    ));
                }
                uses_mutable_receiver |= receiver.mutability.is_some();
            }
            FnArg::Typed(argument) => {
                if takes_context || !is_application_context_reference(&argument.ty) {
                    errors.push(syn::Error::new_spanned(
                        argument,
                        "bean factories may accept at most one `&ApplicationContext` argument",
                    ));
                } else {
                    takes_context = true;
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(FactoryCall {
            takes_context,
            uses_mutable_receiver,
        })
    } else {
        Err(errors)
    }
}

fn is_application_context_reference(ty: &Type) -> bool {
    let Type::Reference(reference) = ty else {
        return false;
    };
    if reference.mutability.is_some() {
        return false;
    }
    let Type::Path(type_path) = reference.elem.as_ref() else {
        return false;
    };
    type_path
        .path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "ApplicationContext")
}

fn returns_result(output: &ReturnType) -> bool {
    let ReturnType::Type(_, ty) = output else {
        return false;
    };
    let Type::Path(type_path) = ty.as_ref() else {
        return false;
    };
    type_path
        .path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "Result")
}
