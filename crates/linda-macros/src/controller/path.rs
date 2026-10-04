use proc_macro::TokenStream;
use syn::LitStr;

pub(super) fn join_route_paths(base: &str, endpoint: &str) -> String {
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
