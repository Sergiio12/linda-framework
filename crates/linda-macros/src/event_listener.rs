use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, FnArg, ItemFn, Pat, ReturnType, Type};

/// Expands `#[event_listener]` on a free function.
///
/// The annotated function must take exactly one parameter, a shared reference to
/// the event type it reacts to. The macro keeps the function and adds a
/// `register_<name>` companion that subscribes it to an application context:
///
/// ```ignore
/// #[event_listener]
/// fn on_pet_created(event: &PetCreated) {
///     println!("created {}", event.name);
/// }
///
/// let _subscription = register_on_pet_created(&context);
/// ```
pub(super) fn expand(_attributes: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    let name = &function.sig.ident;
    let registrar = format_ident!("register_{}", name);

    if function.sig.asyncness.is_some() {
        return syn::Error::new_spanned(
            &function.sig,
            "event listeners must be synchronous; spawn a task or use a queue for async work",
        )
        .to_compile_error()
        .into();
    }
    if !function.sig.generics.params.is_empty() {
        return syn::Error::new_spanned(
            &function.sig.generics,
            "event listeners cannot be generic: the event type must be concrete",
        )
        .to_compile_error()
        .into();
    }
    if let ReturnType::Type(_, ty) = &function.sig.output {
        return syn::Error::new_spanned(
            ty,
            "event listeners return nothing so a publish cannot fail halfway",
        )
        .to_compile_error()
        .into();
    }

    let mut inputs = function.sig.inputs.iter();
    let (Some(argument), None) = (inputs.next(), inputs.next()) else {
        return syn::Error::new_spanned(
            &function.sig.inputs,
            "event listeners take exactly one parameter, the event",
        )
        .to_compile_error()
        .into();
    };
    let FnArg::Typed(argument) = argument else {
        return syn::Error::new_spanned(
            argument,
            "event listeners are free functions: there is no `self` to receive the event",
        )
        .to_compile_error()
        .into();
    };
    let Pat::Ident(event_name) = argument.pat.as_ref() else {
        return syn::Error::new_spanned(
            &argument.pat,
            "bind the event to a simple identifier, e.g. `event: &PetCreated`",
        )
        .to_compile_error()
        .into();
    };
    if event_name.by_ref.is_some() {
        return syn::Error::new_spanned(
            &argument.pat,
            "the event already arrives as a reference; drop the `ref` keyword",
        )
        .to_compile_error()
        .into();
    }
    let event_name = &event_name.ident;
    let Type::Reference(reference) = argument.ty.as_ref() else {
        return syn::Error::new_spanned(
            &argument.ty,
            "the event parameter must be a reference, e.g. `event: &PetCreated`",
        )
        .to_compile_error()
        .into();
    };
    if reference.mutability.is_some() {
        return syn::Error::new_spanned(
            reference,
            "events are published by shared reference; `&mut` is not supported",
        )
        .to_compile_error()
        .into();
    }
    let event_type = reference.elem.as_ref();

    let documentation = format!(
        "Subscribes `{name}` to `{event_type}` events.\n\n\
         The returned subscription keeps the listener registered; drop it to stop \
         delivering events.",
        event_type = quote!(#event_type),
    );
    let visibility = &function.vis;
    let allow_dead_code = quote!(#[allow(dead_code)]);

    quote! {
        #allow_dead_code
        #function

        #[doc = #documentation]
        #[allow(dead_code)]
        #visibility fn #registrar(
            context: &::linda::core::ApplicationContext,
        ) -> ::linda::core::EventSubscription {
            context.on_event::<#event_type>(|#event_name| {
                #name(#event_name)
            })
        }
    }
    .into()
}
