use parking_lot::RwLock;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// One `/actuator/info` entry: a leaf value or a nested object.
///
/// Nested objects mirror Spring Boot's `info.*` properties, so
/// `app.name = "petclinic"` is served as `{"app":{"name":"petclinic"}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum InfoEntry {
    /// Leaf value.
    Value(String),
    /// Nested entries sorted by key.
    Object(BTreeMap<String, InfoEntry>),
}

/// Error returned when an `/actuator/info` key cannot be stored.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum InfoError {
    #[error("info key `{0}` must not be empty and must not contain empty segments")]
    InvalidKey(String),
    #[error("info key `{0}` conflicts with an existing entry")]
    ConflictingKey(String),
}

/// Thread-safe registry backing `/actuator/info`.
#[derive(Clone)]
pub struct InfoRegistry {
    entries: Arc<RwLock<BTreeMap<String, InfoEntry>>>,
    started: Instant,
    start_time: Option<SystemTime>,
}

impl Default for InfoRegistry {
    fn default() -> Self {
        Self {
            entries: Arc::default(),
            started: Instant::now(),
            start_time: None,
        }
    }
}

impl InfoRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts one entry using a dotted key.
    ///
    /// Each segment of `key` between dots becomes a nested object; the last
    /// segment holds `value`. Segments are trimmed and must not be empty, and a
    /// key cannot overwrite an object with a value or traverse a value as if it
    /// were an object.
    pub fn insert(&self, key: &str, value: impl Into<String>) -> Result<(), InfoError> {
        let segments = key.split('.').map(str::trim).collect::<Vec<_>>();
        if segments.iter().any(|segment| segment.is_empty()) {
            return Err(InfoError::InvalidKey(key.to_owned()));
        }

        let mut entries = self.entries.write();
        insert_entry(&mut entries, &segments, value.into(), key)
    }

    /// Copies the current entry tree.
    pub fn snapshot(&self) -> BTreeMap<String, InfoEntry> {
        self.entries.read().clone()
    }

    /// Reports whether the registry has no user entries.
    ///
    /// The registry still serves the built-in `spring.*` section described by
    /// [`InfoRegistry::snapshot_with_spring`]; this only reports whether any
    /// application entry was added.
    pub fn is_empty(&self) -> bool {
        self.entries.read().is_empty()
    }

    /// Returns the instant recorded when the registry was created.
    pub fn started_at(&self) -> Instant {
        self.started
    }

    /// Returns how long the application has been running.
    pub fn uptime(&self) -> Duration {
        self.started.elapsed()
    }

    fn start_time(&self) -> SystemTime {
        self.start_time
            .unwrap_or_else(|| SystemTime::now() - self.uptime())
    }

    /// Copies the entry tree with the built-in `spring.*` section merged in.
    ///
    /// `spring.uptime` counts whole seconds since the registry was created,
    /// `spring.start-time` is an epoch timestamp in milliseconds derived from the
    /// same instant (so both stay consistent within one process), and
    /// `spring.profiles` lists the active profiles when the caller passes them.
    /// Application entries always win on conflict.
    pub fn snapshot_with_spring(&self, active_profiles: &[String]) -> BTreeMap<String, InfoEntry> {
        let mut snapshot = BTreeMap::new();
        snapshot.insert(
            "spring".to_owned(),
            InfoEntry::Object(BTreeMap::from([
                (
                    "uptime".to_owned(),
                    InfoEntry::Value(self.uptime().as_secs().to_string()),
                ),
                (
                    "start-time".to_owned(),
                    InfoEntry::Value(system_time_millis(self.start_time()).to_string()),
                ),
                (
                    "profiles".to_owned(),
                    InfoEntry::Value(active_profiles.join(",")),
                ),
            ])),
        );
        snapshot.extend(self.snapshot());
        snapshot
    }
}

/// Milliseconds between the Unix epoch and `time`, saturating at zero.
fn system_time_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn insert_entry(
    entries: &mut BTreeMap<String, InfoEntry>,
    segments: &[&str],
    value: String,
    key: &str,
) -> Result<(), InfoError> {
    let Some((head, tail)) = segments.split_first() else {
        return Err(InfoError::InvalidKey(key.to_owned()));
    };
    if tail.is_empty() {
        if matches!(entries.get(*head), Some(InfoEntry::Object(_))) {
            return Err(InfoError::ConflictingKey(key.to_owned()));
        }
        entries.insert((*head).to_owned(), InfoEntry::Value(value));
        return Ok(());
    }

    let entry = entries
        .entry((*head).to_owned())
        .or_insert_with(|| InfoEntry::Object(BTreeMap::new()));
    let InfoEntry::Object(children) = entry else {
        return Err(InfoError::ConflictingKey(key.to_owned()));
    };
    insert_entry(children, tail, value, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nests_dotted_keys_and_overwrites_leaf_values() {
        let info = InfoRegistry::new();
        info.insert("app.name", "petclinic").expect("insert name");
        info.insert("app.version", "0.1.0").expect("insert version");
        info.insert("app.name", "petclinic-rust")
            .expect("overwrite name");
        info.insert("java.vendor", "Linda").expect("insert vendor");

        let snapshot = info.snapshot();

        let app = match snapshot.get("app") {
            Some(InfoEntry::Object(children)) => children,
            other => panic!("expected nested app object, got {other:?}"),
        };
        assert_eq!(
            app.get("name"),
            Some(&InfoEntry::Value("petclinic-rust".to_owned()))
        );
        assert_eq!(
            app.get("version"),
            Some(&InfoEntry::Value("0.1.0".to_owned()))
        );
        assert_eq!(
            snapshot.get("java"),
            Some(&InfoEntry::Object(BTreeMap::from([(
                "vendor".to_owned(),
                InfoEntry::Value("Linda".to_owned())
            )])))
        );
    }

    #[test]
    fn trims_segments_and_starts_empty() {
        let info = InfoRegistry::new();
        assert!(info.is_empty());
        info.insert(" app . name ", "petclinic")
            .expect("insert trimmed key");
        assert!(!info.is_empty());
        assert_eq!(
            info.snapshot().get("app"),
            Some(&InfoEntry::Object(BTreeMap::from([(
                "name".to_owned(),
                InfoEntry::Value("petclinic".to_owned())
            )])))
        );
    }

    #[test]
    fn rejects_empty_segments() {
        let info = InfoRegistry::new();
        for key in ["", ".", "app.", ".app", "app..name", "   "] {
            assert!(
                matches!(info.insert(key, "value"), Err(InfoError::InvalidKey(_))),
                "expected {key:?} to be rejected"
            );
        }
        assert!(info.is_empty());
    }

    #[test]
    fn rejects_keys_that_conflict_with_existing_entries() {
        let info = InfoRegistry::new();
        info.insert("app.name", "petclinic").expect("insert name");
        assert_eq!(
            info.insert("app", "petclinic"),
            Err(InfoError::ConflictingKey("app".to_owned()))
        );

        info.insert("build", "2026").expect("insert leaf");
        assert_eq!(
            info.insert("build.number", "42"),
            Err(InfoError::ConflictingKey("build.number".to_owned()))
        );
        assert_eq!(
            info.snapshot().get("build"),
            Some(&InfoEntry::Value("2026".to_owned()))
        );
    }

    #[test]
    fn serves_spring_uptime_start_time_and_profiles() {
        let info = InfoRegistry::new();
        info.insert("app.name", "petclinic").expect("insert name");

        let snapshot = info.snapshot_with_spring(&["dev".to_owned(), "local".to_owned()]);

        let spring = match snapshot.get("spring") {
            Some(InfoEntry::Object(children)) => children,
            other => panic!("expected a spring object, got {other:?}"),
        };
        let uptime = match spring.get("uptime") {
            Some(InfoEntry::Value(uptime)) => uptime.parse::<u64>().expect("numeric uptime"),
            other => panic!("expected a numeric uptime, got {other:?}"),
        };
        assert!(uptime < 60, "a fresh registry reports less than a minute");
        let start_time = match spring.get("start-time") {
            Some(InfoEntry::Value(start_time)) => {
                start_time.parse::<u64>().expect("numeric start time")
            }
            other => panic!("expected a numeric start time, got {other:?}"),
        };
        let now = system_time_millis(SystemTime::now());
        assert!(start_time <= now);
        assert!(now - start_time < 60_000, "start time must be near now");
        assert_eq!(
            spring.get("profiles"),
            Some(&InfoEntry::Value("dev,local".to_owned()))
        );
        assert_eq!(snapshot.get("app"), info.snapshot().get("app"));
    }

    #[test]
    fn reports_an_empty_profile_list_without_profiles() {
        let info = InfoRegistry::new();
        let snapshot = info.snapshot_with_spring(&[]);
        let spring = match snapshot.get("spring") {
            Some(InfoEntry::Object(children)) => children,
            other => panic!("expected a spring object, got {other:?}"),
        };
        assert_eq!(
            spring.get("profiles"),
            Some(&InfoEntry::Value(String::new()))
        );
    }

    #[test]
    fn tracks_uptime_from_creation() {
        let info = InfoRegistry::new();
        assert!(info.uptime() < Duration::from_secs(1));
        assert!(info.started_at() <= Instant::now());
    }

    #[test]
    fn clones_share_the_same_registry() {
        let info = InfoRegistry::new();
        let clone = info.clone();
        clone.insert("app.name", "petclinic").expect("insert name");
        assert_eq!(info.snapshot(), clone.snapshot());
    }
}
