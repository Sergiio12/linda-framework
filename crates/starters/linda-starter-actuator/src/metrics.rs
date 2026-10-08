use parking_lot::RwLock;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;

const DEFAULT_HISTOGRAM_BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

/// Metric type recorded by the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MetricKind {
    /// Monotonically increasing counter.
    Counter,
    /// Point-in-time value.
    Gauge,
    /// Cumulative bucket distribution.
    Histogram,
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
    fn maximum(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.max
        }
    }

    /// Cumulative buckets followed by the `+Inf` overflow bucket.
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

/// One boundary of a histogram snapshot.
///
/// `le = None` marks the `+Inf` overflow bucket, which JSON cannot express as a
/// number.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricBucket {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub le: Option<f64>,
    pub count: u64,
}

/// One measurement of a metric snapshot.
///
/// Statistic names follow Spring Boot: `COUNT`, `VALUE`, `TOTAL_TIME`, and
/// `MAX`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricMeasurement {
    pub statistic: &'static str,
    pub value: f64,
}

/// JSON-friendly view of one registered metric.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricSnapshot {
    pub name: String,
    pub kind: MetricKind,
    pub measurements: Vec<MetricMeasurement>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buckets: Vec<MetricBucket>,
}

/// Thread-safe Prometheus text-format metric registry.
#[derive(Clone, Default)]
pub struct MetricsRegistry {
    metrics: Arc<RwLock<BTreeMap<String, MetricValue>>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Increments a named counter by one.
    pub fn increment(&self, name: &str) -> Result<u64, MetricError> {
        self.add(name, 1)
    }

    /// Adds an amount to a named counter.
    pub fn add(&self, name: &str, amount: u64) -> Result<u64, MetricError> {
        validate_name(name)?;
        let mut metrics = self.metrics.write();
        match metrics.get(name).map(MetricValue::kind) {
            Some(MetricKind::Counter) => match metrics.get_mut(name) {
                Some(MetricValue::Counter(current)) => {
                    *current = current.saturating_add(amount);
                    Ok(*current)
                }
                _ => Err(MetricError::TypeConflict(name.to_owned())),
            },
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Counter)?;
                metrics.insert(name.to_owned(), MetricValue::Counter(amount));
                Ok(amount)
            }
        }
    }

    pub(crate) fn register_http_metrics(
        &self,
        requests_counter: &str,
        request_duration: &str,
    ) -> Result<(), MetricError> {
        validate_name(requests_counter)?;
        validate_name(request_duration)?;
        let mut metrics = self.metrics.write();
        let counter_exists = match metrics.get(requests_counter).map(MetricValue::kind) {
            Some(MetricKind::Counter) => true,
            Some(_) => return Err(MetricError::TypeConflict(requests_counter.to_owned())),
            None => false,
        };
        let histogram_exists = match metrics.get(request_duration).map(MetricValue::kind) {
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
            metrics.insert(requests_counter.to_owned(), MetricValue::Counter(0));
        }
        if !histogram_exists {
            metrics.insert(
                request_duration.to_owned(),
                MetricValue::Histogram(HistogramValue::new(&DEFAULT_HISTOGRAM_BUCKETS)),
            );
        }
        Ok(())
    }

    /// Sets a named gauge to a finite value.
    pub fn set_gauge(&self, name: &str, value: f64) -> Result<(), MetricError> {
        validate_name(name)?;
        if !value.is_finite() {
            return Err(MetricError::NonFiniteGauge(name.to_owned()));
        }
        let mut metrics = self.metrics.write();
        match metrics.get(name).map(MetricValue::kind) {
            Some(MetricKind::Gauge) => {
                metrics.insert(name.to_owned(), MetricValue::Gauge(value));
                Ok(())
            }
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Gauge)?;
                metrics.insert(name.to_owned(), MetricValue::Gauge(value));
                Ok(())
            }
        }
    }

    /// Registers a histogram with finite, strictly increasing bucket boundaries.
    ///
    /// Call this before the first [`MetricsRegistry::observe`] to choose custom
    /// buckets. An empty boundary list is valid and emits only the `+Inf` bucket.
    pub fn register_histogram<I>(&self, name: &str, bounds: I) -> Result<(), MetricError>
    where
        I: IntoIterator<Item = f64>,
    {
        validate_name(name)?;
        let bounds: Vec<f64> = bounds.into_iter().collect();
        if bounds.iter().any(|bound| !bound.is_finite())
            || bounds.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(MetricError::InvalidHistogramBuckets(name.to_owned()));
        }

        let mut metrics = self.metrics.write();
        match metrics.get(name).map(MetricValue::kind) {
            Some(MetricKind::Histogram) => Err(MetricError::AlreadyRegistered(name.to_owned())),
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Histogram)?;
                metrics.insert(
                    name.to_owned(),
                    MetricValue::Histogram(HistogramValue::new(&bounds)),
                );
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
        validate_name(name)?;
        if !value.is_finite() {
            return Err(MetricError::NonFiniteObservation(name.to_owned()));
        }

        let mut metrics = self.metrics.write();
        match metrics.get(name).map(MetricValue::kind) {
            Some(MetricKind::Histogram) => match metrics.get_mut(name) {
                Some(MetricValue::Histogram(histogram)) => histogram.observe(name, value),
                _ => Err(MetricError::TypeConflict(name.to_owned())),
            },
            Some(_) => Err(MetricError::TypeConflict(name.to_owned())),
            None => {
                ensure_name_available(&metrics, name, MetricKind::Histogram)?;
                let mut histogram = HistogramValue::new(&DEFAULT_HISTOGRAM_BUCKETS);
                histogram.observe(name, value)?;
                metrics.insert(name.to_owned(), MetricValue::Histogram(histogram));
                Ok(())
            }
        }
    }

    /// Returns every registered metric name in sorted order.
    pub fn names(&self) -> Vec<String> {
        self.metrics.read().keys().cloned().collect()
    }

    /// Returns a JSON-friendly snapshot of every registered metric.
    ///
    /// Snapshots are sorted by name because the registry uses a `BTreeMap`.
    pub fn snapshot(&self) -> Vec<MetricSnapshot> {
        self.metrics
            .read()
            .iter()
            .map(|(name, value)| metric_snapshot(name, value))
            .collect()
    }

    /// Returns the snapshot of `name`, or `None` when it is not registered.
    pub fn metric(&self, name: &str) -> Option<MetricSnapshot> {
        self.metrics
            .read()
            .get(name)
            .map(|value| metric_snapshot(name, value))
    }

    /// Renders metrics using Prometheus exposition format.
    pub fn render_prometheus(&self) -> String {
        let metrics = self.metrics.read();
        let mut output = String::new();
        for (name, value) in metrics.iter() {
            match value {
                MetricValue::Counter(value) => {
                    push_scalar_metric(&mut output, name, "counter", *value)
                }
                MetricValue::Gauge(value) => push_scalar_metric(&mut output, name, "gauge", *value),
                MetricValue::Histogram(histogram) => {
                    push_metric_type(&mut output, name, "histogram");
                    push_metric_created(&mut output, name, histogram.created.elapsed());
                    for (bound, count) in histogram.bounds.iter().zip(&histogram.bucket_counts) {
                        push_histogram_bucket(&mut output, name, &bound.to_string(), *count);
                    }
                    push_histogram_bucket(&mut output, name, "+Inf", histogram.count);
                    output.push_str(name);
                    output.push_str("_sum ");
                    push_float(&mut output, histogram.sum);
                    output.push('\n');
                    output.push_str(name);
                    output.push_str("_count ");
                    output.push_str(&histogram.count.to_string());
                    output.push('\n');
                }
            }
        }
        output
    }
}

fn metric_snapshot(name: &str, value: &MetricValue) -> MetricSnapshot {
    match value {
        MetricValue::Counter(current) => MetricSnapshot {
            name: name.to_owned(),
            kind: MetricKind::Counter,
            measurements: vec![MetricMeasurement {
                statistic: "COUNT",
                value: *current as f64,
            }],
            buckets: Vec::new(),
        },
        MetricValue::Gauge(current) => MetricSnapshot {
            name: name.to_owned(),
            kind: MetricKind::Gauge,
            measurements: vec![MetricMeasurement {
                statistic: "VALUE",
                value: *current,
            }],
            buckets: Vec::new(),
        },
        MetricValue::Histogram(histogram) => MetricSnapshot {
            name: name.to_owned(),
            kind: MetricKind::Histogram,
            measurements: vec![
                MetricMeasurement {
                    statistic: "COUNT",
                    value: histogram.count as f64,
                },
                MetricMeasurement {
                    statistic: "TOTAL_TIME",
                    value: histogram.sum,
                },
                MetricMeasurement {
                    statistic: "MAX",
                    value: histogram.maximum(),
                },
            ],
            buckets: histogram.snapshot_buckets(),
        },
    }
}

fn push_scalar_metric(output: &mut String, name: &str, kind: &str, value: impl ToString) {
    push_metric_type(output, name, kind);
    output.push_str(name);
    output.push(' ');
    output.push_str(&value.to_string());
    output.push('\n');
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

fn push_histogram_bucket(output: &mut String, name: &str, bound: &str, count: u64) {
    output.push_str(name);
    output.push_str("_bucket{le=\"");
    output.push_str(bound);
    output.push_str("\"} ");
    output.push_str(&count.to_string());
    output.push('\n');
}

fn sample_names_overlap(left: &[String], right: &[String]) -> bool {
    left.iter().any(|sample| right.contains(sample))
}

fn ensure_name_available(
    metrics: &BTreeMap<String, MetricValue>,
    name: &str,
    kind: MetricKind,
) -> Result<(), MetricError> {
    let requested_samples = sample_names(name, kind);
    let conflicts = metrics.iter().any(|(registered_name, registered_value)| {
        let registered_samples = sample_names(registered_name, registered_value.kind());
        sample_names_overlap(&requested_samples, &registered_samples)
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
}
