use argon2::Argon2;
use password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString};
use rand::rngs::OsRng;
use thiserror::Error;

/// Argon2id password hashing service with random per-password salts.
#[derive(Debug, Clone, Copy, Default)]
pub struct PasswordService;

impl PasswordService {
    /// Hashes a password using Argon2's default secure parameters.
    pub fn hash(&self, password: impl AsRef<str>) -> Result<String, PasswordError> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_ref().as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(PasswordError::from)
    }

    /// Verifies a raw password against a PHC-encoded Argon2 hash.
    pub fn verify(
        &self,
        password: impl AsRef<str>,
        encoded_hash: &str,
    ) -> Result<bool, PasswordError> {
        let parsed_hash = PasswordHash::new(encoded_hash)?;
        match Argon2::default().verify_password(password.as_ref().as_bytes(), &parsed_hash) {
            Ok(()) => Ok(true),
            Err(password_hash::Error::Password) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

/// Password hash parsing or generation error.
#[derive(Debug, Error)]
#[error(transparent)]
pub struct PasswordError(#[from] password_hash::Error);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_with_a_unique_salt_and_verifies_passwords() {
        let service = PasswordService;
        let first = service.hash("correct horse battery staple").expect("hash");
        let second = service.hash("correct horse battery staple").expect("hash");
        assert_ne!(first, second);
        assert!(service
            .verify("correct horse battery staple", &first)
            .expect("verify"));
        assert!(!service.verify("wrong password", &first).expect("verify"));
    }

    #[test]
    fn rejects_malformed_encoded_hashes() {
        assert!(PasswordService
            .verify("password", "not-a-phc-hash")
            .is_err());
    }

    #[test]
    fn reports_unsupported_hash_algorithms_instead_of_password_mismatches() {
        let service = PasswordService;
        let argon_hash = service.hash("password").expect("hash");
        let unsupported_hash = argon_hash.replacen("argon2id", "scrypt", 1);

        assert!(service.verify("password", &unsupported_hash).is_err());
    }
}
