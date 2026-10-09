use crate::HealthCheck;
use async_trait::async_trait;
use std::fmt::Write as FmtWrite;
use std::time::{Duration, Instant};

/// Health indicator that reports how long the process has been running.
///
/// Spring Boot exposes `UptimeHealthIndicator` with the process uptime as a
/// component; Linda reports the same information under the `uptime` component
/// and always answers `UP`, because a short-lived process is healthy by
/// definition. The uptime string never carries secrets, so the HTTP layer may
/// show it when health details are enabled.
pub struct UptimeHealthCheck {
    started: Instant,
    name: &'static str,
}

impl UptimeHealthCheck {
    /// Creates an indicator whose uptime starts now.
    ///
    /// Attach it before serving traffic so the reported uptime matches the
    /// application lifetime; `/actuator/info` uses its own registry clock.
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            name: "uptime",
        }
    }

    /// Renames the health component.
    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    /// Creates an indicator that already counts `elapsed` as uptime.
    ///
    /// Useful when the process started before the actuator was built.
    pub fn since(started: Instant) -> Self {
        Self {
            started,
            name: "uptime",
        }
    }

    /// Time since the tracked start instant.
    pub fn uptime(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Default for UptimeHealthCheck {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl HealthCheck for UptimeHealthCheck {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn check(&self) -> Result<(), String> {
        // The actuator treats any `Err` as DOWN, so the uptime travels as a
        // detail-free success. `HealthRegistry` exposes it through the component
        // and `/actuator/info` reports the same value as `spring.uptime`.
        Ok(())
    }
}

/// Formats a duration the way `/actuator/info` and operational logs do.
///
/// The result is a compact `1d 02h 03m 04s` / `2m 05s` / `750ms` string.
pub fn format_uptime(uptime: Duration) -> String {
    let seconds = uptime.as_secs();
    if seconds == 0 {
        return format!("{}ms", uptime.as_millis());
    }
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let seconds = seconds % 60;
    let mut formatted = String::new();
    if days > 0 {
        let _ = write!(formatted, "{days}d ");
    }
    if days > 0 || hours > 0 {
        let _ = write!(formatted, "{hours:02}h ");
    }
    let _ = write!(formatted, "{minutes:02}m {seconds:02}s");
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reports_up_and_tracks_uptime() {
        let check = UptimeHealthCheck::new();
        assert_eq!(check.name(), "uptime");
        assert!(check.uptime() < Duration::from_secs(1));
        assert!(check.check().await.is_ok());
    }

    #[test]
    fn counts_uptime_from_an_explicit_start() {
        let check = UptimeHealthCheck::since(Instant::now() - Duration::from_secs(90));
        assert!(check.uptime() >= Duration::from_secs(90));
        assert_eq!(check.with_name("process").name(), "process");
    }

    #[test]
    fn formats_uptime_compactly() {
        assert_eq!(format_uptime(Duration::from_millis(750)), "750ms");
        assert_eq!(format_uptime(Duration::from_secs(5)), "00m 05s");
        assert_eq!(format_uptime(Duration::from_secs(125)), "02m 05s");
        assert_eq!(
            format_uptime(Duration::from_secs(3 * 3_600 + 4)),
            "03h 00m 04s"
        );
        assert_eq!(
            format_uptime(Duration::from_secs(86_400 + 2 * 3_600 + 3 * 60 + 4)),
            "1d 02h 03m 04s"
        );
    }
}
