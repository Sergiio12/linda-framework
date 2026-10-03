use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Default JSON Web Token claims issued by Linda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// Subject identifier, normally a user ID.
    pub sub: String,
    /// Unix expiry time in seconds.
    pub exp: usize,
    /// Application roles carried by the token.
    #[serde(default)]
    pub roles: Vec<String>,
}

/// HS256 token issuer and verifier.
pub struct TokenService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    validation: Validation,
}

impl TokenService {
    /// Creates a token service with strict expiry validation.
    ///
    /// HS256 secrets shorter than 32 bytes are rejected. No clock-skew leeway is
    /// applied; use [`TokenService::new_with_leeway`] when validators need an
    /// explicit tolerance for differences between system clocks.
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self, TokenError> {
        Self::new_with_leeway(secret, Duration::ZERO)
    }

    /// Creates a token service with an explicit expiry clock-skew allowance.
    ///
    /// HS256 secrets shorter than 32 bytes are rejected. Sub-second leeway is
    /// rounded down because JWT expiry claims have whole-second precision.
    pub fn new_with_leeway(
        secret: impl AsRef<[u8]>,
        leeway: Duration,
    ) -> Result<Self, TokenError> {
        let secret = secret.as_ref();
        if secret.len() < 32 {
            return Err(TokenError::SecretTooShort);
        }
        let mut validation = Validation::new(Algorithm::HS256);
        validation.validate_exp = true;
        validation.leeway = leeway.as_secs();
        validation.required_spec_claims.insert("exp".to_owned());
        Ok(Self {
            encoding_key: EncodingKey::from_secret(secret),
            decoding_key: DecodingKey::from_secret(secret),
            validation,
        })
    }

    /// Issues a signed token for a subject and its roles.
    ///
    /// The lifetime must be at least one whole second because JWT expiry claims
    /// have whole-second precision.
    pub fn issue(
        &self,
        subject: impl Into<String>,
        roles: impl IntoIterator<Item = impl Into<String>>,
        lifetime: Duration,
    ) -> Result<String, TokenError> {
        if lifetime.as_secs() == 0 {
            return Err(TokenError::InvalidLifetime);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| TokenError::Clock)?;
        let expires_at = now
            .checked_add(lifetime)
            .ok_or(TokenError::ExpiryOverflow)?
            .as_secs();
        let expires_at = usize::try_from(expires_at).map_err(|_| TokenError::ExpiryOverflow)?;
        let claims = Claims {
            sub: subject.into(),
            exp: expires_at,
            roles: roles.into_iter().map(Into::into).collect(),
        };
        Ok(encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &self.encoding_key,
        )?)
    }

    /// Verifies the signature and expiry time, returning validated claims.
    pub fn verify(&self, token: &str) -> Result<Claims, TokenError> {
        Ok(decode::<Claims>(token, &self.decoding_key, &self.validation)?.claims)
    }
}

/// JWT creation and validation errors.
#[derive(Debug, Error)]
pub enum TokenError {
    #[error("an HS256 signing secret must be at least 32 bytes")]
    SecretTooShort,
    #[error("system clock is before the Unix epoch")]
    Clock,
    #[error("token lifetime must be at least one whole second")]
    InvalidLifetime,
    #[error("token expiry timestamp is out of range")]
    ExpiryOverflow,
    #[error(transparent)]
    Jwt(#[from] jsonwebtoken::errors::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expired_token(service: &TokenService, seconds_ago: u64) -> String {
        let expires_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_secs()
            .saturating_sub(seconds_ago);
        encode(
            &Header::new(Algorithm::HS256),
            &Claims {
                sub: "user-7".to_owned(),
                exp: usize::try_from(expires_at).expect("expiry timestamp"),
                roles: vec![],
            },
            &service.encoding_key,
        )
        .expect("encode expired token")
    }

    #[test]
    fn signs_and_verifies_claims() {
        let service = TokenService::new(b"a sufficiently long test secret value").expect("service");
        let token = service
            .issue("user-7", ["reader", "writer"], Duration::from_secs(60))
            .expect("issue");
        let claims = service.verify(&token).expect("verify");
        assert_eq!(claims.sub, "user-7");
        assert_eq!(
            claims.roles,
            vec![String::from("reader"), String::from("writer")]
        );
    }

    #[test]
    fn rejects_expired_tokens_without_configured_leeway() {
        let service = TokenService::new(b"a sufficiently long test secret value").expect("service");
        let token = expired_token(&service, 30);

        assert!(service.verify(&token).is_err());
    }

    #[test]
    fn honors_explicit_expiry_leeway() {
        let service = TokenService::new_with_leeway(
            b"a sufficiently long test secret value",
            Duration::from_secs(60),
        )
        .expect("service");
        let token = expired_token(&service, 30);

        assert!(service.verify(&token).is_ok());
    }

    #[test]
    fn rejects_zero_and_subsecond_lifetimes() {
        let service = TokenService::new(b"a sufficiently long test secret value").expect("service");
        for lifetime in [Duration::ZERO, Duration::from_millis(999)] {
            assert!(matches!(
                service.issue("user-7", std::iter::empty::<&str>(), lifetime),
                Err(TokenError::InvalidLifetime)
            ));
        }
    }

    #[test]
    fn refuses_weak_secrets_and_tampered_tokens() {
        assert!(matches!(
            TokenService::new(b"short"),
            Err(TokenError::SecretTooShort)
        ));
        let service = TokenService::new(b"a sufficiently long test secret value").expect("service");
        assert!(service.verify("not-a-jwt").is_err());
    }
}
