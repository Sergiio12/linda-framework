use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone, Copy)]
enum MetricValue {
    Counter(u64),
    Gauge(f64),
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
        let value = metrics
            .entry(name.to_owned())
            .or_insert(MetricValue::Counter(0));
        match value {
            MetricValue::Counter(current) => {
                *current = current.saturating_add(amount);
                Ok(*current)
            }
            MetricValue::Gauge(_) => Err(MetricError::TypeConflict(name.to_owned())),
        }
    }

    /// Sets a named gauge to a finite value.
    pub fn set_gauge(&self, name: &str, value: f64) -> Result<(), MetricError> {
        validate_name(name)?;
        if !value.is_finite() {
            return Err(MetricError::NonFiniteGauge(name.to_owned()));
        }
        let mut metrics = self.metrics.write();
        match metrics.get(name) {
            Some(MetricValue::Counter(_)) => Err(MetricError::TypeConflict(name.to_owned())),
            Some(MetricValue::Gauge(_)) | None => {
                metrics.insert(name.to_owned(), MetricValue::Gauge(value));
                Ok(())
            }
        }
    }

    /// Renders metrics using Prometheus exposition format.
    pub fn render_prometheus(&self) -> String {
        let metrics = self.metrics.read();
        let mut output = String::new();
        for (name, value) in metrics.iter() {
            let (kind, rendered) = match value {
                MetricValue::Counter(value) => ("counter", value.to_string()),
                MetricValue::Gauge(value) => ("gauge", value.to_string()),
            };
            output.push_str("# TYPE ");
            output.push_str(name);
            output.push(' ');
            output.push_str(kind);
            output.push('\n');
            output.push_str(name);
            output.push(' ');
            output.push_str(&rendered);
            output.push('\n');
        }
        output
    }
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
    #[error("metric `{0}` cannot be both a counter and a gauge")]
    TypeConflict(String),
    #[error("gauge `{0}` must be a finite number")]
    NonFiniteGauge(String),
}

#[cfg(test)]
mod tests {
    use super::*;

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
