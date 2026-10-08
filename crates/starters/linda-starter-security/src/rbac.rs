use std::collections::BTreeSet;
use thiserror::Error;

/// A reusable authorization rule that allows any one of a set of roles.
///
/// An empty policy denies access; use `jwt_auth` when authenticated users of any
/// role should be allowed.
#[derive(Debug, Clone, Default)]
pub struct Rbac {
    required_any: BTreeSet<String>,
}

impl Rbac {
    /// Creates a rule which accepts any listed role.
    pub fn require_any<I, S>(roles: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            required_any: roles.into_iter().map(Into::into).collect(),
        }
    }

    /// Returns the set of accepted roles.
    pub fn required_roles(&self) -> &BTreeSet<String> {
        &self.required_any
    }

    /// Returns whether at least one granted role satisfies this rule.
    pub fn allows<I, S>(&self, granted_roles: I) -> bool
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        !self.required_any.is_empty()
            && granted_roles
                .into_iter()
                .any(|role| self.required_any.contains(role.as_ref()))
    }

    /// Checks a role set and returns an authorization error when denied.
    pub fn authorize<I, S>(&self, granted_roles: I) -> Result<(), AccessDenied>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        if self.allows(granted_roles) {
            Ok(())
        } else {
            Err(AccessDenied {
                required_roles: self.required_any.iter().cloned().collect(),
            })
        }
    }
}

/// Authorization failure with the roles required by the policy.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("access denied; one of these roles is required: {required_roles:?}")]
pub struct AccessDenied {
    pub required_roles: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_access_when_any_required_role_is_present() {
        let policy = Rbac::require_any(["admin", "editor"]);
        assert!(policy.allows(["reader", "editor"]));
        assert!(policy.authorize(["admin"]).is_ok());
        assert!(policy.authorize(["reader"]).is_err());
        assert!(!Rbac::default().allows(["admin"]));
    }
}
