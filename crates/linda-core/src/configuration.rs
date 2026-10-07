use crate::Environment;
use thiserror::Error;

/// Error returned when binding externalized configuration into a struct fails.
///
/// The key carried by every variant is the fully qualified property name, so a
/// nested binding reports the path that is actually missing or malformed.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigurationPropertiesError {
    #[error("missing configuration property `{key}`")]
    MissingProperty { key: String },
    #[error("configuration property `{key}` must be `{expected}` but was `{value}`")]
    InvalidValue {
        key: String,
        value: String,
        expected: &'static str,
    },
    #[error("configuration property `{key}` must be a table, not a single value")]
    ExpectedObject { key: String },
}

/// Parses a boolean property using Linda's relaxed spellings.
///
/// `true`/`1`/`yes`/`on` and `false`/`0`/`no`/`off` are accepted without case
/// sensitivity; any other value is an [`ConfigurationPropertiesError::InvalidValue`]
/// that reports `key` and the rejected text. [`crate::Environment::get_bool`] and
/// generated `bool` bindings share this rule.
pub fn parse_boolean(key: &str, value: &str) -> Result<bool, ConfigurationPropertiesError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(ConfigurationPropertiesError::InvalidValue {
            key: key.to_owned(),
            value: value.to_owned(),
            expected: "bool",
        }),
    }
}

/// Binds a dotted configuration prefix into a Rust struct.
///
/// `#[configuration_properties(prefix = "app.pet")]` implements this trait for a
/// struct with named fields. Fields become `app.pet.<field>` properties, nested
/// structs consume `app.pet.<field>.<child>`, `Vec<T>` fields read
/// comma-separated values, and `Option<T>` fields are optional. `String`, `bool`,
/// integer, and float fields parse through [`std::str::FromStr`].
///
/// The trait is deliberately small: binding is explicit, so an application can
/// register a bound struct as a bean with
/// [`crate::ApplicationContext::register_configuration_properties`] or as a plain
/// value with [`crate::ApplicationContext::register`].
pub trait ConfigurationProperties: Sized {
    /// Default prefix bound by [`ConfigurationProperties::bind`].
    ///
    /// A struct used as a field of another configuration struct is bound at the
    /// parent key instead; this constant is only used when binding standalone.
    const PREFIX: &'static str;

    /// Binds `prefix` and its nested keys from `environment`.
    fn bind_at(
        environment: &Environment,
        prefix: &str,
    ) -> Result<Self, ConfigurationPropertiesError>;

    /// Binds the declared [`ConfigurationProperties::PREFIX`].
    fn bind(environment: &Environment) -> Result<Self, ConfigurationPropertiesError> {
        Self::bind_at(environment, Self::PREFIX)
    }

    /// Joins `prefix` and `segment` into a dotted property key.
    ///
    /// An empty prefix returns the segment unchanged, which keeps root-level
    /// bindings readable. Generated bindings use this helper so nested structs
    /// can extend the prefix they receive at runtime.
    fn property_key(prefix: &str, segment: &str) -> String {
        if prefix.is_empty() {
            segment.to_owned()
        } else {
            format!("{prefix}.{segment}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvironmentBuilder;

    struct ServerProperties {
        address: String,
        port: u16,
    }

    impl ConfigurationProperties for ServerProperties {
        const PREFIX: &'static str = "server";

        fn bind_at(
            environment: &Environment,
            prefix: &str,
        ) -> Result<Self, ConfigurationPropertiesError> {
            let address_key = Self::property_key(prefix, "address");
            let port_key = Self::property_key(prefix, "port");
            let address =
                environment
                    .get(&address_key)
                    .ok_or_else(|| ConfigurationPropertiesError::MissingProperty {
                        key: address_key.clone(),
                    })?;
            let port = environment
                .get(&port_key)
                .ok_or_else(|| ConfigurationPropertiesError::MissingProperty {
                    key: port_key.clone(),
                })?
                .parse::<u16>()
                .map_err(|_| ConfigurationPropertiesError::InvalidValue {
                    key: port_key.clone(),
                    value: environment.get_or(&port_key, String::new()),
                    expected: "u16",
                })?;
            Ok(Self {
                address: address.to_owned(),
                port,
            })
        }
    }

    #[test]
    fn binds_the_declared_prefix() {
        let environment = EnvironmentBuilder::new()
            .property("server.address", "0.0.0.0:8080")
            .property("server.port", "9090")
            .build();

        let properties = ServerProperties::bind(&environment).expect("bind server properties");

        assert_eq!(properties.address, "0.0.0.0:8080");
        assert_eq!(properties.port, 9090);
    }

    #[test]
    fn binds_an_explicit_prefix_and_reports_full_keys() {
        let environment = EnvironmentBuilder::new()
            .property("management.server.address", "127.0.0.1:9000")
            .property("management.server.port", "not-a-port")
            .build();

        let error = ServerProperties::bind_at(&environment, "management.server")
            .expect_err("reject a malformed port");

        assert_eq!(
            error,
            ConfigurationPropertiesError::InvalidValue {
                key: "management.server.port".to_owned(),
                value: "not-a-port".to_owned(),
                expected: "u16",
            }
        );
        assert_eq!(
            error.to_string(),
            "configuration property `management.server.port` must be `u16` but was `not-a-port`"
        );
    }

    #[test]
    fn reports_missing_properties_with_the_dotted_key() {
        let environment = EnvironmentBuilder::new()
            .property("server.address", "0.0.0.0:8080")
            .build();

        let error = ServerProperties::bind(&environment).expect_err("reject a missing port");

        assert_eq!(
            error,
            ConfigurationPropertiesError::MissingProperty {
                key: "server.port".to_owned(),
            }
        );
        assert_eq!(
            error.to_string(),
            "missing configuration property `server.port`"
        );
    }

    #[test]
    fn joins_property_keys_and_keeps_root_segments_bare() {
        assert_eq!(
            ServerProperties::property_key("app.pet", "name"),
            "app.pet.name"
        );
        assert_eq!(ServerProperties::property_key("", "name"), "name");
    }

    #[test]
    fn parses_relaxed_booleans_and_rejects_other_values() {
        for spelling in ["true", "1", "yes", "ON", " True "] {
            assert_eq!(
                parse_boolean("feature.enabled", spelling),
                Ok(true),
                "{spelling:?} must be accepted"
            );
        }
        for spelling in ["false", "0", "no", "Off", " FALSE "] {
            assert_eq!(
                parse_boolean("feature.enabled", spelling),
                Ok(false),
                "{spelling:?} must be accepted"
            );
        }
        assert_eq!(
            parse_boolean("feature.enabled", "maybe"),
            Err(ConfigurationPropertiesError::InvalidValue {
                key: "feature.enabled".to_owned(),
                value: "maybe".to_owned(),
                expected: "bool",
            })
        );
    }

    #[test]
    fn describes_object_expectations() {
        let error = ConfigurationPropertiesError::ExpectedObject {
            key: "app.pet.owner".to_owned(),
        };
        assert_eq!(
            error.to_string(),
            "configuration property `app.pet.owner` must be a table, not a single value"
        );
    }
}
