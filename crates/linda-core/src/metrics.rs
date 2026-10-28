//! Metrics: counters, gauges, histograms, and the tags that tell their series apart.
//!
//! A metric is a **name plus a set of tags**, the way it is in Micrometer: the
//! sample behind `linda_http_requests_total` is not one number but one per
//! combination of the tags it carries (`method`, `uri`, `status`), and the
//! registry keeps them apart so a reader can ask for a slice:
//!
//! ```rust
//! # use linda_core::metrics::MetricsRegistry;
//! let metrics = MetricsRegistry::new();
//! metrics.increment_with("linda_requests_total", [("route", "/pets")])?;
//! metrics.increment_with("linda_requests_total", [("route", "/pets")])?;
//! metrics.increment_with("linda_requests_total", [("route", "/pets/:id")])?;
//! # let filtered = metrics
//! #     .metric_with("linda_requests_total", &[("route".to_owned(), "/pets".to_owned())])
//! #     .expect("the filtered series");
//! # assert_eq!(filtered.measurements[0].value, 2.0);
//! # Ok::<(), linda_core::metrics::MetricError>(())
//! ```
//!
//! Asking for a metric **without** filters aggregates every series of that name
//! (counters and histograms are summed, gauges too — a single series is the common
//! case and the sum is what an unfiltered read means), and the document carries
//! `availableTags`: which tags the matching series carry and which values each of
//! them has taken. That is what makes `/actuator/metrics/{name}?tag=…` a drill-down
//! instead of a guess, and it is the shape Spring Boot publishes.
//!
//! Tags are validated where they enter — a key has to be a Prometheus label name, a
//! value cannot carry control characters, and the same key twice in one measurement
//! is refused instead of silently keeping the last one — so the exposition format
//! can be rendered from the registry without escaping surprises (#[`render_prometheus`]).
//! The `?tag=key:value` syntax of the management endpoint is parsed by
//! [`parse_metric_tags`], which lives here so its rules are tested next to the
//! registry they filter rather than in the web layer that forwards them.
//!
//! [`render_prometheus`]: MetricsRegistry::render_prometheus

use crate::{json_string_literal, Environment};
use parking_lot::RwLock;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;

const DEFAULT_HISTOGRAM_BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

/// Query parameter the metrics endpoint reads its filters from.
pub const TAG_PARAMETER: &str = "tag";

/// Property prefix every metrics setting lives under.
pub const METRICS_PREFIX: &str = "management.metrics";
/// Prefix of the tags every metric of the application carries.
pub const COMMON_TAGS_PREFIX: &str = "management.metrics.tags.";
/// Property that sets how many route templates the HTTP metrics label with.
pub const MAX_URI_TAGS_PROPERTY: &str = "management.metrics.web.server.max-uri-tags";
/// How many distinct route templates the HTTP metrics tag by default, which is
/// Spring Boot's default for that property.
pub const DEFAULT_MAX_URI_TAGS: usize = 100;

/// Metric type recorded by the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricKind {
    /// Monotonically increasing counter.
    Counter,
    /// Point-in-time value.
    Gauge,
    /// Cumulative bucket distribution.
    Histogram,
}

impl MetricKind {
    /// Name of the kind, as `/actuator/metrics` and the Prometheus `# TYPE` line
    /// spell it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Counter => "counter",
            Self::Gauge => "gauge",
            Self::Histogram => "histogram",
        }
    }
}

#[derive(Debug, Clone)]
struct HistogramValue {
    bounds: Vec<f64>,
    bucket_counts: Vec<u64>,
    count: u64,
    sum: f64,
    max: f64,
    created: Instant,
}

impl HistogramValue {
    fn new(bounds: &[f64]) -> Self {
        Self {
            bounds: bounds.to_vec(),
            bucket_counts: vec![0; bounds.len()],
            count: 0,
            sum: 0.0,
            max: f64::NEG_INFINITY,
            created: Instant::now(),
        }
    }

    /// Largest observation, or `0.0` when nothing was observed yet.
    ///
    /// Histograms start at negative infinity so negative observations are
    /// reported correctly, and JSON cannot carry an infinite number.
    #[allow(dead_code)]
    fn maximum(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.max
        }
    }

    /// Cumulative buckets followed by the `+Inf` overflow bucket.
    #[allow(dead_code)]
    fn snapshot_buckets(&self) -> Vec<MetricBucket> {
        let mut buckets = self
            .bounds
            .iter()
            .zip(&self.bucket_counts)
            .map(|(bound, count)| MetricBucket {
                le: Some(*bound),
                count: *count,
            })
            .collect::<Vec<_>>();
        buckets.push(MetricBucket {
            le: None,
            count: self.count,
        });
        buckets
    }

    fn observe(&mut self, name: &str, value: f64) -> Result<(), MetricError> {
        let sum = self.sum + value;
        if !sum.is_finite() {
            return Err(MetricError::HistogramSumOverflow(name.to_owned()));
        }

        for (count, bound) in self.bucket_counts.iter_mut().zip(&self.bounds) {
            if value <= *bound {
                *count = count.saturating_add(1);
            }
        }
        self.count = self.count.saturating_add(1);
        self.sum = sum;
        self.max = self.max.max(value);
        Ok(())
    }
}

#[derive(Debug, Clone)]
enum MetricValue {
    Counter(u64),
    Gauge(f64),
    Histogram(HistogramValue),
}

impl MetricValue {
    fn kind(&self) -> MetricKind {
        match self {
            Self::Counter(_) => MetricKind::Counter,
            Self::Gauge(_) => MetricKind::Gauge,
            Self::Histogram(_) => MetricKind::Histogram,
        }
    }
}

/// One metric name plus the tags that tell its series apart.
///
/// The tags are sorted by key and hold no duplicates, so two measurements that name
/// the same series produce the same key whatever order they wrote their tags in —
/// and a `BTreeMap` of these keeps the registry, the documents, and the exposition
/// output in one predictable order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct MetricKey {
    name: String,
    tags: Vec<(String, String)>,
}

impl MetricKey {
    fn new(name: &str, tags: Vec<(String, String)>) -> Self {
        Self {
            name: name.to_owned(),
            tags,
        }
    }

    /// Whether this series carries every tag of `filter`.
    fn matches(&self, filter: &[(String, String)]) -> bool {
        filter.iter().all(|(key, value)| {
            self.tags
                .iter()
                .any(|(own_key, own_value)| own_key == key && own_value == value)
        })
    }
}

/// One boundary of a histogram snapshot.
///
/// `le = None` marks the `+Inf` overflow bucket, which JSON cannot express as a
/// number.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricBucket {
    pub le: Option<f64>,
    pub count: u64,
}

/// One measurement of a metric snapshot.
///
/// Statistic names follow Spring Boot: `COUNT`, `VALUE`, `TOTAL_TIME`, and `MAX`.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricMeasurement {
    pub statistic: &'static str,
    pub value: f64,
}

/// The tag of a metric and every value it has taken, as `/actuator/metrics/{name}`
/// publishes them.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricAvailableTag {
    pub tag: String,
    pub values: Vec<String>,
}

/// JSON-friendly view of one registered metric, aggregated over its series.
///
/// The document is written by [`MetricSnapshot::to_json`] instead of by a
/// serializer: this crate carries no serialization dependency, and the shape is
/// small enough that building it by hand is what the rest of Linda's documents do.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricSnapshot {
    pub name: String,
    pub kind: MetricKind,
    pub measurements: Vec<MetricMeasurement>,
    pub buckets: Vec<MetricBucket>,
    /// Which tags the aggregated series carry and which values each took.
    pub available_tags: Vec<MetricAvailableTag>,
}

impl MetricSnapshot {
    /// The document this snapshot publishes.
    ///
    /// `availableTags` only appears when the metric is tagged, so an untagged
    /// metric reads exactly as it did before tags existed.
    pub fn to_json(&self) -> String {
        let mut json = String::with_capacity(256);
        json.push_str("{\"name\":");
        json.push_str(&json_string_literal(&self.name));
        json.push_str(",\"kind\":");
        json.push_str(&json_string_literal(self.kind.as_str()));
        json.push_str(",\"measurements\":[");
        for (index, measurement) in self.measurements.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str("{\"statistic\":");
            json.push_str(&json_string_literal(measurement.statistic));
            json.push_str(",\"value\":");
            push_json_number(&mut json, measurement.value);
            json.push('}');
        }
        json.push(']');
        if !self.buckets.is_empty() {
            json.push_str(",\"buckets\":[");
            for (index, bucket) in self.buckets.iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json.push('{');
                if let Some(le) = bucket.le {
                    json.push_str("\"le\":");
                    push_json_number(&mut json, le);
                    json.push(',');
                }
                json.push_str("\"count\":");
                json.push_str(&bucket.count.to_string());
                json.push('}');
            }
            json.push(']');
        }
        if !self.available_tags.is_empty() {
            json.push_str(",\"availableTags\":[");
            for (index, tag) in self.available_tags.iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json.push_str("{\"tag\":");
                json.push_str(&json_string_literal(&tag.tag));
                json.push_str(",\"values\":[");
                for (value_index, value) in tag.values.iter().enumerate() {
                    if value_index > 0 {
                        json.push(',');
                    }
                    json.push_str(&json_string_literal(value));
                }
                json.push_str("]}");
            }
            json.push(']');
        }
        json.push('}');
        json
    }
}

/// Thread-safe metric registry: counters, gauges, and histograms, each keyed by
/// its name and tags.
#[derive(Clone, Default)]
pub struct MetricsRegistry {
    metrics: Arc<RwLock<BTreeMap<MetricKey, MetricValue>>>,
    /// Tags every measurement carries unless it names them itself — Spring Boot's
    /// `management.metrics.tags.*`, which is how a deployment tells two instances or
    /// two regions apart without touching the code.
    common_tags: Arc<Vec<(String, String)>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same registry with `tags` applied to every measurement.
    ///
    /// A common tag is added to a series unless the measurement names that key
    /// itself, so an explicit tag wins — which is the rule Micrometer applies. The
    /// settings are part of the registry, so they are set before the first
    /// measurement: series already recorded keep the labels they were stored with.
    pub fn with_common_tags<K, V, I>(mut self, tags: I) -> Result<Self, MetricError>
    where
        K: Into<String>,
        V: Into<String>,
        I: IntoIterator<Item = (K, V)>,
    {
        let common = normalize_tags(tags)?;
        self.common_tags = Arc::new(common);
        Ok(self)
    }

    /// The tags every measurement of this registry carries.
    pub fn common_tags(&self) -> &[(String, String)] {
        &self.common_tags
    }

    /// Increments a named counter by one.
    pub fn increment(&self, name: &str) -> Result<u64, MetricError> {
        self.add(name, 1)
    }

    /// Increments one series of a named counter by one.
    pub fn increment_with<K, V, I>(&self, name: &str, tags: I) -> Result<u64, MetricError>
    where
        K: Into<String>,
        V: Into<String>,
        I: IntoIterator<Item = (K, V)>,
    {
        self.add_with(name, 1, tags)
    }

    /// Adds an amount to a named counter.
    pub fn add(&self, name: &str, amount: u64) -> Result<u64, MetricError> {
        self.add_with(name, amount, std::iter::empty::<(&str, &str)>())
    }

    /// Adds an amount to one series of a named counter.
    ///
    /// The same name must stay a counter: a tag combination that does not exist
    /// yet is created, and one that exists keeps counting.
    ///
    /// Cardinality is unbounded: each distinct tag set creates a new series that
    /// lives for the lifetime of the registry. Tag values coming from untrusted
    /// or high-cardinality input (user ids, request ids) will grow memory
    /// without limit; keep tag values to a small, fixed set.
    pub fn add_with<K, V, I>(&self, name: &str, amount: u64, tags: I) -> Result<u64, MetricError>
    where
        K: Into<String>,
        V: Into<String>,
        I: IntoIterator<Item = (K, V)>,
    {
        validate_name(name)?;
        let key = MetricKey::new(name, self.merged_tags(normalize_tags(tags)?));
        let mut metrics = self.metrics.write();
        match kind_of(&metrics, name) {
            Some(MetricKind::Counter) => {
                let entry = metrics.entry(key).or_insert(MetricValue::Counter(0));
                match entry {
                    MetricValue::Counter(current) => {
                        *current = current.saturating_add(amount);
                        Ok(*current)
                    }
                    _ => Err(MetricError::TypeConflict(name.to_owned())),
                }
            }
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Counter)?;
                metrics.insert(key, MetricValue::Counter(amount));
                Ok(amount)
            }
        }
    }

    pub fn register_http_metrics(
        &self,
        requests_counter: &str,
        request_duration: &str,
    ) -> Result<(), MetricError> {
        validate_name(requests_counter)?;
        validate_name(request_duration)?;
        let mut metrics = self.metrics.write();
        let counter_exists = match kind_of(&metrics, requests_counter) {
            Some(MetricKind::Counter) => true,
            Some(_) => return Err(MetricError::TypeConflict(requests_counter.to_owned())),
            None => false,
        };
        let histogram_exists = match kind_of(&metrics, request_duration) {
            Some(MetricKind::Histogram) => true,
            Some(_) => return Err(MetricError::TypeConflict(request_duration.to_owned())),
            None => false,
        };

        if !counter_exists {
            ensure_name_available(&metrics, requests_counter, MetricKind::Counter)?;
        }
        if !histogram_exists {
            ensure_name_available(&metrics, request_duration, MetricKind::Histogram)?;
        }
        if !counter_exists
            && !histogram_exists
            && sample_names_overlap(
                &sample_names(requests_counter, MetricKind::Counter),
                &sample_names(request_duration, MetricKind::Histogram),
            )
        {
            return Err(MetricError::NameConflict(request_duration.to_owned()));
        }

        if !counter_exists {
            metrics.insert(
                MetricKey::new(requests_counter, Vec::new()),
                MetricValue::Counter(0),
            );
        }
        if !histogram_exists {
            metrics.insert(
                MetricKey::new(request_duration, Vec::new()),
                MetricValue::Histogram(HistogramValue::new(&DEFAULT_HISTOGRAM_BUCKETS)),
            );
        }
        Ok(())
    }

    /// Sets a named gauge to a finite value.
    pub fn set_gauge(&self, name: &str, value: f64) -> Result<(), MetricError> {
        self.set_gauge_with(name, value, std::iter::empty::<(&str, &str)>())
    }

    /// Sets one series of a named gauge to a finite value.
    pub fn set_gauge_with<K, V, I>(
        &self,
        name: &str,
        value: f64,
        tags: I,
    ) -> Result<(), MetricError>
    where
        K: Into<String>,
        V: Into<String>,
        I: IntoIterator<Item = (K, V)>,
    {
        validate_name(name)?;
        if !value.is_finite() {
            return Err(MetricError::NonFiniteGauge(name.to_owned()));
        }
        let key = MetricKey::new(name, self.merged_tags(normalize_tags(tags)?));
        let mut metrics = self.metrics.write();
        match kind_of(&metrics, name) {
            Some(MetricKind::Gauge) => {
                metrics.insert(key, MetricValue::Gauge(value));
                Ok(())
            }
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Gauge)?;
                metrics.insert(key, MetricValue::Gauge(value));
                Ok(())
            }
        }
    }

    /// Registers a histogram with finite, strictly increasing bucket boundaries.
    ///
    /// Call this before the first [`MetricsRegistry::observe`] to choose custom
    /// buckets. An empty boundary list is valid and emits only the `+Inf` bucket.
    /// Boundaries belong to the **name**: every series of it shares them, so a
    /// histogram observed with new tags inherits the boundaries already chosen.
    pub fn register_histogram<I>(&self, name: &str, bounds: I) -> Result<(), MetricError>
    where
        I: IntoIterator<Item = f64>,
    {
        self.register_histogram_with(name, bounds, std::iter::empty::<(&str, &str)>())
    }

    /// [`MetricsRegistry::register_histogram`] for one series of the name.
    pub fn register_histogram_with<I, K, V, T>(
        &self,
        name: &str,
        bounds: I,
        tags: T,
    ) -> Result<(), MetricError>
    where
        I: IntoIterator<Item = f64>,
        K: Into<String>,
        V: Into<String>,
        T: IntoIterator<Item = (K, V)>,
    {
        validate_name(name)?;
        let bounds: Vec<f64> = bounds.into_iter().collect();
        if bounds.iter().any(|bound| !bound.is_finite())
            || bounds.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(MetricError::InvalidHistogramBuckets(name.to_owned()));
        }

        let key = MetricKey::new(name, self.merged_tags(normalize_tags(tags)?));
        let mut metrics = self.metrics.write();
        match kind_of(&metrics, name) {
            Some(MetricKind::Histogram) => Err(MetricError::AlreadyRegistered(name.to_owned())),
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Histogram)?;
                metrics.insert(key, MetricValue::Histogram(HistogramValue::new(&bounds)));
                Ok(())
            }
        }
    }

    /// Records a finite observation in a Prometheus histogram.
    ///
    /// Histograms use the standard boundaries `0.005`, `0.01`, `0.025`, `0.05`,
    /// `0.1`, `0.25`, `0.5`, `1`, `2.5`, `5`, and `10` unless a custom histogram
    /// was registered first. Bucket counts are cumulative and a `+Inf` bucket is
    /// always emitted. The histogram sum must remain finite.
    pub fn observe(&self, name: &str, value: f64) -> Result<(), MetricError> {
        self.observe_with(name, value, std::iter::empty::<(&str, &str)>())
    }

    /// Records a finite observation in one series of a named histogram.
    pub fn observe_with<K, V, I>(&self, name: &str, value: f64, tags: I) -> Result<(), MetricError>
    where
        K: Into<String>,
        V: Into<String>,
        I: IntoIterator<Item = (K, V)>,
    {
        validate_name(name)?;
        if !value.is_finite() {
            return Err(MetricError::NonFiniteObservation(name.to_owned()));
        }
        let key = MetricKey::new(name, self.merged_tags(normalize_tags(tags)?));
        let mut metrics = self.metrics.write();
        match kind_of(&metrics, name) {
            Some(MetricKind::Histogram) => {
                let bounds = histogram_bounds(&metrics, name).unwrap_or_default();
                let entry = metrics
                    .entry(key)
                    .or_insert_with(|| MetricValue::Histogram(HistogramValue::new(&bounds)));
                match entry {
                    MetricValue::Histogram(histogram) => histogram.observe(name, value),
                    _ => Err(MetricError::TypeConflict(name.to_owned())),
                }
            }
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Histogram)?;
                let mut histogram = HistogramValue::new(&DEFAULT_HISTOGRAM_BUCKETS);
                histogram.observe(name, value)?;
                metrics.insert(key, MetricValue::Histogram(histogram));
                Ok(())
            }
        }
    }

    /// Returns every registered metric name in sorted order.
    ///
    /// A name appears once however many tag combinations it carries: the list is
    /// what `/actuator/metrics` publishes, and a reader filters a name, not a series.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for key in self.metrics.read().keys() {
            if names.last() != Some(&key.name) {
                names.push(key.name.clone());
            }
        }
        names
    }

    /// `{"names":[…]}` with every registered name, which is what the index serves.
    pub fn names_json(&self) -> String {
        let mut json = String::with_capacity(64);
        json.push_str("{\"names\":[");
        for (index, name) in self.names().iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&json_string_literal(name));
        }
        json.push_str("]}");
        json
    }

    /// Returns a JSON-friendly snapshot of every registered metric, one per name.
    pub fn snapshot(&self) -> Vec<MetricSnapshot> {
        self.names()
            .iter()
            .filter_map(|name| self.metric(name))
            .collect()
    }

    /// Returns the snapshot of `name` aggregated over every series it has.
    pub fn metric(&self, name: &str) -> Option<MetricSnapshot> {
        self.metric_with(name, &[])
    }

    /// Returns the snapshot of `name` restricted to the series carrying every tag
    /// of `tags`.
    ///
    /// An empty filter aggregates every series of the name, which is what an
    /// unfiltered read means. No series matching the filter is answered with `None`
    /// — the endpoint turns it into the same `404` an unknown name gets, because
    /// from the reader's side «nothing measures that» is one answer. `availableTags`
    /// describes the matching series, so a drill-down that asked for one tag still
    /// learns which values the others have left.
    pub fn metric_with(&self, name: &str, tags: &[(String, String)]) -> Option<MetricSnapshot> {
        let metrics = self.metrics.read();
        let matching = metrics
            .iter()
            .filter(|(key, _)| key.name == name && key.matches(tags))
            .collect::<Vec<_>>();
        let (_, first) = *matching.first()?;
        let kind = first.kind();

        let mut available: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (key, _) in &matching {
            for (tag, value) in &key.tags {
                available
                    .entry(tag.as_str())
                    .or_default()
                    .insert(value.as_str());
            }
        }
        let available_tags = available
            .into_iter()
            .map(|(tag, values)| MetricAvailableTag {
                tag: tag.to_owned(),
                values: values.into_iter().map(str::to_owned).collect(),
            })
            .collect::<Vec<_>>();

        let (measurements, buckets) = match kind {
            MetricKind::Counter => {
                let total = matching
                    .iter()
                    .map(|(_, value)| match value {
                        MetricValue::Counter(current) => *current,
                        _ => 0,
                    })
                    .sum::<u64>();
                (
                    vec![MetricMeasurement {
                        statistic: "COUNT",
                        value: total as f64,
                    }],
                    Vec::new(),
                )
            }
            MetricKind::Gauge => {
                let total = matching
                    .iter()
                    .map(|(_, value)| match value {
                        MetricValue::Gauge(current) => *current,
                        _ => 0.0,
                    })
                    .sum::<f64>();
                (
                    vec![MetricMeasurement {
                        statistic: "VALUE",
                        value: total,
                    }],
                    Vec::new(),
                )
            }
            MetricKind::Histogram => {
                let bounds = matching
                    .iter()
                    .find_map(|(_, value)| match value {
                        MetricValue::Histogram(histogram) => Some(histogram.bounds.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut counts = vec![0u64; bounds.len()];
                let mut count = 0u64;
                let mut sum = 0.0f64;
                let mut max = f64::NEG_INFINITY;
                for (_, value) in &matching {
                    if let MetricValue::Histogram(histogram) = value {
                        for (slot, partial) in counts.iter_mut().zip(&histogram.bucket_counts) {
                            *slot = slot.saturating_add(*partial);
                        }
                        count = count.saturating_add(histogram.count);
                        sum += histogram.sum;
                        max = max.max(histogram.max);
                    }
                }
                let mut buckets = bounds
                    .iter()
                    .zip(&counts)
                    .map(|(bound, count)| MetricBucket {
                        le: Some(*bound),
                        count: *count,
                    })
                    .collect::<Vec<_>>();
                buckets.push(MetricBucket { le: None, count });
                (
                    vec![
                        MetricMeasurement {
                            statistic: "COUNT",
                            value: count as f64,
                        },
                        MetricMeasurement {
                            statistic: "TOTAL_TIME",
                            value: sum,
                        },
                        MetricMeasurement {
                            statistic: "MAX",
                            value: if count == 0 { 0.0 } else { max },
                        },
                    ],
                    buckets,
                )
            }
        };

        Some(MetricSnapshot {
            name: name.to_owned(),
            kind,
            measurements,
            buckets,
            available_tags,
        })
    }

    /// Renders metrics using Prometheus exposition format.
    ///
    /// A tagged series writes its labels after the name
    /// (`linda_http_requests_total{method="GET",status="200"} 4`), sorted by key so
    /// the same registry always renders the same document; the `# TYPE` line and the
    /// OpenMetrics `_created` timestamp are written once per metric name instead of
    /// once per series.
    pub fn render_prometheus(&self) -> String {
        let metrics = self.metrics.read();
        let mut output = String::new();
        let mut typed: Option<&str> = None;
        for (key, value) in metrics.iter() {
            match value {
                MetricValue::Counter(value) => {
                    if typed != Some(key.name.as_str()) {
                        push_metric_type(&mut output, &key.name, "counter");
                        typed = Some(key.name.as_str());
                    }
                    push_sample(&mut output, &key.name, &key.tags, *value);
                }
                MetricValue::Gauge(value) => {
                    if typed != Some(key.name.as_str()) {
                        push_metric_type(&mut output, &key.name, "gauge");
                        typed = Some(key.name.as_str());
                    }
                    push_sample(&mut output, &key.name, &key.tags, *value);
                }
                MetricValue::Histogram(histogram) => {
                    if typed != Some(key.name.as_str()) {
                        push_metric_type(&mut output, &key.name, "histogram");
                        push_metric_created(&mut output, &key.name, histogram.created.elapsed());
                        typed = Some(key.name.as_str());
                    }
                    for (bound, count) in histogram.bounds.iter().zip(&histogram.bucket_counts) {
                        let mut tags = key.tags.clone();
                        tags.push(("le".to_owned(), bound.to_string()));
                        push_sample(&mut output, &format!("{}_bucket", key.name), &tags, *count);
                    }
                    let mut overflow = key.tags.clone();
                    overflow.push(("le".to_owned(), "+Inf".to_owned()));
                    push_sample(
                        &mut output,
                        &format!("{}_bucket", key.name),
                        &overflow,
                        histogram.count,
                    );
                    push_sample(
                        &mut output,
                        &format!("{}_sum", key.name),
                        &key.tags,
                        histogram.sum,
                    );
                    push_sample(
                        &mut output,
                        &format!("{}_count", key.name),
                        &key.tags,
                        histogram.count,
                    );
                }
            }
        }
        output
    }
}

impl MetricsRegistry {
    /// One measurement's tags with the common ones added where they fit.
    fn merged_tags(&self, mut tags: Vec<(String, String)>) -> Vec<(String, String)> {
        for (key, value) in self.common_tags.iter() {
            if !tags.iter().any(|(existing, _)| existing == key) {
                tags.push((key.clone(), value.clone()));
            }
        }
        tags.sort();
        tags
    }
}

/// What `management.metrics.*` configures for a registry and its HTTP meters.
///
/// | Property | Meaning |
/// | --- | --- |
/// | `management.metrics.tags.<key>` | Tag added to every measurement the registry records |
/// | `management.metrics.web.server.max-uri-tags` | How many route templates the HTTP metrics label with (`0` leaves the tag out) |
///
/// The settings are read where they live — the same file, the same profiles — and a
/// malformed key or value fails the startup with the property that carried it, the
/// way every other binding in Linda does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricSettings {
    common_tags: Vec<(String, String)>,
    max_uri_tags: usize,
}

impl Default for MetricSettings {
    fn default() -> Self {
        Self {
            common_tags: Vec::new(),
            max_uri_tags: DEFAULT_MAX_URI_TAGS,
        }
    }
}

impl MetricSettings {
    /// The defaults: no common tag, and [`DEFAULT_MAX_URI_TAGS`] route templates.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads `management.metrics.*` from `environment`.
    ///
    /// The common tags are read by prefix, so `management.metrics.tags.instance` and
    /// `management.metrics.tags.region` both arrive; the rest of the prefix is left
    /// to whoever understands it, which keeps a Spring Boot document that also sets
    /// `management.metrics.export.*` booting.
    pub fn from_environment(environment: &Environment) -> Result<Self, MetricError> {
        let mut settings = Self::default();
        for (key, value) in environment.properties() {
            let Some(tag) = key.strip_prefix(COMMON_TAGS_PREFIX) else {
                continue;
            };
            validate_tag_key(tag).map_err(|_| MetricError::InvalidTagKey(tag.to_owned()))?;
            if value.chars().any(char::is_control) {
                return Err(MetricError::InvalidTagValue {
                    key: tag.to_owned(),
                    value: value.clone(),
                });
            }
            settings.common_tags.push((tag.to_owned(), value.clone()));
        }
        settings.common_tags.sort();
        if let Some(value) = environment.get(MAX_URI_TAGS_PROPERTY) {
            settings.max_uri_tags =
                value
                    .trim()
                    .parse()
                    .map_err(|_| MetricError::InvalidOption {
                        key: MAX_URI_TAGS_PROPERTY.to_owned(),
                        value: value.to_owned(),
                    })?;
        }
        Ok(settings)
    }

    /// The tags every measurement of the application carries.
    pub fn common_tags(&self) -> &[(String, String)] {
        &self.common_tags
    }

    /// How many route templates the HTTP metrics label with.
    pub fn max_uri_tags(&self) -> usize {
        self.max_uri_tags
    }

    /// Sets the common tags, validating the keys the way the reader does.
    pub fn with_common_tags<K, V, I>(mut self, tags: I) -> Result<Self, MetricError>
    where
        K: Into<String>,
        V: Into<String>,
        I: IntoIterator<Item = (K, V)>,
    {
        self.common_tags = normalize_tags(tags)?;
        Ok(self)
    }

    /// Sets how many route templates the HTTP metrics label with.
    pub fn with_max_uri_tags(mut self, max: usize) -> Self {
        self.max_uri_tags = max;
        self
    }
}

/// The `?tag=key:value` filters of a metrics request.
///
/// Only the `tag` parameters are read, so a link that carries other query keys keeps
/// working; each parameter is decoded (percent escapes and `+` as space) before it is
/// split on the first colon, because a value may contain one
/// (`tag=uri:/api/v1/pets:1`).
///
/// The rules are answered with an error instead of a silently empty filter: a
/// parameter without a colon, a key that is not a label name, a repeated key (a
/// filter names each key once — asking for two values of one key is not a question
/// this endpoint answers), a value with control characters, or a broken `%` escape.
pub fn parse_metric_tags(query: &str) -> Result<Vec<(String, String)>, MetricTagError> {
    let mut tags: Vec<(String, String)> = Vec::new();
    for parameter in query.split('&') {
        if parameter.is_empty() {
            continue;
        }
        let (raw_key, raw_parameter) = match parameter.split_once('=') {
            Some((key, value)) => (key, value),
            None => (parameter, ""),
        };
        let key = percent_decode(raw_key)?;
        if key != TAG_PARAMETER {
            continue;
        }
        let parameter = percent_decode(raw_parameter)?;
        let Some((tag, value)) = parameter.split_once(':') else {
            return Err(MetricTagError::Malformed { parameter });
        };
        if tag.is_empty() || value.is_empty() {
            return Err(MetricTagError::Malformed { parameter });
        }
        validate_tag_key(tag).map_err(|_| MetricTagError::InvalidKey {
            key: tag.to_owned(),
        })?;
        if value.chars().any(char::is_control) {
            return Err(MetricTagError::InvalidValue {
                value: value.to_owned(),
            });
        }
        if tags.iter().any(|(existing, _)| existing == tag) {
            return Err(MetricTagError::Duplicate {
                key: tag.to_owned(),
            });
        }
        tags.push((tag.to_owned(), value.to_owned()));
    }
    Ok(tags)
}

fn percent_decode(value: &str) -> Result<String, MetricTagError> {
    let mut decoded = String::with_capacity(value.len());
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => decoded.push(' '),
            b'%' => {
                let escape = [bytes.next(), bytes.next()];
                let parsed = match escape {
                    [Some(high), Some(low)] => hex_value(high)
                        .zip(hex_value(low))
                        .map(|(high, low)| high * 16 + low),
                    _ => None,
                };
                let Some(byte) = parsed else {
                    return Err(MetricTagError::InvalidEncoding {
                        parameter: value.to_owned(),
                    });
                };
                decoded.push(byte as char);
            }
            byte => decoded.push(byte as char),
        }
    }
    Ok(decoded)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Normalizes the tags of one measurement: validated, sorted by key, no duplicates.
fn normalize_tags<K, V, I>(tags: I) -> Result<Vec<(String, String)>, MetricError>
where
    K: Into<String>,
    V: Into<String>,
    I: IntoIterator<Item = (K, V)>,
{
    let mut normalized: Vec<(String, String)> = Vec::new();
    for (key, value) in tags {
        let key = key.into();
        let value = value.into();
        validate_tag_key(&key).map_err(|_| MetricError::InvalidTagKey(key.clone()))?;
        if value.chars().any(char::is_control) {
            return Err(MetricError::InvalidTagValue { key, value });
        }
        if normalized.iter().any(|(existing, _)| *existing == key) {
            return Err(MetricError::DuplicateTagKey(key));
        }
        normalized.push((key, value));
    }
    normalized.sort();
    Ok(normalized)
}

/// The kind every series of `name` has, when any of them exists.
///
/// A metric name has one kind: `linda_requests_total` is a counter whatever tags a
/// caller adds to it, so a second kind under the same name is a conflict and not a
/// second metric.
fn kind_of(metrics: &BTreeMap<MetricKey, MetricValue>, name: &str) -> Option<MetricKind> {
    metrics
        .iter()
        .find(|(key, _)| key.name == name)
        .map(|(_, value)| value.kind())
}

fn histogram_bounds(metrics: &BTreeMap<MetricKey, MetricValue>, name: &str) -> Option<Vec<f64>> {
    metrics.iter().find_map(|(key, value)| {
        if key.name != name {
            return None;
        }
        match value {
            MetricValue::Histogram(histogram) => Some(histogram.bounds.clone()),
            _ => None,
        }
    })
}

fn push_json_number(json: &mut String, value: f64) {
    // `{:?}` is the shortest representation that reads back as the same float, which
    // is what a JSON reader expects to find; integral values keep their `.0`.
    json.push_str(&format!("{value:?}"));
}

/// One `name{labels} value` line; the labels are omitted when there are none.
fn push_sample(output: &mut String, name: &str, tags: &[(String, String)], value: impl ToString) {
    output.push_str(name);
    if !tags.is_empty() {
        output.push('{');
        for (index, (key, tag_value)) in tags.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            output.push_str(key);
            output.push_str("=\"");
            push_label_value(output, tag_value);
            output.push('"');
        }
        output.push('}');
    }
    output.push(' ');
    output.push_str(&value.to_string());
    output.push('\n');
}

/// Escapes a label value the way the exposition format expects it.
///
/// Control characters are refused when a tag is recorded, so a newline can only
/// reach here through a tag built elsewhere — and escaping it is still cheaper than
/// a line Prometheus cannot parse.
fn push_label_value(output: &mut String, value: &str) {
    for character in value.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            character => output.push(character),
        }
    }
}

/// Emits the OpenMetrics `_created` line for a histogram.
///
/// Prometheus derives rates from counters, but histograms are only cumulative,
/// so the exposition format adds a creation timestamp in seconds. The value is
/// rendered as a float to keep the line parseable by strict collectors.
fn push_metric_created(output: &mut String, name: &str, elapsed: std::time::Duration) {
    output.push_str(name);
    output.push_str("_created ");
    push_float(output, elapsed.as_secs_f64());
    output.push('\n');
}

/// Renders a float the way Prometheus expects: integral values without a decimal
/// suffix, everything else with Rust's shortest round-trip formatting.
fn push_float(output: &mut String, value: f64) {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        output.push_str(&format!("{value:.0}"));
    } else {
        output.push_str(&value.to_string());
    }
}

fn push_metric_type(output: &mut String, name: &str, kind: &str) {
    output.push_str("# TYPE ");
    output.push_str(name);
    output.push(' ');
    output.push_str(kind);
    output.push('\n');
}

fn sample_names_overlap(left: &[String], right: &[String]) -> bool {
    left.iter().any(|sample| right.contains(sample))
}

fn ensure_name_available(
    metrics: &BTreeMap<MetricKey, MetricValue>,
    name: &str,
    kind: MetricKind,
) -> Result<(), MetricError> {
    let requested_samples = sample_names(name, kind);
    let conflicts = metrics.keys().any(|registered| {
        let kind = kind_of(metrics, &registered.name).unwrap_or(MetricKind::Counter);
        sample_names_overlap(&requested_samples, &sample_names(&registered.name, kind))
    });
    if conflicts {
        Err(MetricError::NameConflict(name.to_owned()))
    } else {
        Ok(())
    }
}

fn sample_names(name: &str, kind: MetricKind) -> Vec<String> {
    let mut names = vec![name.to_owned()];
    if kind == MetricKind::Histogram {
        names.extend(
            ["_bucket", "_sum", "_count"]
                .into_iter()
                .map(|suffix| format!("{name}{suffix}")),
        );
    }
    names
}

fn validate_name(name: &str) -> Result<(), MetricError> {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return Err(MetricError::InvalidName(name.to_owned()));
    };
    if !is_valid_first(first) || !characters.all(is_valid_rest) {
        return Err(MetricError::InvalidName(name.to_owned()));
    }
    Ok(())
}

/// Refuses a tag key that could not be a Prometheus label.
///
/// Stricter than a metric name: a label name carries no colon, so a key is letters,
/// digits, and `_`, starting with a letter or `_`. Anything else — a space, a dash, a
/// dot — would be a filter nobody could write.
fn validate_tag_key(key: &str) -> Result<(), ()> {
    let mut characters = key.chars();
    let Some(first) = characters.next() else {
        return Err(());
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(());
    }
    if !characters.all(|character| character.is_ascii_alphanumeric() || character == '_') {
        return Err(());
    }
    Ok(())
}

fn is_valid_first(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_' || character == ':'
}

fn is_valid_rest(character: char) -> bool {
    is_valid_first(character) || character.is_ascii_digit()
}

/// Metric registry validation errors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MetricError {
    #[error("`{0}` is not a valid Prometheus metric name")]
    InvalidName(String),
    #[error("metric `{0}` cannot be both a counter and a gauge or histogram")]
    TypeConflict(String),
    #[error("metric `{0}` conflicts with the sample names of another metric")]
    NameConflict(String),
    #[error("metric `{0}` is already registered")]
    AlreadyRegistered(String),
    #[error("histogram `{0}` requires finite, strictly increasing bucket boundaries")]
    InvalidHistogramBuckets(String),
    #[error("histogram observation for `{0}` must be finite")]
    NonFiniteObservation(String),
    #[error("histogram `{0}` sum exceeded the finite floating-point range")]
    HistogramSumOverflow(String),
    #[error("gauge `{0}` must be a finite number")]
    NonFiniteGauge(String),
    #[error("`{key}` is invalid: `{value}` is not a number")]
    InvalidOption { key: String, value: String },
    #[error(
        "`{0}` is not a valid metric tag key: letters, digits, and `_`, not starting with a digit"
    )]
    InvalidTagKey(String),
    #[error("tag `{key}` cannot carry the value `{value}`: control characters are not allowed")]
    InvalidTagValue { key: String, value: String },
    #[error("tag `{0}` is named twice in the same measurement")]
    DuplicateTagKey(String),
}

/// What is wrong with a `?tag=` filter of the metrics endpoint.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MetricTagError {
    /// `tag=` without a key and a value.
    #[error("`{parameter}` is not a tag filter: write `tag=key:value`")]
    Malformed { parameter: String },
    /// A key that cannot name a tag.
    #[error("`{key}` is not a valid metric tag key: letters, digits, and `_`, not starting with a digit")]
    InvalidKey { key: String },
    /// A value with control characters, which no sample line can carry.
    #[error("`{value}` cannot be a metric tag value: control characters are not allowed")]
    InvalidValue { value: String },
    /// The same key twice in one filter.
    #[error("tag `{key}` is filtered twice: a filter names each key once")]
    Duplicate { key: String },
    /// A `%` sequence that is not a byte escape.
    #[error("`{parameter}` has an escape that is not a percent-encoded byte")]
    InvalidEncoding { parameter: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observes_default_cumulative_histogram_buckets() {
        let metrics = MetricsRegistry::new();
        for observation in [0.5, 1.0, 2.5] {
            metrics
                .observe("linda_operation_duration_seconds", observation)
                .expect("observe duration");
        }

        let rendered = metrics.render_prometheus();

        assert!(rendered.contains("# TYPE linda_operation_duration_seconds histogram\n"));
        assert!(rendered.contains("linda_operation_duration_seconds_bucket{le=\"0.5\"} 1\n"));
        assert!(rendered.contains("linda_operation_duration_seconds_bucket{le=\"1\"} 2\n"));
        assert!(rendered.contains("linda_operation_duration_seconds_bucket{le=\"2.5\"} 3\n"));
        assert!(rendered.contains("linda_operation_duration_seconds_bucket{le=\"+Inf\"} 3\n"));
        assert!(rendered.contains("linda_operation_duration_seconds_sum 4\n"));
        assert!(rendered.contains("linda_operation_duration_seconds_count 3\n"));
    }

    #[test]
    fn allows_custom_histogram_buckets() {
        let metrics = MetricsRegistry::new();
        metrics
            .register_histogram("linda_queue_wait_seconds", [1.0, 5.0])
            .expect("register custom buckets");
        for observation in [0.5, 2.0, 7.0] {
            metrics
                .observe("linda_queue_wait_seconds", observation)
                .expect("observe queue wait");
        }

        let rendered = metrics.render_prometheus();

        assert!(rendered.contains("linda_queue_wait_seconds_bucket{le=\"1\"} 1\n"));
        assert!(rendered.contains("linda_queue_wait_seconds_bucket{le=\"5\"} 2\n"));
        assert!(rendered.contains("linda_queue_wait_seconds_bucket{le=\"+Inf\"} 3\n"));
        assert!(rendered.contains("linda_queue_wait_seconds_sum 9.5\n"));
    }

    #[test]
    fn snapshots_counters_gauges_and_histograms() {
        let metrics = MetricsRegistry::new();
        metrics.add("linda_jobs_total", 3).expect("counter");
        metrics.set_gauge("linda_queue_depth", 7.5).expect("gauge");
        metrics
            .register_histogram("linda_job_duration_seconds", [0.1, 1.0])
            .expect("register custom buckets");
        for observation in [0.05, 0.5, 2.0] {
            metrics
                .observe("linda_job_duration_seconds", observation)
                .expect("observe duration");
        }

        let names = metrics.names();
        assert_eq!(
            names,
            vec![
                "linda_job_duration_seconds".to_owned(),
                "linda_jobs_total".to_owned(),
                "linda_queue_depth".to_owned(),
            ]
        );

        let counter = metrics
            .metric("linda_jobs_total")
            .expect("counter snapshot");
        assert_eq!(counter.kind, MetricKind::Counter);
        assert_eq!(counter.measurements.len(), 1);
        assert_eq!(counter.measurements[0].statistic, "COUNT");
        assert_eq!(counter.measurements[0].value, 3.0);
        assert!(counter.buckets.is_empty());
        assert!(counter.available_tags.is_empty());

        let gauge = metrics.metric("linda_queue_depth").expect("gauge snapshot");
        assert_eq!(gauge.kind, MetricKind::Gauge);
        assert_eq!(gauge.measurements[0].statistic, "VALUE");
        assert_eq!(gauge.measurements[0].value, 7.5);

        let histogram = metrics
            .metric("linda_job_duration_seconds")
            .expect("histogram snapshot");
        assert_eq!(histogram.kind, MetricKind::Histogram);
        let statistics = histogram
            .measurements
            .iter()
            .map(|measurement| (measurement.statistic, measurement.value))
            .collect::<Vec<_>>();
        assert_eq!(
            statistics,
            vec![("COUNT", 3.0), ("TOTAL_TIME", 2.55), ("MAX", 2.0)]
        );
        assert_eq!(
            histogram.buckets,
            vec![
                MetricBucket {
                    le: Some(0.1),
                    count: 1,
                },
                MetricBucket {
                    le: Some(1.0),
                    count: 2,
                },
                MetricBucket { le: None, count: 3 },
            ]
        );
        assert_eq!(metrics.snapshot(), vec![histogram, counter, gauge]);
        assert!(metrics.metric("linda_missing").is_none());
    }

    #[test]
    fn reports_zero_maximum_for_histograms_without_observations() {
        let metrics = MetricsRegistry::new();
        metrics
            .register_histogram("linda_idle_seconds", [1.0])
            .expect("register histogram");

        let snapshot = metrics.metric("linda_idle_seconds").expect("snapshot");

        let maximum = snapshot
            .measurements
            .iter()
            .find(|measurement| measurement.statistic == "MAX")
            .expect("maximum measurement");
        assert_eq!(maximum.value, 0.0);
        assert!(maximum.value.is_finite());
    }

    #[test]
    fn rejects_invalid_histogram_values_and_bucket_boundaries() {
        let metrics = MetricsRegistry::new();
        for boundaries in [vec![1.0, 0.5], vec![1.0, 1.0], vec![f64::INFINITY]] {
            assert!(matches!(
                metrics.register_histogram("invalid_histogram", boundaries),
                Err(MetricError::InvalidHistogramBuckets(_))
            ));
        }
        assert!(matches!(
            metrics.observe("invalid_observation", f64::NAN),
            Err(MetricError::NonFiniteObservation(_))
        ));
        assert!(matches!(
            metrics.observe("invalid_observation", f64::INFINITY),
            Err(MetricError::NonFiniteObservation(_))
        ));
        assert!(metrics.render_prometheus().is_empty());
    }

    #[test]
    fn rejects_metric_names_that_overlap_histogram_samples() {
        let metrics = MetricsRegistry::new();
        metrics
            .increment("linda_duration_sum")
            .expect("register sum counter");
        assert!(matches!(
            metrics.register_histogram("linda_duration", [1.0]),
            Err(MetricError::NameConflict(name)) if name == "linda_duration"
        ));

        let metrics = MetricsRegistry::new();
        metrics
            .register_histogram("linda_requests", [1.0])
            .expect("register histogram");
        assert!(matches!(
            metrics.increment("linda_requests_bucket"),
            Err(MetricError::NameConflict(name)) if name == "linda_requests_bucket"
        ));
    }

    #[test]
    fn rejected_histogram_sum_overflow_does_not_record_the_observation() {
        let metrics = MetricsRegistry::new();
        metrics
            .observe("linda_large_values", f64::MAX)
            .expect("record first finite value");

        assert!(matches!(
            metrics.observe("linda_large_values", f64::MAX),
            Err(MetricError::HistogramSumOverflow(name)) if name == "linda_large_values"
        ));
        assert!(metrics
            .render_prometheus()
            .contains("linda_large_values_count 1\n"));
    }

    #[test]
    fn rejects_duplicate_histogram_registration_and_type_changes() {
        let metrics = MetricsRegistry::new();
        metrics
            .register_histogram("linda_latency", [0.5, 1.0])
            .expect("register histogram");
        assert!(matches!(
            metrics.register_histogram("linda_latency", [1.0, 2.0]),
            Err(MetricError::AlreadyRegistered(name)) if name == "linda_latency"
        ));
        assert!(matches!(
            metrics.increment("linda_latency"),
            Err(MetricError::TypeConflict(name)) if name == "linda_latency"
        ));
    }

    #[test]
    fn renders_counters_and_gauges() {
        let metrics = MetricsRegistry::new();
        assert_eq!(
            metrics.increment("linda_requests_total").expect("counter"),
            1
        );
        metrics.set_gauge("linda_queue_depth", 2.5).expect("gauge");
        let rendered = metrics.render_prometheus();
        assert!(rendered.contains("# TYPE linda_requests_total counter"));
        assert!(rendered.contains("linda_queue_depth 2.5"));
    }

    #[test]
    fn rejects_bad_names_and_metric_type_changes() {
        let metrics = MetricsRegistry::new();
        assert!(matches!(
            metrics.increment("bad-name"),
            Err(MetricError::InvalidName(_))
        ));
        metrics.increment("requests").expect("counter");
        assert!(matches!(
            metrics.set_gauge("requests", 1.0),
            Err(MetricError::TypeConflict(_))
        ));
    }

    #[test]
    fn tags_tell_the_series_of_one_name_apart() {
        let metrics = MetricsRegistry::new();
        metrics
            .increment_with(
                "linda_requests_total",
                [("route", "/pets"), ("method", "GET")],
            )
            .expect("first series");
        metrics
            .increment_with(
                "linda_requests_total",
                [("route", "/pets"), ("method", "GET")],
            )
            .expect("first series again");
        metrics
            .increment_with(
                "linda_requests_total",
                [("route", "/pets/:id"), ("method", "GET")],
            )
            .expect("second series");
        metrics
            .increment_with(
                "linda_requests_total",
                [("route", "/pets"), ("method", "POST")],
            )
            .expect("third series");

        // One name in the index however many series it carries.
        assert_eq!(metrics.names(), vec!["linda_requests_total".to_owned()]);
        let all = metrics
            .metric("linda_requests_total")
            .expect("aggregated snapshot");
        assert_eq!(all.measurements[0].value, 4.0);
        assert_eq!(
            all.available_tags,
            vec![
                MetricAvailableTag {
                    tag: "method".to_owned(),
                    values: vec!["GET".to_owned(), "POST".to_owned()],
                },
                MetricAvailableTag {
                    tag: "route".to_owned(),
                    values: vec!["/pets".to_owned(), "/pets/:id".to_owned()],
                },
            ]
        );

        // A filter narrows the sum, and the tags it publishes are the ones the
        // matching series carry — so `method` reads as the single value that was
        // asked for, and `route` still names what is left to filter on.
        let gets = metrics
            .metric_with(
                "linda_requests_total",
                &[("method".to_owned(), "GET".to_owned())],
            )
            .expect("filtered snapshot");
        assert_eq!(gets.measurements[0].value, 3.0);
        assert_eq!(
            gets.available_tags,
            vec![
                MetricAvailableTag {
                    tag: "method".to_owned(),
                    values: vec!["GET".to_owned()],
                },
                MetricAvailableTag {
                    tag: "route".to_owned(),
                    values: vec!["/pets".to_owned(), "/pets/:id".to_owned()],
                },
            ]
        );

        let one_series = metrics
            .metric_with(
                "linda_requests_total",
                &[
                    ("method".to_owned(), "POST".to_owned()),
                    ("route".to_owned(), "/pets".to_owned()),
                ],
            )
            .expect("one series");
        assert_eq!(one_series.measurements[0].value, 1.0);

        // A filter nobody satisfies is no metric at all, which is the `404` the
        // endpoint answers.
        assert!(metrics
            .metric_with(
                "linda_requests_total",
                &[("method".to_owned(), "DELETE".to_owned())]
            )
            .is_none());
        assert!(metrics
            .metric_with(
                "linda_requests_total",
                &[("route".to_owned(), "/pets".to_owned())]
            )
            .is_some());
    }

    #[test]
    fn tagged_series_render_their_labels_and_one_type_line_per_name() {
        let metrics = MetricsRegistry::new();
        metrics
            .increment_with(
                "linda_requests_total",
                [("method", "GET"), ("status", "200")],
            )
            .expect("counter");
        metrics
            .increment_with(
                "linda_requests_total",
                [("method", "GET"), ("status", "404")],
            )
            .expect("counter");
        metrics
            .observe_with("linda_request_duration_seconds", 0.25, [("method", "GET")])
            .expect("histogram observation");

        let rendered = metrics.render_prometheus();

        // Labels come sorted by key, so the same registry renders the same bytes.
        assert!(rendered.contains("linda_requests_total{method=\"GET\",status=\"200\"} 1\n"));
        assert!(rendered.contains("linda_requests_total{method=\"GET\",status=\"404\"} 1\n"));
        assert_eq!(rendered.matches("# TYPE linda_requests_total").count(), 1);
        // The histogram's `le` label is written after the series' own tags.
        assert!(rendered
            .contains("linda_request_duration_seconds_bucket{method=\"GET\",le=\"0.5\"} 1\n"));
        assert!(rendered.contains("linda_request_duration_seconds_sum{method=\"GET\"} 0.25\n"));
        assert!(rendered.contains("linda_request_duration_seconds_count{method=\"GET\"} 1\n"));
    }

    #[test]
    fn histograms_of_one_name_share_the_boundaries_of_the_registered_ones() {
        let metrics = MetricsRegistry::new();
        metrics
            .register_histogram("linda_batch_seconds", [1.0, 5.0])
            .expect("register custom buckets");
        metrics
            .observe_with("linda_batch_seconds", 0.5, [("batch", "small")])
            .expect("first series");
        metrics
            .observe_with("linda_batch_seconds", 7.0, [("batch", "large")])
            .expect("second series");

        let snapshot = metrics
            .metric("linda_batch_seconds")
            .expect("aggregated histogram");
        // The second series inherited the boundaries of the first: both observations
        // land in the same buckets, and the aggregate adds them up.
        assert_eq!(
            snapshot.buckets,
            vec![
                MetricBucket {
                    le: Some(1.0),
                    count: 1,
                },
                MetricBucket {
                    le: Some(5.0),
                    count: 1,
                },
                MetricBucket { le: None, count: 2 },
            ]
        );
        let statistics = snapshot
            .measurements
            .iter()
            .map(|measurement| (measurement.statistic, measurement.value))
            .collect::<Vec<_>>();
        assert_eq!(
            statistics,
            vec![("COUNT", 2.0), ("TOTAL_TIME", 7.5), ("MAX", 7.0)]
        );
    }

    #[test]
    fn tags_do_not_change_the_kind_of_a_name() {
        let metrics = MetricsRegistry::new();
        metrics
            .increment_with("linda_events_total", [("type", "PetSaved")])
            .expect("counter series");
        metrics
            .observe_with("linda_latency_seconds", 0.5, [("route", "/pets")])
            .expect("histogram series");

        // The name is a counter whatever tag a caller adds, and a histogram is a
        // histogram: a measurement of the wrong kind is refused instead of turning
        // one name into two metrics with two `# TYPE` lines.
        for error in [
            metrics.set_gauge_with("linda_events_total", 1.0, [("type", "PetDeleted")]),
            metrics.observe_with("linda_events_total", 1.0, [("type", "PetSaved")]),
        ] {
            assert!(matches!(
                error,
                Err(MetricError::TypeConflict(name)) if name == "linda_events_total"
            ));
        }
        assert!(matches!(
            metrics.increment_with("linda_latency_seconds", [("route", "/pets")]),
            Err(MetricError::TypeConflict(name)) if name == "linda_latency_seconds"
        ));

        let rendered = metrics.render_prometheus();
        assert!(rendered.contains("# TYPE linda_events_total counter"));
        assert!(rendered.contains("# TYPE linda_latency_seconds histogram"));
    }

    #[test]
    fn rejects_tags_that_could_not_be_labels() {
        let metrics = MetricsRegistry::new();
        for bad_key in ["", "with dash", "1leading", "with.dot", "with:colon"] {
            assert!(matches!(
                metrics.increment_with("linda_requests_total", [(bad_key, "value")]),
                Err(MetricError::InvalidTagKey(key)) if key == bad_key
            ));
        }
        assert!(matches!(
            metrics.increment_with("linda_requests_total", [("method", "GET\nPOST")]),
            Err(MetricError::InvalidTagValue { key, .. }) if key == "method"
        ));
        assert!(matches!(
            metrics.increment_with("linda_requests_total", [("method", "GET"), ("method", "POST")]),
            Err(MetricError::DuplicateTagKey(key)) if key == "method"
        ));
        // Nothing was registered by the rejected calls.
        assert!(metrics.names().is_empty());
    }

    #[test]
    fn parses_the_tag_filters_of_a_query_string() {
        assert_eq!(
            parse_metric_tags("tag=method:GET").expect("one filter"),
            vec![("method".to_owned(), "GET".to_owned())]
        );
        assert_eq!(
            parse_metric_tags("tag=uri:%2Fapi%2Fv1%2Fpets&tag=status:200").expect("two filters"),
            vec![
                ("uri".to_owned(), "/api/v1/pets".to_owned()),
                ("status".to_owned(), "200".to_owned()),
            ]
        );
        // A value may carry a colon, and `+` is the space of a query string.
        assert_eq!(
            parse_metric_tags("tag=uri:/pets:1").expect("colon in the value"),
            vec![("uri".to_owned(), "/pets:1".to_owned())]
        );
        assert_eq!(
            parse_metric_tags("tag=message:two+words").expect("plus"),
            vec![("message".to_owned(), "two words".to_owned())]
        );
        // Other parameters are what the caller's link carried, not a filter.
        assert_eq!(
            parse_metric_tags("origin=actuator&tag=method:GET").expect("mixed query"),
            vec![("method".to_owned(), "GET".to_owned())]
        );
        assert!(parse_metric_tags("").expect("empty").is_empty());

        assert_eq!(
            parse_metric_tags("tag=method").expect_err("no colon"),
            MetricTagError::Malformed {
                parameter: "method".to_owned()
            }
        );
        assert_eq!(
            parse_metric_tags("tag=:GET").expect_err("no key"),
            MetricTagError::Malformed {
                parameter: ":GET".to_owned()
            }
        );
        assert_eq!(
            parse_metric_tags("tag=with%20space:value").expect_err("bad key"),
            MetricTagError::InvalidKey {
                key: "with space".to_owned()
            }
        );
        assert_eq!(
            parse_metric_tags("tag=method:GET&tag=method:POST").expect_err("repeated"),
            MetricTagError::Duplicate {
                key: "method".to_owned()
            }
        );
        assert_eq!(
            parse_metric_tags("tag=method:%GG").expect_err("bad escape"),
            MetricTagError::InvalidEncoding {
                parameter: "method:%GG".to_owned()
            }
        );
    }

    #[test]
    fn documents_every_metric_with_out_or_without_tags() {
        let metrics = MetricsRegistry::new();
        metrics.add("linda_jobs_total", 3).expect("counter");
        metrics
            .increment_with("linda_requests_total", [("method", "GET")])
            .expect("tagged counter");
        metrics
            .set_gauge_with("linda_workers", 2.0, [("queue", "mail")])
            .expect("tagged gauge");
        metrics
            .observe_with("linda_latency_seconds", 0.125, [("route", "/pets")])
            .expect("tagged histogram");

        // An untagged metric reads exactly as it did before tags existed…
        assert_eq!(
            metrics
                .metric("linda_jobs_total")
                .expect("snapshot")
                .to_json(),
            "{\"name\":\"linda_jobs_total\",\"kind\":\"counter\",\
             \"measurements\":[{\"statistic\":\"COUNT\",\"value\":3.0}]}"
        );
        // …and a tagged one adds `availableTags` after what it measured.
        assert_eq!(
            metrics
                .metric("linda_requests_total")
                .expect("snapshot")
                .to_json(),
            "{\"name\":\"linda_requests_total\",\"kind\":\"counter\",\
             \"measurements\":[{\"statistic\":\"COUNT\",\"value\":1.0}],\
             \"availableTags\":[{\"tag\":\"method\",\"values\":[\"GET\"]}]}"
        );
        assert_eq!(
            metrics.metric("linda_workers").expect("snapshot").to_json(),
            "{\"name\":\"linda_workers\",\"kind\":\"gauge\",\
             \"measurements\":[{\"statistic\":\"VALUE\",\"value\":2.0}],\
             \"availableTags\":[{\"tag\":\"queue\",\"values\":[\"mail\"]}]}"
        );
        let histogram = metrics
            .metric("linda_latency_seconds")
            .expect("snapshot")
            .to_json();
        assert!(histogram.contains("\"buckets\":["));
        assert!(
            histogram.contains("\"availableTags\":[{\"tag\":\"route\",\"values\":[\"/pets\"]}]")
        );
        assert_eq!(
            metrics.names_json(),
            "{\"names\":[\"linda_jobs_total\",\"linda_latency_seconds\",\
             \"linda_requests_total\",\"linda_workers\"]}"
        );
    }

    #[test]
    fn common_tags_travel_with_every_measurement_and_an_explicit_one_wins() {
        let metrics = MetricsRegistry::new()
            .with_common_tags([("instance", "petclinic-1"), ("region", "eu-south")])
            .expect("common tags");
        metrics.increment("linda_requests_total").expect("counter");
        metrics
            .increment_with("linda_requests_total", [("instance", "other")])
            .expect("explicit tag");
        metrics
            .observe_with("linda_latency_seconds", 0.25, [("route", "/pets")])
            .expect("histogram");

        let all = metrics
            .metric("linda_requests_total")
            .expect("aggregated counter");
        assert_eq!(all.measurements[0].value, 2.0);
        // Both series carry the region; the explicit instance replaced the common one.
        assert_eq!(
            all.available_tags,
            vec![
                MetricAvailableTag {
                    tag: "instance".to_owned(),
                    values: vec!["other".to_owned(), "petclinic-1".to_owned()],
                },
                MetricAvailableTag {
                    tag: "region".to_owned(),
                    values: vec!["eu-south".to_owned()],
                },
            ]
        );
        assert_eq!(
            metrics.common_tags(),
            &[
                ("instance".to_owned(), "petclinic-1".to_owned()),
                ("region".to_owned(), "eu-south".to_owned()),
            ]
        );
        // The histogram kept its own tag and gained the common ones.
        let histogram = metrics
            .metric("linda_latency_seconds")
            .expect("histogram snapshot");
        assert_eq!(
            histogram.available_tags,
            vec![
                MetricAvailableTag {
                    tag: "instance".to_owned(),
                    values: vec!["petclinic-1".to_owned()],
                },
                MetricAvailableTag {
                    tag: "region".to_owned(),
                    values: vec!["eu-south".to_owned()],
                },
                MetricAvailableTag {
                    tag: "route".to_owned(),
                    values: vec!["/pets".to_owned()],
                },
            ]
        );
    }

    #[test]
    fn reads_the_metrics_settings_of_an_environment() {
        let environment = crate::EnvironmentBuilder::new()
            .property("management.metrics.tags.instance", "petclinic-1")
            .property("management.metrics.tags.region", "eu-south")
            .property("management.metrics.web.server.max-uri-tags", "5")
            // Another `management.metrics` key is somebody else's setting.
            .property("management.metrics.export.enabled", "false")
            .build();
        let settings = MetricSettings::from_environment(&environment).expect("settings");

        assert_eq!(settings.max_uri_tags(), 5);
        assert_eq!(
            settings.common_tags(),
            &[
                ("instance".to_owned(), "petclinic-1".to_owned()),
                ("region".to_owned(), "eu-south".to_owned()),
            ]
        );
        // No settings at all is the default: no common tag, the standard limit.
        let settings = MetricSettings::from_environment(&Environment::new()).expect("defaults");
        assert_eq!(settings, MetricSettings::new());
        assert_eq!(settings.max_uri_tags(), DEFAULT_MAX_URI_TAGS);

        for value in ["many", "-1", "1.5"] {
            let environment = crate::EnvironmentBuilder::new()
                .property("management.metrics.web.server.max-uri-tags", value)
                .build();
            assert!(matches!(
                MetricSettings::from_environment(&environment),
                Err(MetricError::InvalidOption { key, .. }) if key == MAX_URI_TAGS_PROPERTY
            ));
        }
        let environment = crate::EnvironmentBuilder::new()
            .property("management.metrics.tags.with dash", "value")
            .build();
        assert!(matches!(
            MetricSettings::from_environment(&environment),
            Err(MetricError::InvalidTagKey(key)) if key == "with dash"
        ));
    }

    #[test]
    fn renders_floats_without_trailing_zeros() {
        let mut output = String::new();
        push_float(&mut output, 0.0);
        output.push(' ');
        push_float(&mut output, 2.5);
        output.push(' ');
        push_float(&mut output, 4.0);
        assert_eq!(output, "0 2.5 4");
    }

    #[test]
    fn escapes_what_a_label_cannot_carry() {
        let metrics = MetricsRegistry::new();
        metrics
            .increment_with("linda_requests_total", [("route", "/pets\"quoted\\path")])
            .expect("counter");

        let rendered = metrics.render_prometheus();

        assert!(
            rendered.contains("linda_requests_total{route=\"/pets\\\"quoted\\\\path\"} 1\n"),
            "{rendered}"
        );
    }
}
