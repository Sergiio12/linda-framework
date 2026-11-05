//! CNCF CloudEvents v1.0.2 Envelope, HTTP Binary/Structured Modes & Schema Compatibility
//! (`linda_core::cloud_events`).
//!
//! Pure-`std` implementation of the CNCF CloudEvents v1.0.2 specification:
//! - Structured Content Mode (`application/cloudevents+json`)
//! - Binary Content Mode (`ce-specversion`, `ce-id`, `ce-source`, `ce-type`, `ce-time`, `ce-subject`, `ce-dataschema`, `ce-traceparent`, `ce-tenantid`)
//! - Schema evolution compatibility registry (`Backward`, `Forward`, `Full`) preventing breaking event contract changes.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Canonical CloudEvents specification version (`"1.0"`).
pub const CLOUDEVENTS_SPEC_VERSION: &str = "1.0";

/// Validated reverse-DNS CloudEvents `type` attribute (e.g. `"dev.linda.orders.created.v1"`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CloudEventType(String);

impl CloudEventType {
    /// Parses a reverse-DNS event type containing at least two dot-separated segments (`[A-Za-z0-9_-]`).
    pub fn parse(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let trimmed = raw.as_ref().trim();
        let segs: Vec<&str> = trimmed.split('.').collect();
        if trimmed.len() > 128
            || segs.len() < 2
            || segs.iter().any(|s| {
                s.is_empty()
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
        {
            return Err(DomainError::validation(
                "cloudevents.invalid_type",
                format!(
                    "Invalid CloudEvents `type` `{trimmed}`: expected reverse-DNS segments (e.g. `dev.linda.orders.created`)"
                ),
            ));
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// Canonical string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Validated CNCF CloudEvents v1.0.2 event envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudEventEnvelope {
    pub id: String,
    pub source: String,
    pub event_type: CloudEventType,
    pub subject: Option<String>,
    pub time_rfc3339: Option<String>,
    pub dataschema: Option<String>,
    pub datacontenttype: String,
    pub traceparent: Option<String>,
    pub tenant_id: Option<String>,
    pub data_json: String,
}

impl CloudEventEnvelope {
    /// Creates a validated CloudEvents v1.0.2 envelope with `application/json` payload.
    pub fn new(
        id: impl Into<String>,
        source: impl Into<String>,
        event_type: CloudEventType,
        data_json: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let id = id.into().trim().to_owned();
        let source = source.into().trim().to_owned();
        let data_json = data_json.into().trim().to_owned();
        if id.is_empty() || id.len() > 128 || id.bytes().any(|b| b <= 0x20 || b > 0x7e) {
            return Err(DomainError::validation(
                "cloudevents.invalid_id",
                "CloudEvents `id` must be 1..=128 printable ASCII chars",
            ));
        }
        if source.is_empty() || source.len() > 256 || source.bytes().any(|b| b <= 0x20 || b > 0x7e)
        {
            return Err(DomainError::validation(
                "cloudevents.invalid_source",
                "CloudEvents `source` URI-reference must be 1..=256 printable ASCII chars",
            ));
        }
        let normalized_data = if data_json.is_empty() {
            "{}".to_owned()
        } else {
            data_json
        };
        Ok(Self {
            id,
            source,
            event_type,
            subject: None,
            time_rfc3339: None,
            dataschema: None,
            datacontenttype: "application/json".to_owned(),
            traceparent: None,
            tenant_id: None,
            data_json: normalized_data,
        })
    }

    /// Attaches optional `subject` context.
    #[must_use]
    pub fn with_subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into().trim().to_owned());
        self
    }

    /// Attaches optional RFC 3339 timestamp (`"2026-10-29T12:00:00Z"`).
    #[must_use]
    pub fn with_time_rfc3339(mut self, ts: impl Into<String>) -> Self {
        self.time_rfc3339 = Some(ts.into().trim().to_owned());
        self
    }

    /// Attaches W3C `traceparent` and multi-tenant `tenantid` CloudEvents extensions.
    #[must_use]
    pub fn with_trace_and_tenant(
        mut self,
        traceparent: Option<String>,
        tenant_id: Option<String>,
    ) -> Self {
        self.traceparent = traceparent;
        self.tenant_id = tenant_id;
        self
    }

    /// Serializes the envelope in **CloudEvents Structured Content Mode** (`application/cloudevents+json`).
    #[must_use]
    pub fn to_structured_json(&self) -> String {
        let mut fields = vec![
            format!("\"specversion\":\"{}\"", CLOUDEVENTS_SPEC_VERSION),
            format!("\"id\":\"{}\"", json_escape(&self.id)),
            format!("\"source\":\"{}\"", json_escape(&self.source)),
            format!("\"type\":\"{}\"", json_escape(self.event_type.as_str())),
            format!(
                "\"datacontenttype\":\"{}\"",
                json_escape(&self.datacontenttype)
            ),
        ];
        if let Some(sub) = &self.subject {
            fields.push(format!("\"subject\":\"{}\"", json_escape(sub)));
        }
        if let Some(ts) = &self.time_rfc3339 {
            fields.push(format!("\"time\":\"{}\"", json_escape(ts)));
        }
        if let Some(ds) = &self.dataschema {
            fields.push(format!("\"dataschema\":\"{}\"", json_escape(ds)));
        }
        if let Some(tp) = &self.traceparent {
            fields.push(format!("\"traceparent\":\"{}\"", json_escape(tp)));
        }
        if let Some(tid) = &self.tenant_id {
            fields.push(format!("\"tenantid\":\"{}\"", json_escape(tid)));
        }
        fields.push(format!("\"data\":{}", self.data_json));
        format!("{{{}}}", fields.join(","))
    }

    /// Renders HTTP **Binary Content Mode** headers (`ce-*` + `content-type`).
    #[must_use]
    pub fn to_binary_http_headers(&self) -> BTreeMap<String, String> {
        let mut h = BTreeMap::new();
        h.insert(
            "ce-specversion".to_owned(),
            CLOUDEVENTS_SPEC_VERSION.to_owned(),
        );
        h.insert("ce-id".to_owned(), self.id.clone());
        h.insert("ce-source".to_owned(), self.source.clone());
        h.insert("ce-type".to_owned(), self.event_type.as_str().to_owned());
        h.insert("content-type".to_owned(), self.datacontenttype.clone());
        if let Some(sub) = &self.subject {
            h.insert("ce-subject".to_owned(), sub.clone());
        }
        if let Some(ts) = &self.time_rfc3339 {
            h.insert("ce-time".to_owned(), ts.clone());
        }
        if let Some(ds) = &self.dataschema {
            h.insert("ce-dataschema".to_owned(), ds.clone());
        }
        if let Some(tp) = &self.traceparent {
            h.insert("ce-traceparent".to_owned(), tp.clone());
        }
        if let Some(tid) = &self.tenant_id {
            h.insert("ce-tenantid".to_owned(), tid.clone());
        }
        h
    }

    /// Reconstructs a [`CloudEventEnvelope`] from lowercase HTTP Binary-mode headers + payload.
    pub fn from_binary_http_headers(
        headers_lower: &BTreeMap<String, String>,
        body_json: &str,
    ) -> Result<Self, DomainError> {
        let spec = headers_lower
            .get("ce-specversion")
            .map(String::as_str)
            .unwrap_or("");
        if spec != CLOUDEVENTS_SPEC_VERSION {
            return Err(DomainError::validation(
                "cloudevents.unsupported_specversion",
                format!("Unsupported or missing `ce-specversion` `{spec}` (expected `1.0`)"),
            ));
        }
        let id = headers_lower.get("ce-id").ok_or_else(|| {
            DomainError::validation("cloudevents.missing_id", "Missing required `ce-id` header")
        })?;
        let source = headers_lower.get("ce-source").ok_or_else(|| {
            DomainError::validation(
                "cloudevents.missing_source",
                "Missing required `ce-source` header",
            )
        })?;
        let raw_type = headers_lower.get("ce-type").ok_or_else(|| {
            DomainError::validation(
                "cloudevents.missing_type",
                "Missing required `ce-type` header",
            )
        })?;
        let event_type = CloudEventType::parse(raw_type)?;

        let mut env = Self::new(id, source, event_type, body_json)?;
        if let Some(ct) = headers_lower.get("content-type") {
            env.datacontenttype = ct.clone();
        }
        env.subject = headers_lower.get("ce-subject").cloned();
        env.time_rfc3339 = headers_lower.get("ce-time").cloned();
        env.dataschema = headers_lower.get("ce-dataschema").cloned();
        env.traceparent = headers_lower.get("ce-traceparent").cloned();
        env.tenant_id = headers_lower.get("ce-tenantid").cloned();
        Ok(env)
    }
}

/// Schema compatibility rule enforced across versions of an event contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchemaCompatibilityMode {
    /// New producers may add optional fields, and MUST NOT drop previously required fields
    /// or add new mandatory fields unknown to older payloads without defaults.
    #[default]
    Backward,
    /// Consumers tolerate added fields; producers cannot remove existing fields.
    Forward,
    /// Both backward and forward compatible (only optional field additions permitted;
    /// required field set must remain invariant after v1).
    Full,
}

/// Versioned field descriptor registered in [`InMemoryEventSchemaRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSchemaVersion {
    pub version: u32,
    pub required_fields: BTreeSet<String>,
    pub optional_fields: BTreeSet<String>,
}

type SchemaMap = BTreeMap<String, Vec<EventSchemaVersion>>;

/// Thread-safe schema registry validating CloudEvents contract evolution.
#[derive(Debug, Default)]
pub struct InMemoryEventSchemaRegistry {
    mode: SchemaCompatibilityMode,
    schemas: RwLock<SchemaMap>,
}

impl InMemoryEventSchemaRegistry {
    /// Creates a registry with the specified [`SchemaCompatibilityMode`].
    #[must_use]
    pub fn new(mode: SchemaCompatibilityMode) -> Self {
        Self {
            mode,
            schemas: RwLock::new(BTreeMap::new()),
        }
    }

    /// Registers the next monotonic schema version for `event_type`, rejecting breaking evolutions.
    pub fn register_version(
        &self,
        event_type: &CloudEventType,
        required: &[&str],
        optional: &[&str],
    ) -> Result<u32, DomainError> {
        let req_set: BTreeSet<String> = required.iter().map(|s| (*s).trim().to_owned()).collect();
        let opt_set: BTreeSet<String> = optional.iter().map(|s| (*s).trim().to_owned()).collect();
        if req_set.iter().any(String::is_empty) || opt_set.iter().any(String::is_empty) {
            return Err(DomainError::validation(
                "cloudevents.empty_field_name",
                "Event schema field names must not be empty",
            ));
        }

        let mut guard = self
            .schemas
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let history = guard.entry(event_type.as_str().to_owned()).or_default();

        if let Some(prev) = history.last() {
            let prev_all: BTreeSet<&String> = prev
                .required_fields
                .iter()
                .chain(&prev.optional_fields)
                .collect();
            let next_all: BTreeSet<&String> = req_set.iter().chain(&opt_set).collect();

            // Removing any previously published field breaks consumers in Forward & Full modes
            // and removing a required field breaks Backward mode as well:
            for removed_req in prev.required_fields.difference(&req_set) {
                if !opt_set.contains(removed_req) || self.mode != SchemaCompatibilityMode::Backward
                {
                    return Err(DomainError::conflict(
                        "cloudevents.incompatible_schema",
                        format!(
                            "Incompatible schema evolution for `{}`: cannot remove required field `{removed_req}` under {:?}",
                            event_type.as_str(),
                            self.mode
                        ),
                    ));
                }
            }
            if matches!(
                self.mode,
                SchemaCompatibilityMode::Forward | SchemaCompatibilityMode::Full
            ) {
                for field in &prev_all {
                    if !next_all.contains(field) {
                        return Err(DomainError::conflict(
                            "cloudevents.incompatible_schema",
                            format!(
                                "Incompatible schema evolution for `{}`: removed field `{field}` under {:?}",
                                event_type.as_str(),
                                self.mode
                            ),
                        ));
                    }
                }
            }
            if matches!(
                self.mode,
                SchemaCompatibilityMode::Backward | SchemaCompatibilityMode::Full
            ) {
                if let Some(added_req) = req_set.difference(&prev.required_fields).next() {
                    return Err(DomainError::conflict(
                        "cloudevents.incompatible_schema",
                        format!(
                            "Incompatible schema evolution for `{}`: new mandatory field `{added_req}` breaks {:?} compatibility",
                            event_type.as_str(),
                            self.mode
                        ),
                    ));
                }
            }
        }

        let next_ver = u32::try_from(history.len() + 1).unwrap_or(u32::MAX);
        history.push(EventSchemaVersion {
            version: next_ver,
            required_fields: req_set,
            optional_fields: opt_set,
        });
        Ok(next_ver)
    }
}

fn json_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_cloudevents_v1_binary_headers_and_structured_json() {
        let ev_type = CloudEventType::parse("dev.linda.orders.placed.v1").unwrap();
        let env = CloudEventEnvelope::new(
            "evt-2026-0001",
            "/services/orders",
            ev_type,
            r#"{"orderId":42,"total":99.5}"#,
        )
        .unwrap()
        .with_subject("orders/42")
        .with_time_rfc3339("2026-10-29T12:00:00Z")
        .with_trace_and_tenant(
            Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_owned()),
            Some("acme".to_owned()),
        );

        let structured = env.to_structured_json();
        assert!(structured.contains("\"specversion\":\"1.0\""));
        assert!(structured.contains("\"tenantid\":\"acme\""));

        let headers = env.to_binary_http_headers();
        let decoded =
            CloudEventEnvelope::from_binary_http_headers(&headers, &env.data_json).unwrap();
        assert_eq!(decoded, env);
        assert!(CloudEventType::parse("invalid_no_dots").is_err());
    }

    #[test]
    fn enforces_full_schema_compatibility_allowing_optional_additions_and_blocking_breaking_changes(
    ) {
        let reg = InMemoryEventSchemaRegistry::new(SchemaCompatibilityMode::Full);
        let ev_type = CloudEventType::parse("dev.linda.billing.invoiced").unwrap();

        assert_eq!(
            reg.register_version(&ev_type, &["invoice_id", "amount_cents"], &["memo"])
                .unwrap(),
            1
        );
        // Adding an optional field `currency` is Full-compatible -> v2:
        assert_eq!(
            reg.register_version(
                &ev_type,
                &["invoice_id", "amount_cents"],
                &["memo", "currency"]
            )
            .unwrap(),
            2
        );
        // Adding a new REQUIRED field breaks Backward/Full compatibility:
        assert!(reg
            .register_version(
                &ev_type,
                &["invoice_id", "amount_cents", "tax_id"],
                &["memo", "currency"]
            )
            .is_err());
        // Dropping an optional field breaks Forward/Full compatibility:
        assert!(reg
            .register_version(&ev_type, &["invoice_id", "amount_cents"], &["currency"])
            .is_err());
    }
}
