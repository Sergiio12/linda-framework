use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, Data, DeriveInput, Expr, ExprLit, Fields, GenericArgument, Lit,
    Meta, PathArguments, Token, Type,
};

#[derive(Clone, Copy)]
enum ScalarKind {
    I64,
    I32,
    U32,
    F64,
    F32,
    Bool,
    Text,
    Bytes,
}

impl ScalarKind {
    fn sql_column_kind_tokens(self) -> TokenStream2 {
        match self {
            Self::I64 | Self::I32 | Self::U32 => quote!(::linda::data::SqlColumnKind::Int64),
            Self::F64 | Self::F32 => quote!(::linda::data::SqlColumnKind::Float64),
            Self::Bool => quote!(::linda::data::SqlColumnKind::Bool),
            Self::Text => quote!(::linda::data::SqlColumnKind::Text),
            Self::Bytes => quote!(::linda::data::SqlColumnKind::Bytes),
        }
    }

    fn encode_expr(self, access: TokenStream2, optional: bool) -> TokenStream2 {
        if optional {
            let inner = self.encode_expr(quote!(__val), false);
            return quote! {
                match &#access {
                    ::core::option::Option::Some(__val) => #inner,
                    ::core::option::Option::None => ::linda::data::SqlValue::Null,
                }
            };
        }
        match self {
            Self::I64 => quote!(::linda::data::SqlValue::Int64(*(&#access))),
            Self::I32 | Self::U32 => {
                quote!(::linda::data::SqlValue::Int64(::core::convert::From::from(*(&#access))))
            }
            Self::F64 => quote!(::linda::data::SqlValue::Float64(*(&#access))),
            Self::F32 => {
                quote!(::linda::data::SqlValue::Float64(::core::convert::From::from(*(&#access))))
            }
            Self::Bool => quote!(::linda::data::SqlValue::Bool(*(&#access))),
            Self::Text => quote!(::linda::data::SqlValue::Text((&#access).clone())),
            Self::Bytes => quote!(::linda::data::SqlValue::Bytes((&#access).clone())),
        }
    }

    fn decode_expr(self, col_lit: &str, optional: bool) -> TokenStream2 {
        match (self, optional) {
            (Self::I64, false) => quote!(row.try_get_i64(#col_lit)?),
            (Self::I64, true) => quote!(row.try_get_opt_i64(#col_lit)?),
            (Self::I32, false) => quote! {
                i32::try_from(row.try_get_i64(#col_lit)?).map_err(|_| {
                    ::linda::data::RelationalDecodeError::InvalidValue {
                        column: #col_lit.to_owned(),
                        reason: "integer out of i32 range".to_owned(),
                    }
                })?
            },
            (Self::I32, true) => quote! {
                match row.try_get_opt_i64(#col_lit)? {
                    ::core::option::Option::Some(__v) => ::core::option::Option::Some(
                        i32::try_from(__v).map_err(|_| {
                            ::linda::data::RelationalDecodeError::InvalidValue {
                                column: #col_lit.to_owned(),
                                reason: "integer out of i32 range".to_owned(),
                            }
                        })?,
                    ),
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            },
            (Self::U32, false) => quote! {
                u32::try_from(row.try_get_i64(#col_lit)?).map_err(|_| {
                    ::linda::data::RelationalDecodeError::InvalidValue {
                        column: #col_lit.to_owned(),
                        reason: "integer out of u32 range".to_owned(),
                    }
                })?
            },
            (Self::U32, true) => quote! {
                match row.try_get_opt_i64(#col_lit)? {
                    ::core::option::Option::Some(__v) => ::core::option::Option::Some(
                        u32::try_from(__v).map_err(|_| {
                            ::linda::data::RelationalDecodeError::InvalidValue {
                                column: #col_lit.to_owned(),
                                reason: "integer out of u32 range".to_owned(),
                            }
                        })?,
                    ),
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            },
            (Self::F64, false) => quote!(row.try_get_f64(#col_lit)?),
            (Self::F64, true) => quote!(row.try_get_opt_f64(#col_lit)?),
            (Self::F32, false) => quote!(row.try_get_f64(#col_lit)? as f32),
            (Self::F32, true) => quote!(row.try_get_opt_f64(#col_lit)?.map(|__v| __v as f32)),
            (Self::Bool, false) => quote!(row.try_get_bool(#col_lit)?),
            (Self::Bool, true) => quote!(row.try_get_opt_bool(#col_lit)?),
            (Self::Text, false) => quote!(row.try_get_string(#col_lit)?),
            (Self::Text, true) => quote!(row.try_get_opt_string(#col_lit)?),
            (Self::Bytes, false) => quote!(row.try_get_bytes(#col_lit)?),
            (Self::Bytes, true) => quote!(row.try_get_opt_bytes(#col_lit)?),
        }
    }
}

pub(super) fn expand(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand_impl(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand_impl(input: DeriveInput) -> syn::Result<TokenStream2> {
    let name = input.ident;
    let table_name = parse_table_name(&name.to_string(), &input.attrs)?;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();

    let fields = match input.data {
        Data::Struct(data) => match data.fields {
            Fields::Named(fields) => fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    &name,
                    "`RelationalRecord` requires a struct with named fields",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &name,
                "`RelationalRecord` can only be derived for structs",
            ));
        }
    };

    let mut id_field = None;
    let mut non_id_fields = Vec::new();

    for field in &fields {
        let is_marked_id = field.attrs.iter().any(|attr| attr.path().is_ident("id"));
        if is_marked_id {
            if id_field.is_some() {
                return Err(syn::Error::new_spanned(
                    field,
                    "a `RelationalRecord` may declare at most one `#[id]` field",
                ));
            }
            id_field = Some(field);
        }
    }
    if id_field.is_none() {
        id_field = fields
            .iter()
            .find(|f| f.ident.as_ref().is_some_and(|i| i == "id"));
    }
    let Some(pk_field) = id_field else {
        return Err(syn::Error::new_spanned(
            &name,
            "expected a field named `id` or marked with `#[id]` for `RelationalRecord`",
        ));
    };

    for field in &fields {
        if !std::ptr::eq(field, pk_field) {
            non_id_fields.push(field);
        }
    }

    let Some(pk_ident) = pk_field.ident.as_ref() else {
        return Err(syn::Error::new_spanned(
            &pk_field.ty,
            "expected named struct field identifier",
        ));
    };
    let pk_col_name = parse_column_name(&pk_ident.to_string(), &pk_field.attrs)?;
    let (pk_scalar, pk_optional) = classify_type(&pk_field.ty)?;
    if pk_optional {
        return Err(syn::Error::new_spanned(
            &pk_field.ty,
            "primary key field of `RelationalRecord` cannot be `Option<T>`",
        ));
    }
    let pk_kind_tokens = pk_scalar.sql_column_kind_tokens();
    let pk_encode = pk_scalar.encode_expr(quote!(self.#pk_ident), false);
    let pk_decode = pk_scalar.decode_expr(&pk_col_name, false);

    let mut column_defs = Vec::with_capacity(non_id_fields.len());
    let mut value_exprs = Vec::with_capacity(non_id_fields.len());
    let mut decode_inits = Vec::with_capacity(fields.len());
    decode_inits.push(quote!(#pk_ident: #pk_decode));

    for field in non_id_fields {
        let Some(ident) = field.ident.as_ref() else {
            return Err(syn::Error::new_spanned(
                &field.ty,
                "expected named struct field identifier",
            ));
        };
        let col_name = parse_column_name(&ident.to_string(), &field.attrs)?;
        let (scalar, optional) = classify_type(&field.ty)?;
        let kind_tokens = scalar.sql_column_kind_tokens();
        if optional {
            column_defs
                .push(quote!(::linda::data::RelationalColumn::nullable(#col_name, #kind_tokens)));
        } else {
            column_defs
                .push(quote!(::linda::data::RelationalColumn::required(#col_name, #kind_tokens)));
        }
        value_exprs.push(scalar.encode_expr(quote!(self.#ident), optional));
        let decode_val = scalar.decode_expr(&col_name, optional);
        decode_inits.push(quote!(#ident: #decode_val));
    }

    Ok(quote! {
        impl #impl_generics ::linda::data::RelationalRecordContract for #name #type_generics #where_clause {
            const TABLE_NAME: &'static str = #table_name;
            const ID_COLUMN: &'static str = #pk_col_name;
            const ID_KIND: ::linda::data::SqlColumnKind = #pk_kind_tokens;
            const COLUMNS: &'static [::linda::data::RelationalColumn] = &[
                #(#column_defs),*
            ];

            fn record_id_sql(&self) -> ::linda::data::SqlValue {
                #pk_encode
            }

            fn relational_values(&self) -> ::std::vec::Vec<::linda::data::SqlValue> {
                ::std::vec![
                    #(#value_exprs),*
                ]
            }

            fn from_relational_row(
                row: &::linda::data::RelationalRow,
            ) -> ::core::result::Result<Self, ::linda::data::RelationalDecodeError> {
                ::core::result::Result::Ok(Self {
                    #(#decode_inits),*
                })
            }
        }
    })
}

fn parse_table_name(default_ident: &str, attrs: &[Attribute]) -> syn::Result<String> {
    let mut table = None;
    for attr in attrs.iter().filter(|a| a.path().is_ident("relational")) {
        let Meta::List(list) = &attr.meta else {
            return Err(syn::Error::new_spanned(
                attr,
                "expected `#[relational(table = \"...\")]`",
            ));
        };
        let metas = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(list.tokens.clone())?;
        for meta in metas {
            if let Meta::NameValue(nv) = meta {
                if nv.path.is_ident("table") {
                    if let Expr::Lit(ExprLit {
                        lit: Lit::Str(lit), ..
                    }) = nv.value
                    {
                        table = Some(lit.value());
                        continue;
                    }
                }
            }
            return Err(syn::Error::new_spanned(
                attr,
                "unsupported `#[relational(...)]` option; expected `table = \"...\"`",
            ));
        }
    }
    Ok(table.unwrap_or_else(|| pluralize_snake_case(default_ident)))
}

fn parse_column_name(default_ident: &str, attrs: &[Attribute]) -> syn::Result<String> {
    let mut column = None;
    for attr in attrs.iter().filter(|a| a.path().is_ident("column")) {
        let Meta::List(list) = &attr.meta else {
            return Err(syn::Error::new_spanned(
                attr,
                "expected `#[column(name = \"...\")]`",
            ));
        };
        let metas = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(list.tokens.clone())?;
        for meta in metas {
            if let Meta::NameValue(nv) = meta {
                if nv.path.is_ident("name") {
                    if let Expr::Lit(ExprLit {
                        lit: Lit::Str(lit), ..
                    }) = nv.value
                    {
                        column = Some(lit.value());
                        continue;
                    }
                }
            }
            return Err(syn::Error::new_spanned(
                attr,
                "unsupported `#[column(...)]` option; expected `name = \"...\"`",
            ));
        }
    }
    Ok(column.unwrap_or_else(|| default_ident.to_owned()))
}

fn classify_type(ty: &Type) -> syn::Result<(ScalarKind, bool)> {
    let Type::Path(type_path) = ty else {
        return Err(syn::Error::new_spanned(
            ty,
            "unsupported field type for `RelationalRecord`; expected scalar or `Option<scalar>`",
        ));
    };
    let Some(last) = type_path.path.segments.last() else {
        return Err(syn::Error::new_spanned(ty, "empty type path"));
    };
    if last.ident == "Option" {
        if let PathArguments::AngleBracketed(args) = &last.arguments {
            if let Some(GenericArgument::Type(inner_ty)) = args.args.first() {
                let (scalar, nested_opt) = classify_type(inner_ty)?;
                if nested_opt {
                    return Err(syn::Error::new_spanned(
                        ty,
                        "nested `Option<Option<T>>` is not supported in `RelationalRecord`",
                    ));
                }
                return Ok((scalar, true));
            }
        }
        return Err(syn::Error::new_spanned(
            ty,
            "invalid `Option<T>` in `RelationalRecord`",
        ));
    }
    if last.ident == "Vec" {
        if let PathArguments::AngleBracketed(args) = &last.arguments {
            if let Some(GenericArgument::Type(Type::Path(inner))) = args.args.first() {
                if inner.path.segments.last().is_some_and(|s| s.ident == "u8") {
                    return Ok((ScalarKind::Bytes, false));
                }
            }
        }
        return Err(syn::Error::new_spanned(
            ty,
            "only `Vec<u8>` is supported as binary column in `RelationalRecord`",
        ));
    }
    let scalar = match last.ident.to_string().as_str() {
        "i64" => ScalarKind::I64,
        "i32" => ScalarKind::I32,
        "u32" => ScalarKind::U32,
        "f64" => ScalarKind::F64,
        "f32" => ScalarKind::F32,
        "bool" => ScalarKind::Bool,
        "String" => ScalarKind::Text,
        _ => {
            return Err(syn::Error::new_spanned(
                ty,
                "unsupported field type for `RelationalRecord`; supported types: i64, i32, u32, f64, f32, bool, String, Vec<u8>, and Option<T>",
            ));
        }
    };
    Ok((scalar, false))
}

fn pluralize_snake_case(pascal: &str) -> String {
    let base = pascal.strip_suffix("Record").unwrap_or(pascal);
    let mut snake = String::with_capacity(base.len() + 4);
    for (idx, ch) in base.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                snake.push('_');
            }
            snake.push(ch.to_ascii_lowercase());
        } else {
            snake.push(ch);
        }
    }
    if snake.ends_with('s') {
        snake
    } else {
        snake.push('s');
        snake
    }
}
