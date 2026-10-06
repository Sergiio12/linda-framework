use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Expr, ExprLit, FnArg, ImplItemFn, Lit, Meta, Pat, ReturnType, Token, Type,
};

struct TransactionalOptions {
    transaction: syn::Ident,
}

pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let options = match parse_options(attributes) {
        Ok(options) => options,
        Err(error) => return error.to_compile_error().into(),
    };
    let mut method = parse_macro_input!(item as ImplItemFn);
    let mut errors = Vec::new();

    if method.sig.asyncness.is_none() {
        errors.push(syn::Error::new_spanned(
            &method.sig,
            "#[transactional] requires an async method",
        ));
    }
    if !returns_result(&method.sig.output) {
        errors.push(syn::Error::new_spanned(
            &method.sig.output,
            "#[transactional] methods must return Result<T, E>",
        ));
    }

    let mut database_parameters = Vec::new();
    for argument in &method.sig.inputs {
        let FnArg::Typed(argument) = argument else {
            continue;
        };
        if !is_sqlite_database_type(&argument.ty) {
            continue;
        }
        let Type::Reference(reference) = argument.ty.as_ref() else {
            errors.push(syn::Error::new_spanned(
                &argument.ty,
                "transactional database parameters must be `&SqliteDatabase`",
            ));
            continue;
        };
        if reference.mutability.is_some() {
            errors.push(syn::Error::new_spanned(
                &argument.ty,
                "transactional database parameters must be immutable references",
            ));
            continue;
        }
        let Pat::Ident(pattern) = argument.pat.as_ref() else {
            errors.push(syn::Error::new_spanned(
                &argument.pat,
                "the `&SqliteDatabase` parameter must use a simple identifier",
            ));
            continue;
        };
        if pattern.by_ref.is_some() || pattern.subpat.is_some() {
            errors.push(syn::Error::new_spanned(
                &argument.pat,
                "the `&SqliteDatabase` parameter must use a simple identifier",
            ));
            continue;
        }
        database_parameters.push(pattern.ident.clone());
    }

    let database = match database_parameters.as_slice() {
        [database] => Some(database),
        [] => {
            errors.push(syn::Error::new_spanned(
                &method.sig,
                "#[transactional] requires exactly one `&SqliteDatabase` parameter",
            ));
            None
        }
        _ => {
            errors.push(syn::Error::new_spanned(
                &method.sig,
                "#[transactional] accepts exactly one `&SqliteDatabase` parameter",
            ));
            None
        }
    };

    if !errors.is_empty() {
        return crate::shared::combine_errors(errors);
    }
    let Some(database) = database else {
        return syn::Error::new_spanned(
            &method.sig,
            "#[transactional] requires exactly one `&SqliteDatabase` parameter",
        )
        .to_compile_error()
        .into();
    };
    let transaction = options.transaction;
    let result = format_ident!("__linda_transaction_result", span = Span::mixed_site());
    let body = &method.block;
    let wrapped_body = quote!({
        let mut #transaction = #database.begin().await?;
        let #result = async #body.await;
        match #result {
            Ok(value) => {
                #transaction
                    .commit()
                    .await
                    .map_err(::linda::data::SqlxError::from)?;
                Ok(value)
            }
            Err(error) => {
                #transaction
                    .rollback()
                    .await
                    .map_err(::linda::data::SqlxError::from)?;
                Err(error)
            }
        }
    });
    method.block = match syn::parse2(wrapped_body) {
        Ok(block) => block,
        Err(error) => return error.to_compile_error().into(),
    };

    quote!(#method).into()
}

fn parse_options(attributes: TokenStream) -> syn::Result<TransactionalOptions> {
    let mut transaction = syn::Ident::new("transaction", Span::call_site());
    if attributes.is_empty() {
        return Ok(TransactionalOptions { transaction });
    }

    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let entries = parser.parse2(TokenStream2::from(attributes))?;
    let mut has_transaction = false;
    for entry in entries {
        let Meta::NameValue(name_value) = &entry else {
            return Err(syn::Error::new_spanned(
                entry,
                "transactional options use the form #[transactional(transaction = \"tx\")]",
            ));
        };
        if !name_value.path.is_ident("transaction") {
            return Err(syn::Error::new_spanned(
                &entry,
                "unknown transactional option; the supported option is `transaction`",
            ));
        }
        if has_transaction {
            return Err(syn::Error::new_spanned(
                &entry,
                "duplicate transactional `transaction` option",
            ));
        }
        let Expr::Lit(ExprLit {
            lit: Lit::Str(literal),
            ..
        }) = &name_value.value
        else {
            return Err(syn::Error::new_spanned(
                &name_value.value,
                "the transaction variable name must be a string literal",
            ));
        };
        transaction = syn::parse_str(&literal.value()).map_err(|_| {
            syn::Error::new_spanned(
                literal,
                "the transaction variable name must be a valid Rust identifier",
            )
        })?;
        has_transaction = true;
    }

    Ok(TransactionalOptions { transaction })
}

fn is_sqlite_database_type(ty: &Type) -> bool {
    let ty = match ty {
        Type::Reference(reference) => reference.elem.as_ref(),
        ty => ty,
    };
    let Type::Path(type_path) = ty else {
        return false;
    };
    type_path
        .path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "SqliteDatabase")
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
