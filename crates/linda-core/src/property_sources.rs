//! Where the effective configuration comes from.
//!
//! `/actuator/env` mirrors Spring Boot's `propertySources`: every key is grouped
//! by the source that provided it, sources are listed with the highest
//! precedence first, each value carries its origin, and credential-shaped values
//! are masked. Linda keeps one merged environment rather than a stack of
//! property sources, so the grouping is built from the origin recorded while the
//! environment was assembled.
//!
//! The module is deliberately free of dependencies, like the rest of the
//! workspace: `Environment` records origins, this module groups and renders
//! them, and the actuator only serialises the result. Keeping the rules here
//! means `/actuator/env` and `/actuator/configprops` mask with exactly the same
//! markers, and it lets the tests at the bottom run against the real file.

use std::collections::BTreeMap;

/// Source reported for properties that came from `LINDA_*` variables.
pub const ENVIRONMENT_SOURCE: &str = "linda.environment";
/// Source reported for properties set in code with `EnvironmentBuilder::property`.
pub const PROGRAMMATIC_SOURCE: &str = "linda.programmatic";
/// Source reported for properties that came from a `.env` file.
pub const DOTENV_SOURCE: &str = ".env";
/// Source reported when the origin of a property could not be determined.
pub const UNKNOWN_SOURCE: &str = "unknown";
/// Replacement written instead of a credential-shaped value.
pub const MASKED_VALUE: &str = "****";

/// Markers that make a key look like a credential.
///
/// Masking is a safety net, not access control: the endpoints expose
/// configuration, so restrict them when the application holds values that do not
/// match these names.
const SENSITIVE_MARKERS: [&str; 6] = [
    "password",
    "secret",
    "token",
    "credential",
    "api-key",
    "private-key",
];

/// Whether a key looks like a credential and its value should be masked.
pub fn is_sensitive(key: &str) -> bool {
    let normalized = key.to_ascii_lowercase();
    SENSITIVE_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
}

/// The value to report for `key`, masked when it looks like a credential.
pub fn masked_value(key: &str, value: &str) -> String {
    if is_sensitive(key) {
        MASKED_VALUE.to_owned()
    } else {
        value.to_owned()
    }
}

/// One property as reported: the value and the source that provided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyValue {
    /// Effective value, or [`MASKED_VALUE`] when the key looks like a credential.
    pub value: String,
    /// Source that provided the winning value.
    pub origin: String,
}

/// Every property that came from one configuration source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PropertySource {
    /// Name of the source, such as `application-dev.toml`.
    pub name: String,
    /// Properties, ordered by key.
    pub properties: BTreeMap<String, PropertyValue>,
}

impl PropertySource {
    /// Number of properties in this source.
    pub fn len(&self) -> usize {
        self.properties.len()
    }

    /// Whether the source contributed no properties.
    pub fn is_empty(&self) -> bool {
        self.properties.is_empty()
    }
}

/// Effective configuration grouped by source, highest precedence first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PropertySources {
    sources: Vec<PropertySource>,
}

impl PropertySources {
    /// Sources in precedence order: the first one wins for a repeated key.
    pub fn sources(&self) -> &[PropertySource] {
        &self.sources
    }

    /// Whether no property was reported.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// Total number of properties across every source.
    pub fn total(&self) -> usize {
        self.sources.iter().map(PropertySource::len).sum()
    }

    /// Names of the sources, in precedence order.
    pub fn names(&self) -> Vec<&str> {
        self.sources
            .iter()
            .map(|source| source.name.as_str())
            .collect()
    }

    /// Looks up one source by name.
    pub fn source(&self, name: &str) -> Option<&PropertySource> {
        self.sources.iter().find(|source| source.name == name)
    }

    /// Looks up one property, whichever source provided it.
    pub fn get(&self, key: &str) -> Option<&PropertyValue> {
        self.sources
            .iter()
            .find_map(|source| source.properties.get(key))
    }

    /// Renders the payload of `/actuator/env` as JSON.
    ///
    /// The shape follows Spring Boot, with an extra `origin` per value so a key
    /// can be traced to the file or variable that decided it. Keys are written in
    /// sorted order, which makes the response stable across runs.
    pub fn to_json(&self, active_profiles: &[String]) -> String {
        let mut json = String::from("{\"activeProfiles\":[");
        for (index, profile) in active_profiles.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            push_json_string(&mut json, profile);
        }
        json.push_str("],\"propertySources\":[");
        for (index, source) in self.sources.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str("{\"name\":");
            push_json_string(&mut json, &source.name);
            json.push_str(",\"properties\":{");
            for (property_index, (key, value)) in source.properties.iter().enumerate() {
                if property_index > 0 {
                    json.push(',');
                }
                push_json_string(&mut json, key);
                json.push_str(":{\"value\":");
                push_json_string(&mut json, &value.value);
                json.push_str(",\"origin\":");
                push_json_string(&mut json, &value.origin);
                json.push('}');
            }
            json.push_str("}}");
        }
        json.push_str("]}");
        json
    }
}

/// Values as they are recorded, one layer per application of a source.
///
/// The builder appends every value it sees, so the last one recorded for a key
/// wins and the earlier ones stay available as the override chain. The type is
/// dependency-free and immutable once handed to an `Environment`, which keeps the
/// precedence rules in one place that can be tested on its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PropertyLayers {
    layers: BTreeMap<String, Vec<(String, String)>>,
    source_order: Vec<String>,
}

impl PropertyLayers {
    /// Creates a builder with no values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one value provided by `source`.
    ///
    /// The source moves to the end of the precedence order, because the last
    /// application of a source is the one that decides the effective value.
    pub fn record(&mut self, source: &str, key: impl Into<String>, value: impl Into<String>) {
        self.source_order.retain(|existing| existing != source);
        self.source_order.push(source.to_owned());
        self.layers
            .entry(key.into())
            .or_default()
            .push((source.to_owned(), value.into()));
    }

    /// Winning value per key: the last one recorded, in application order.
    pub fn winners(&self) -> BTreeMap<String, String> {
        self.layers
            .iter()
            .filter_map(|(key, values)| {
                values.last().map(|(_, value)| (key.clone(), value.clone()))
            })
            .collect()
    }

    /// Source that provided the winning value of `key`, when it is known.
    pub fn origin(&self, key: &str) -> Option<&str> {
        self.layers
            .get(key)
            .and_then(|values| values.last())
            .map(|(source, _)| source.as_str())
    }

    /// Every value a key received, lowest precedence first.
    pub fn history(&self, key: &str) -> &[(String, String)] {
        self.layers.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Sources in the order they were last applied, lowest precedence first.
    pub fn source_order(&self) -> &[String] {
        &self.source_order
    }

    /// Number of distinct keys, whether or not they were overridden.
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// Whether nothing has been recorded.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Groups every value by the source that provided it, highest precedence
    /// first, which is the view `/actuator/env` serves.
    pub fn property_sources(&self) -> PropertySources {
        let entries = self
            .layers
            .iter()
            .flat_map(|(key, values)| {
                values
                    .iter()
                    .map(move |(source, value)| (key.as_str(), value.as_str(), source.as_str()))
            })
            .collect::<Vec<_>>();
        let order = self
            .source_order
            .iter()
            .rev()
            .map(String::as_str)
            .collect::<Vec<_>>();
        collect(entries, &order)
    }
}

/// Groups `(key, value, origin)` entries into [`PropertySources`].
///
/// `order` lists the known sources with the highest precedence first; entries
/// whose origin is not in `order` land after those, sorted by name, and an empty
/// origin becomes [`UNKNOWN_SOURCE`](crate::UNKNOWN_SOURCE). Sources without properties are omitted, so
/// a configuration file that was loaded but contributed nothing does not appear.
pub fn collect<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>,
    order: &[&str],
) -> PropertySources {
    let mut grouped: BTreeMap<String, BTreeMap<String, PropertyValue>> = BTreeMap::new();
    for (key, value, origin) in entries {
        let source = if origin.is_empty() {
            UNKNOWN_SOURCE
        } else {
            origin
        };
        grouped.entry(source.to_owned()).or_default().insert(
            key.to_owned(),
            PropertyValue {
                value: masked_value(key, value),
                origin: source.to_owned(),
            },
        );
    }

    let mut names = grouped.keys().cloned().collect::<Vec<_>>();
    names.sort_by(|left, right| {
        let left_rank = order.iter().position(|name| name == left);
        let right_rank = order.iter().position(|name| name == right);
        match (left_rank, right_rank) {
            // Both known: the earlier position in `order` wins.
            (Some(left_rank), Some(right_rank)) => left_rank.cmp(&right_rank),
            // Known sources come before the ones Linda did not record.
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => left.cmp(right),
        }
    });

    PropertySources {
        sources: names
            .into_iter()
            .filter_map(|name| {
                let properties = grouped.remove(&name)?;
                Some(PropertySource { name, properties })
            })
            .collect(),
    }
}

/// Writes `value` as a JSON string, escaping what the format requires.
///
/// Values reach this function from configuration files, so control characters,
/// quotes, and backslashes have to be escaped; non-ASCII text is valid JSON and
/// is written as it comes.
/// Renders `value` as a JSON string literal, escapes included.
///
/// Endpoints that build a payload by hand use it instead of interpolating raw
/// text, so a property value or an error message containing quotes, backslashes,
/// or control characters cannot break the document.
pub fn json_string_literal(value: &str) -> String {
    let mut json = String::with_capacity(value.len() + 2);
    push_json_string(&mut json, value);
    json
}

pub(crate) fn push_json_string(json: &mut String, value: &str) {
    json.push('"');
    for character in value.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            '\u{08}' => json.push_str("\\b"),
            '\u{0C}' => json.push_str("\\f"),
            character if (character as u32) < 0x20 => {
                json.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => json.push(character),
        }
    }
    json.push('"');
}

#[cfg(test)]
mod tests {
    use super::{
        collect, is_sensitive, json_string_literal, masked_value, push_json_string, PropertyLayers,
        PropertySources, ENVIRONMENT_SOURCE, MASKED_VALUE, PROGRAMMATIC_SOURCE, UNKNOWN_SOURCE,
    };

    /// The order the actuator passes in: variables, then profile files in reverse
    /// application order, then the base file, then values set from code.
    const ORDER: [&str; 4] = [
        ENVIRONMENT_SOURCE,
        "application-dev.toml",
        "application.toml",
        PROGRAMMATIC_SOURCE,
    ];

    #[test]
    fn credential_shaped_keys_are_masked() {
        assert!(is_sensitive("database.password"));
        assert!(is_sensitive("auth.refresh-token"));
        assert!(is_sensitive("cloud.credentials"));
        assert!(is_sensitive("cloud.private-key"));
        assert!(is_sensitive("LINDA_DATABASE_PASSWORD"));
        assert!(!is_sensitive("server.address"));
        assert!(!is_sensitive("keyring.name"));
        assert_eq!(masked_value("database.password", "s3cret"), MASKED_VALUE);
        assert_eq!(
            masked_value("server.address", "0.0.0.0:8080"),
            "0.0.0.0:8080"
        );
    }

    #[test]
    fn sources_are_grouped_and_ordered_by_precedence() {
        let sources = collect(
            [
                ("server.address", "0.0.0.0:8080", "application.toml"),
                ("logging.level", "debug", "application-dev.toml"),
                ("database.url", "file.db", "application.toml"),
                ("server.address", "127.0.0.1:9090", ENVIRONMENT_SOURCE),
                ("extra", "1", "application-prod.toml"),
                ("value", "from code", PROGRAMMATIC_SOURCE),
                ("mystery", "?", ""),
            ],
            &ORDER,
        );

        assert_eq!(
            sources.names(),
            vec![
                ENVIRONMENT_SOURCE,
                "application-dev.toml",
                "application.toml",
                PROGRAMMATIC_SOURCE,
                // Sources outside `order` follow, sorted by name.
                "application-prod.toml",
                UNKNOWN_SOURCE,
            ]
        );
        assert_eq!(sources.total(), 7);
        assert_eq!(
            sources.get("server.address").expect("property").value,
            "127.0.0.1:9090"
        );
        assert_eq!(
            sources.get("server.address").expect("property").origin,
            ENVIRONMENT_SOURCE
        );
        assert_eq!(
            sources.get("mystery").expect("property").origin,
            UNKNOWN_SOURCE
        );
        assert!(!sources.is_empty());
    }

    #[test]
    fn empty_sources_are_omitted() {
        let sources = collect([("a", "1", "application.toml")], &ORDER);
        assert_eq!(sources.names(), vec!["application.toml"]);
        assert!(sources.source(ENVIRONMENT_SOURCE).is_none());
        assert!(PropertySources::default().is_empty());
        assert_eq!(PropertySources::default().total(), 0);
    }

    #[test]
    fn the_rendered_payload_matches_the_actuator_shape() {
        let sources = collect(
            [
                ("server.address", "0.0.0.0:8080", "application.toml"),
                ("database.password", "s3cret", "application-dev.toml"),
            ],
            &ORDER,
        );

        let json = sources.to_json(&["dev".to_owned()]);

        assert_eq!(
            json,
            "{\"activeProfiles\":[\"dev\"],\"propertySources\":[".to_owned()
                + "{\"name\":\"application-dev.toml\",\"properties\":{\"database.password\":"
                + "{\"value\":\"****\",\"origin\":\"application-dev.toml\"}}},"
                + "{\"name\":\"application.toml\",\"properties\":{\"server.address\":"
                + "{\"value\":\"0.0.0.0:8080\",\"origin\":\"application.toml\"}}}]}"
        );
        assert!(!json.contains("s3cret"));
    }

    #[test]
    fn the_rendered_payload_is_empty_without_properties() {
        let json = PropertySources::default().to_json(&[]);
        assert_eq!(json, "{\"activeProfiles\":[],\"propertySources\":[]}");
    }

    #[test]
    fn json_strings_escape_what_the_format_requires() {
        let mut json = String::new();
        push_json_string(&mut json, "quote\" backslash\\ newline\n tab\t bell\u{7}");
        assert_eq!(
            json,
            "\"quote\\\" backslash\\\\ newline\\n tab\\t bell\\u0007\""
        );

        let mut unicode = String::new();
        push_json_string(&mut unicode, "acentos: áéíóú ñü ✓");
        assert_eq!(unicode, "\"acentos: áéíóú ñü ✓\"");

        let sources = collect(
            [("application.name", "pet\"clinic\n", "application.toml")],
            &ORDER,
        );
        assert_eq!(
            sources.to_json(&[]),
            "{\"activeProfiles\":[],\"propertySources\":[{\"name\":\"application.toml\","
                .to_owned()
                + "\"properties\":{\"application.name\":{\"value\":\"pet\\\"clinic\\n\","
                + "\"origin\":\"application.toml\"}}}]}"
        );
    }

    /// Endpoints build payloads by hand, so the escaping helper is part of the
    /// contract they rely on.
    #[test]
    fn json_string_literal_quotes_and_escapes() {
        assert_eq!(json_string_literal("plain"), "\"plain\"");
        assert_eq!(
            json_string_literal("say \"hi\"\\now\n"),
            "\"say \\\"hi\\\"\\\\now\\n\""
        );
        assert_eq!(json_string_literal("\u{7}"), "\"\\u0007\"");
    }

    #[test]
    fn later_records_win_and_keep_the_override_chain() {
        let mut layers = PropertyLayers::new();
        assert!(layers.is_empty());
        layers.record("application.toml", "server.port", "8000");
        layers.record("application.toml", "database.url", "file.db");
        layers.record("application-dev.toml", "server.port", "8080");
        layers.record(ENVIRONMENT_SOURCE, "server.port", "9090");

        assert_eq!(layers.len(), 2);
        assert!(!layers.is_empty());
        assert_eq!(layers.winners()["server.port"], "9090");
        assert_eq!(layers.origin("server.port"), Some(ENVIRONMENT_SOURCE));
        assert_eq!(layers.origin("database.url"), Some("application.toml"));
        assert_eq!(layers.origin("absent"), None);
        assert_eq!(
            layers
                .history("server.port")
                .iter()
                .map(|(source, value)| (source.as_str(), value.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("application.toml", "8000"),
                ("application-dev.toml", "8080"),
                (ENVIRONMENT_SOURCE, "9090"),
            ]
        );
        assert!(layers.history("absent").is_empty());
        assert_eq!(
            layers.source_order(),
            &[
                "application.toml".to_owned(),
                "application-dev.toml".to_owned(),
                ENVIRONMENT_SOURCE.to_owned(),
            ]
        );
    }

    #[test]
    fn reapplying_a_source_moves_it_to_the_highest_precedence() {
        let mut layers = PropertyLayers::new();
        layers.record("application.toml", "a", "1");
        layers.record("application-dev.toml", "b", "2");
        layers.record("application.toml", "c", "3");

        assert_eq!(
            layers.source_order(),
            &[
                "application-dev.toml".to_owned(),
                "application.toml".to_owned()
            ]
        );
        assert_eq!(
            layers.property_sources().names(),
            vec!["application.toml", "application-dev.toml"]
        );
    }

    #[test]
    fn layers_render_every_source_with_its_own_masked_values() {
        let mut layers = PropertyLayers::new();
        layers.record("application.toml", "server.port", "8000");
        layers.record("application.toml", "database.password", "from-file");
        layers.record("application-dev.toml", "server.port", "8080");
        layers.record(ENVIRONMENT_SOURCE, "database.password", "from-environment");

        let sources = layers.property_sources();

        assert_eq!(
            sources.names(),
            vec![
                ENVIRONMENT_SOURCE,
                "application-dev.toml",
                "application.toml"
            ]
        );
        assert_eq!(sources.total(), 4);
        assert_eq!(sources.get("server.port").expect("port").value, "8080");
        assert_eq!(
            sources.get("server.port").expect("port").origin,
            "application-dev.toml"
        );
        let json = sources.to_json(&["dev".to_owned()]);
        assert!(!json.contains("from-file"));
        assert!(!json.contains("from-environment"));
        assert!(json.contains(
            "\"database.password\":{\"value\":\"****\",\"origin\":\"linda.environment\"}"
        ));
    }

    #[test]
    fn an_empty_layer_set_renders_the_empty_payload() {
        let layers = PropertyLayers::new();
        assert!(layers.property_sources().is_empty());
        assert_eq!(layers.winners().len(), 0);
        assert_eq!(
            layers.property_sources().to_json(&[]),
            "{\"activeProfiles\":[],\"propertySources\":[]}"
        );
    }
}
