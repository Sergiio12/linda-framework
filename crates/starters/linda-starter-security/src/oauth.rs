use oauth2::basic::BasicClient;
use oauth2::reqwest::async_http_client;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, Scope, TokenResponse, TokenUrl,
};
use std::fmt::Display;
use std::time::Duration;
use subtle::ConstantTimeEq;
use thiserror::Error;

/// OAuth2 Authorization Code client using PKCE with the S256 challenge method.
pub struct OAuth2Flow {
    client: BasicClient,
}

/// Values that must be stored in the user's session until the OAuth2 callback.
pub struct PendingAuthorization {
    /// URL to which the browser should be redirected.
    pub authorization_url: String,
    /// Unpredictable CSRF token to compare with the callback's `state` value.
    pub state: String,
    /// PKCE verifier to submit when exchanging the authorization code.
    pub code_verifier: String,
}

/// A validated OAuth2 bearer token response.
pub struct OAuth2Tokens {
    /// Access token returned by the authorization server.
    pub access_token: String,
    /// Refresh token, if the server issued one.
    pub refresh_token: Option<String>,
    /// Access-token lifetime reported by the server.
    pub expires_in: Option<Duration>,
    /// Token type reported by the server; OAuth2 token-type values are case-insensitive.
    pub token_type: String,
}

impl OAuth2Flow {
    /// Creates an Authorization Code client for one OAuth2 provider.
    pub fn new(
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        authorization_url: impl Into<String>,
        token_url: impl Into<String>,
        redirect_url: impl Into<String>,
    ) -> Result<Self, OAuth2Error> {
        Self::build(
            client_id.into(),
            Some(client_secret.into()),
            authorization_url.into(),
            token_url.into(),
            redirect_url.into(),
        )
    }

    /// Creates a public OAuth2 client without a client secret.
    ///
    /// PKCE is required for public clients because they cannot safely keep a
    /// client secret. The generated authorization requests use PKCE S256.
    pub fn new_public(
        client_id: impl Into<String>,
        authorization_url: impl Into<String>,
        token_url: impl Into<String>,
        redirect_url: impl Into<String>,
    ) -> Result<Self, OAuth2Error> {
        Self::build(
            client_id.into(),
            None,
            authorization_url.into(),
            token_url.into(),
            redirect_url.into(),
        )
    }

    fn build(
        client_id: String,
        client_secret: Option<String>,
        authorization_url: String,
        token_url: String,
        redirect_url: String,
    ) -> Result<Self, OAuth2Error> {
        let authorization_url = AuthUrl::new(authorization_url)
            .map_err(|error| invalid_configuration("authorization URL", error))?;
        let token_url =
            TokenUrl::new(token_url).map_err(|error| invalid_configuration("token URL", error))?;
        let redirect_url = RedirectUrl::new(redirect_url)
            .map_err(|error| invalid_configuration("redirect URL", error))?;
        let client = BasicClient::new(
            ClientId::new(client_id),
            client_secret.map(ClientSecret::new),
            authorization_url,
            Some(token_url),
        )
        .set_redirect_uri(redirect_url);
        Ok(Self { client })
    }

    /// Starts a browser authorization using a random state and PKCE S256 verifier.
    ///
    /// Store the returned `state` and `code_verifier` in a user-bound session. On
    /// callback, compare the returned state with [`OAuth2Flow::validate_state`]
    /// before exchanging the authorization code.
    pub fn begin<I, S>(&self, scopes: I) -> PendingAuthorization
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let request = scopes.into_iter().fold(
            self.client.authorize_url(CsrfToken::new_random),
            |request, scope| request.add_scope(Scope::new(scope.into())),
        );
        let (url, state) = request.set_pkce_challenge(challenge).url();
        PendingAuthorization {
            authorization_url: url.to_string(),
            state: state.secret().to_owned(),
            code_verifier: verifier.secret().to_owned(),
        }
    }

    /// Checks the callback's `state` using a constant-time byte comparison.
    pub fn validate_state(expected: &str, returned: &str) -> Result<(), OAuth2Error> {
        if bool::from(expected.as_bytes().ct_eq(returned.as_bytes())) {
            Ok(())
        } else {
            Err(OAuth2Error::InvalidState)
        }
    }

    /// Validates the callback state, then exchanges the code and PKCE verifier for tokens.
    ///
    /// Load `expected_state` and `code_verifier` from the current user's server-side
    /// session, and pass the callback's `returned_state` here. A mismatch returns
    /// before any token request is sent. Discard the session values after use.
    pub async fn exchange_code(
        &self,
        expected_state: &str,
        returned_state: &str,
        code: impl Into<String>,
        code_verifier: impl Into<String>,
    ) -> Result<OAuth2Tokens, OAuth2Error> {
        Self::validate_state(expected_state, returned_state)?;
        let response = self
            .client
            .exchange_code(AuthorizationCode::new(code.into()))
            .set_pkce_verifier(PkceCodeVerifier::new(code_verifier.into()))
            .request_async(async_http_client)
            .await
            .map_err(|error| OAuth2Error::TokenExchange(error.to_string()))?;

        Ok(OAuth2Tokens {
            access_token: response.access_token().secret().to_owned(),
            refresh_token: response
                .refresh_token()
                .map(|token| token.secret().to_owned()),
            expires_in: response.expires_in(),
            token_type: response.token_type().as_ref().to_owned(),
        })
    }
}

fn invalid_configuration(field: &'static str, error: impl Display) -> OAuth2Error {
    OAuth2Error::InvalidConfiguration {
        field,
        message: error.to_string(),
    }
}

/// OAuth2 configuration, state-validation or token-exchange error.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OAuth2Error {
    #[error("invalid OAuth2 {field}: {message}")]
    InvalidConfiguration {
        field: &'static str,
        message: String,
    },
    #[error("OAuth2 callback state did not match the stored session state")]
    InvalidState,
    #[error("OAuth2 token exchange failed: {0}")]
    TokenExchange(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Form;
    use axum::http::header::CONTENT_TYPE;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::post;
    use axum::Router;
    use std::collections::HashMap;
    use tokio::net::TcpListener;

    #[test]
    fn builds_pkce_authorization_and_validates_state() {
        let flow = OAuth2Flow::new(
            "client-id",
            "client-secret",
            "https://identity.example.test/authorize",
            "https://identity.example.test/token",
            "https://app.example.test/oauth/callback",
        )
        .expect("OAuth2 client");
        let pending = flow.begin(["profile", "email"]);

        assert!(pending.authorization_url.contains("response_type=code"));
        assert!(pending
            .authorization_url
            .contains("code_challenge_method=S256"));
        assert!(pending.authorization_url.contains("profile"));
        assert!(pending.authorization_url.contains("email"));
        assert!(!pending.state.is_empty());
        assert!(!pending.code_verifier.is_empty());
        assert!(OAuth2Flow::validate_state(&pending.state, &pending.state).is_ok());
        assert!(matches!(
            OAuth2Flow::validate_state(&pending.state, "attacker-state"),
            Err(OAuth2Error::InvalidState)
        ));
        assert!(OAuth2Flow::new_public(
            "public-client",
            "https://identity.example.test/authorize",
            "https://identity.example.test/token",
            "https://app.example.test/oauth/callback",
        )
        .is_ok());
    }

    #[tokio::test]
    async fn rejects_state_mismatch_before_token_exchange() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token endpoint");
        let address = listener.local_addr().expect("mock endpoint address");
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route(
                    "/token",
                    post(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
                ),
            )
            .await
            .expect("mock token server");
        });
        let flow = OAuth2Flow::new(
            "client-id",
            "client-secret",
            "https://identity.example.test/authorize",
            format!("http://{address}/token"),
            "https://app.example.test/oauth/callback",
        )
        .expect("OAuth2 client");

        let result = flow
            .exchange_code(
                "state-from-current-user-session",
                "attacker-controlled-state",
                "test-code",
                "test-verifier",
            )
            .await;
        server.abort();

        assert!(matches!(result, Err(OAuth2Error::InvalidState)));
    }

    #[tokio::test]
    async fn exchanges_a_code_with_the_pkce_verifier() {
        async fn mock_token_endpoint(
            Form(parameters): Form<HashMap<String, String>>,
        ) -> impl IntoResponse {
            assert_eq!(
                parameters.get("grant_type").map(String::as_str),
                Some("authorization_code")
            );
            assert_eq!(
                parameters.get("code").map(String::as_str),
                Some("test-code")
            );
            assert!(parameters.contains_key("code_verifier"));
            (
                StatusCode::OK,
                [(CONTENT_TYPE, "application/json")],
                r#"{
                    "access_token": "access-123",
                    "token_type": "Bearer",
                    "expires_in": 3600,
                    "refresh_token": "refresh-456"
                }"#,
            )
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token endpoint");
        let address = listener.local_addr().expect("mock endpoint address");
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route("/token", post(mock_token_endpoint)),
            )
            .await
            .expect("mock token server");
        });
        let flow = OAuth2Flow::new(
            "client-id",
            "client-secret",
            "https://identity.example.test/authorize",
            format!("http://{address}/token"),
            "https://app.example.test/oauth/callback",
        )
        .expect("OAuth2 client");
        let pending = flow.begin(["profile"]);
        let expected_state = pending.state;
        let returned_state = expected_state.clone();
        let code_verifier = pending.code_verifier;

        let result = flow
            .exchange_code(
                &expected_state,
                &returned_state,
                "test-code",
                code_verifier,
            )
            .await;
        server.abort();
        let tokens = result.expect("exchange OAuth2 code");

        assert_eq!(tokens.access_token, "access-123");
        assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-456"));
        assert_eq!(tokens.expires_in, Some(Duration::from_secs(3600)));
        assert!(tokens.token_type.eq_ignore_ascii_case("Bearer"));
    }

    #[test]
    fn rejects_invalid_provider_urls() {
        assert!(matches!(
            OAuth2Flow::new(
                "client",
                "secret",
                "not a url",
                "https://id.test/token",
                "https://app.test/callback",
            ),
            Err(OAuth2Error::InvalidConfiguration {
                field: "authorization URL",
                ..
            })
        ));
    }
}
