use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{parse_macro_input, DeriveInput, Lit, LitStr, Token};

/// Expands `#[profile("dev", "!prod")]` on a struct.
///
/// The item is kept untouched (so it can be combined with `#[component]`,
/// `#[configuration]`, or plain structs) and an inherent impl is appended with
/// the accepted expressions, the bean name, and a matcher:
///
/// ```ignore
/// #[profile("dev", "!prod")]
/// struct DevSeeder;
///
/// assert_eq!(DevSeeder::PROFILES, &["dev", "!prod"]);
/// DevSeeder::matches_active_profile(context.environment());
/// ```
pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    let name = &input.ident;

    if !input.generics.params.is_empty() {
        return syn::Error::new_spanned(
            &input.generics,
            "profile-conditional items cannot be generic",
        )
        .to_compile_error()
        .into();
    }

    let expressions = match parse_profiles(attributes) {
        Ok(expressions) => expressions,
        Err(error) => return error.to_compile_error().into(),
    };
    let bean_name = snake_case(&name.to_string());
    let literals = expressions.iter().map(LitStr::value).collect::<Vec<_>>();
    let documentation = format!(
        "Accepted profile expressions, evaluated with OR semantics: {}.",
        expressions
            .iter()
            .map(LitStr::value)
            .collect::<Vec<_>>()
            .join(", ")
    );

    quote! {
        #input

        impl #name {
            #[doc = #documentation]
            pub const PROFILES: &'static [&'static str] = &[#(#expressions),*];

            /// Name used when the bean is registered through a context.
            pub const BEAN_NAME: &'static str = #bean_name;

            /// Reports whether the environment satisfies any of [`Self::PROFILES`].
            ///
            /// An empty environment profile list only matches `"default"` or a
            /// negated expression, exactly like `Environment::has_profile`.
            pub fn matches_active_profile(
                environment: &::linda::core::Environment,
            ) -> bool {
                environment.matches_any_profile(Self::PROFILES)
            }
        }
    }
    .into()
}

fn parse_profiles(attributes: TokenStream) -> syn::Result<Vec<LitStr>> {
    if attributes.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "profile-conditional items need at least one expression, \
             e.g. #[profile(\"dev\")] or #[profile(\"dev\", \"!prod\")]",
        ));
    }
    let parser = Punctuated::<Lit, Token![,]>::parse_terminated;
    let literals = Parser::parse2(parser, attributes.into())?;

    let mut expressions = Vec::new();
    for literal in literals {
        let Lit::Str(literal) = literal else {
            return Err(syn::Error::new_spanned(
                literal,
                "profile expressions are string literals, e.g. \"dev\" or \"!prod\"",
            ));
        };
        let value = literal.value();
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(syn::Error::new_spanned(
                &literal,
                "a profile expression cannot be empty",
            ));
        }
        if trimmed == "!" {
            return Err(syn::Error::new_spanned(
                &literal,
                "`!` negates a profile name; write `!prod`, not `!`",
            ));
        }
        if expressions
            .iter()
            .any(|other: &LitStr| other.value().trim() == trimmed)
        {
            return Err(syn::Error::new_spanned(
                &literal,
                format!("`{trimmed}` is listed twice"),
            ));
        }
        expressions.push(LitStr::new(trimmed, literal.span()));
    }
    Ok(expressions)
}

/// `PetInventoryService` -> `pet_inventory_service`, matching bean naming.
fn snake_case(name: &str) -> String {
    let mut snake = String::with_capacity(name.len() + 4);
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                snake.push('_');
            }
            snake.push(character.to_ascii_lowercase());
        } else {
            snake.push(character);
        }
    }
    snake
}
