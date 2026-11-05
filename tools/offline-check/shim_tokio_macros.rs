//! `#[tokio::main]` for the offline facade: a poll-once stand-in.
//!
//! The real macro builds a Tokio runtime and `block_on`s the body. The
//! harness has no runtime (the `tokio` stand-in is deliberately inert), so
//! this double type-checks the body and **polls the future once** with a
//! never-waking waker: a body that is ready on the first poll — one with no
//! pending awaits, like the macro contract runner — runs to completion, and
//! one that would suspend is dropped unfinished instead of hanging. What
//! `#[linda_application]` injects is `#[::linda::tokio::main(crate =
//! "linda::tokio")]`; when the path resolves to this file, the expansion
//! contract (an async `main` that compiles and starts behind the attribute)
//! still holds, and the real Tokio pairing stays covered by the workspace
//! build in CI.
//!
//! Only the `main` shape matters here: attribute macros with other names, or
//! a non-async `main`, pass through untouched. The expansion emits the
//! preserved body as `pub async fn __linda_main_body` next to the `pub fn
//! main()` that polls it once — the first is what a harness test polls to
//! assert on the outcome (see `generated_main_tests.rs`), the second is the
//! path a real binary takes.

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, ItemFn};

#[proc_macro_attribute]
pub fn main(_attributes: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    if function.sig.ident != "main" || function.sig.asyncness.is_none() {
        return quote!(#function).into();
    }
    let body = &function.block;
    let output = &function.sig.output;
    let wrapped = format_ident!("__linda_main_body");
    quote! {
        // The body, preserved and callable: a test polls this directly and
        // asserts on the outcome instead of guessing from exit codes.
        #[allow(unused)]
        pub async fn #wrapped() #output #body

        // The binary path, the same shape a real runtime macro leaves: run
        // the body once. One poll on a waker that never wakes — ready bodies
        // (no pending awaits) run to completion, suspended ones are dropped,
        // and the contract under test — the expansion compiling and starting
        // — holds either way.
        #[allow(unused)]
        pub fn main() {
            #[allow(unused)]
            use ::std::future::Future as _;
            struct __LindaNeverWakes;
            impl ::std::task::Wake for __LindaNeverWakes {
                fn wake(self: ::std::sync::Arc<Self>) {}
            }
            let mut future = ::std::boxed::Box::pin(#wrapped());
            let waker: ::std::task::Waker =
                ::std::sync::Arc::new(__LindaNeverWakes).into();
            let mut context =
                ::std::task::Context::from_waker(&waker);
            let _ = future.as_mut().poll(&mut context);
        }
    }
    .into()
}
