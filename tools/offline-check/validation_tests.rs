//! Offline unit-test harness for `linda-starter-validation` (`rules.rs` pure-`std` contracts).

#[path = "../../crates/starters/linda-starter-validation/src/rules.rs"]
pub mod rules;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationViolation {
    pub field: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationErrors {
    pub errors: Vec<ValidationViolation>,
}

impl ValidationErrors {
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use crate::rules::{EmailValue, LengthValue, RequiredValue, SlugValue, UrlValue, UuidValue};

    #[test]
    fn required_and_length_rules_handle_unicode_whitespace_slices_and_options() {
        assert!("hola".is_present());
        assert!(!"   \t\n ".is_present());
        assert!(!Option::<String>::None.is_present());
        assert!(Some("ok".to_owned()).is_present());

        // Unicode scalar length (not UTF-8 byte count)
        assert_eq!("España".validation_length(), Some(6));
        assert_eq!(Option::<String>::None.validation_length(), None);
        assert_eq!(vec![10, 20, 30].validation_length(), Some(3));
        assert_eq!([10, 20, 30].as_slice().validation_length(), Some(3));
        assert!(![0u8; 0].as_slice().is_present());
    }

    #[test]
    fn email_rule_accepts_valid_addresses_and_rejects_malformed_shapes() {
        assert!("ada.lovelace@example.org".has_valid_email_shape());
        assert!(Some("ops+alerts@sub.linda.dev").has_valid_email_shape());
        assert!(Option::<String>::None.has_valid_email_shape());

        assert!(!"".has_valid_email_shape());
        assert!(!" ada@example.org".has_valid_email_shape());
        assert!(!"ada@@example.org".has_valid_email_shape());
        assert!(!"@example.org".has_valid_email_shape());
        assert!(!"ada@localhost".has_valid_email_shape());
        assert!(!"ada@.example.org".has_valid_email_shape());
        assert!(!"ada@example..org".has_valid_email_shape());
        assert!(!"ada@-example.org".has_valid_email_shape());
    }

    #[test]
    fn uuid_and_slug_rules_enforce_canonical_formats() {
        assert!("550e8400-e29b-41d4-a716-446655440000".has_valid_uuid_shape());
        assert!("550E8400-E29B-41D4-A716-446655440000".has_valid_uuid_shape());
        assert!(!"".has_valid_uuid_shape());
        assert!(!"550e8400e29b41d4a716446655440000".has_valid_uuid_shape());
        assert!(!"550e8400-e29b-41d4-a716-44665544000z".has_valid_uuid_shape());

        assert!("linda-clean-api-v2".has_valid_slug_shape());
        assert!("petclinic".has_valid_slug_shape());
        assert!(!"".has_valid_slug_shape());
        assert!(!"Linda-Api".has_valid_slug_shape());
        assert!(!"-leading".has_valid_slug_shape());
        assert!(!"trailing-".has_valid_slug_shape());
        assert!(!"double--dash".has_valid_slug_shape());
        assert!(!"snake_case".has_valid_slug_shape());
    }

    #[test]
    fn url_rule_accepts_ipv4_domains_ipv6_and_valid_ports_while_rejecting_bad_ports_and_hosts() {
        assert!("https://api.linda.dev/v1/health?ready=1".has_valid_url_shape());
        assert!("http://127.0.0.1:8080/actuator/health".has_valid_url_shape());
        assert!("http://localhost:4321".has_valid_url_shape());
        assert!("http://[::1]:8080/health".has_valid_url_shape());
        assert!("https://[2001:db8::1]/metrics".has_valid_url_shape());
        assert!(Option::<String>::None.has_valid_url_shape());

        // Reject non-http(s), credentials, whitespace, consecutive dots, and invalid ports
        assert!(!"ftp://files.example.org/pub".has_valid_url_shape());
        assert!(!"https://user:pass@api.linda.dev/".has_valid_url_shape());
        assert!(!"http://example..com/path".has_valid_url_shape());
        assert!(!"http://example.com:abc/path".has_valid_url_shape());
        assert!(!"http://example.com:0/path".has_valid_url_shape());
        assert!(!"http://example.com:70000/path".has_valid_url_shape());
        assert!(!"http://example.com:80:90/path".has_valid_url_shape());
        assert!(!"http://[::1:8080/path".has_valid_url_shape());
        assert!(!"http://[]/path".has_valid_url_shape());
    }
}
