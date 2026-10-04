use std::env;

pub(super) fn read_property(name: &str) -> Option<String> {
    read_property_with(name, |key| env::var(key).ok())
}

pub(super) fn component_is_present(name: &str) -> bool {
    component_is_present_with(name, |key| env::var(key).ok())
}

fn read_property_with(
    name: &str,
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> Option<String> {
    lookup(name).or_else(|| {
        let normalized = normalize(name);
        let key = if normalized.starts_with("LINDA_") {
            normalized
        } else {
            format!("LINDA_{normalized}")
        };
        lookup(&key)
    })
}

fn component_is_present_with(name: &str, mut lookup: impl FnMut(&str) -> Option<String>) -> bool {
    let normalized_name = normalize(name);
    let marker_name = format!("LINDA_COMPONENT_{normalized_name}");
    lookup(&marker_name)
        .map(|value| {
            matches!(
                value.to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
        || lookup("LINDA_COMPONENTS")
            .map(|components| {
                components
                    .split(',')
                    .map(str::trim)
                    .any(|component| normalize(component) == normalized_name)
            })
            .unwrap_or(false)
}

fn normalize(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '.' | '-' => '_',
            other => other.to_ascii_uppercase(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{component_is_present_with, read_property_with};
    use std::collections::HashMap;

    #[test]
    fn property_lookup_checks_exact_then_normalized_environment_names() {
        let values = HashMap::from([
            ("feature.cache-mode".to_owned(), "exact".to_owned()),
            (
                "LINDA_FEATURE_CACHE_MODE".to_owned(),
                "normalized".to_owned(),
            ),
        ]);
        let exact = read_property_with("feature.cache-mode", |key| values.get(key).cloned());
        assert_eq!(exact.as_deref(), Some("exact"));

        let normalized = read_property_with("feature.cache-mode", |key| {
            if key == "LINDA_FEATURE_CACHE_MODE" {
                values.get(key).cloned()
            } else {
                None
            }
        });
        assert_eq!(normalized.as_deref(), Some("normalized"));
    }

    #[test]
    fn property_lookup_does_not_duplicate_linda_prefix() {
        let value = read_property_with("LINDA_FEATURE.CACHE", |key| {
            if key == "LINDA_FEATURE_CACHE" {
                Some("enabled".to_owned())
            } else {
                None
            }
        });
        assert_eq!(value.as_deref(), Some("enabled"));
    }

    #[test]
    fn component_marker_accepts_truthy_values_case_insensitively() {
        for value in ["1", "true", "yes", "on", "TRUE", "YeS"] {
            let present = component_is_present_with("my-component", |key| {
                if key == "LINDA_COMPONENT_MY_COMPONENT" {
                    Some(value.to_owned())
                } else {
                    None
                }
            });
            assert!(
                present,
                "expected `{value}` to mark the component as present"
            );
        }
    }

    #[test]
    fn component_list_matches_normalized_names() {
        let present = component_is_present_with("data-store", |key| {
            if key == "LINDA_COMPONENTS" {
                Some("cache, Data.Store".to_owned())
            } else {
                None
            }
        });
        assert!(present);
    }

    #[test]
    fn false_component_markers_do_not_hide_missing_components() {
        let present = component_is_present_with("cache", |key| match key {
            "LINDA_COMPONENT_CACHE" => Some("false".to_owned()),
            "LINDA_COMPONENTS" => Some("other".to_owned()),
            _ => None,
        });
        assert!(!present);
    }
}
