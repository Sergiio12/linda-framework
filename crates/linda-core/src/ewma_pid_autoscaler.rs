//! Control-Theoretic Anti-Windup PID + Little's Law ($L = \lambda W$) Predictive Autoscaler.
//!
//! Computes horizontal replica / worker pool targets without reactive thrashing by combining:
//! 1. **Little's Law Feed-Forward Concurrency**: $\lceil \lambda_{\text{ewma}} \cdot W_{\text{target}} / C_{\text{per\_replica}} \rceil$.
//! 2. **Clamped Anti-Windup PID Feedback** on utilization error $e(t) = u_{\text{obs}}(t) - u_{\text{target}}$,
//!    using derivative-on-measurement (`Kd * du/dt`) to prevent setpoint-change spikes.
//! 3. **Asymmetric Scale-Down Cooldown Hysteresis** so transient lulls never drop warm capacity prematurely.

use crate::architecture::DomainError;
use std::sync::Mutex;

/// Tunable control-loop parameters for [`PredictivePidAutoscaler`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PidAutoscalerConfig {
    pub min_replicas: u32,
    pub max_replicas: u32,
    pub target_utilization: f64,
    pub per_replica_concurrency: f64,
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub scale_down_cooldown_ticks: u32,
}

impl Default for PidAutoscalerConfig {
    fn default() -> Self {
        Self {
            min_replicas: 1,
            max_replicas: 64,
            target_utilization: 0.70,
            per_replica_concurrency: 64.0,
            kp: 4.0,
            ki: 0.5,
            kd: 0.25,
            scale_down_cooldown_ticks: 5,
        }
    }
}

/// Output of one control-loop evaluation step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoscalerDecision {
    pub recommended_replicas: u32,
    pub littles_law_feedforward: u32,
    pub pid_adjustment: f64,
    pub clamped_integral: f64,
    pub cooldown_blocked_scale_down: bool,
}

#[derive(Debug)]
struct LoopState {
    current_replicas: u32,
    ewma_arrival_rps: f64,
    integral_error: f64,
    prev_utilization: Option<f64>,
    ticks_since_scale_up: u32,
}

/// Thread-safe predictive PID + Little's Law autoscaler.
#[derive(Debug)]
pub struct PredictivePidAutoscaler {
    cfg: PidAutoscalerConfig,
    inner: Mutex<LoopState>,
}

impl PredictivePidAutoscaler {
    pub fn new(cfg: PidAutoscalerConfig) -> Result<Self, DomainError> {
        if cfg.min_replicas == 0 || cfg.min_replicas > cfg.max_replicas || cfg.max_replicas > 65_535
        {
            return Err(DomainError::validation(
                "invalid_pid_replica_bounds",
                "Autoscaler requires `1 <= min_replicas <= max_replicas <= 65535`",
            ));
        }
        if !(0.10..=0.95).contains(&cfg.target_utilization) {
            return Err(DomainError::validation(
                "invalid_target_utilization",
                "Autoscaler `target_utilization` must be within `[0.10, 0.95]`",
            ));
        }
        if !cfg.per_replica_concurrency.is_finite() || cfg.per_replica_concurrency <= 0.0 {
            return Err(DomainError::validation(
                "invalid_per_replica_concurrency",
                "Autoscaler `per_replica_concurrency` must be finite and positive",
            ));
        }
        if cfg.kp < 0.0 || cfg.ki < 0.0 || cfg.kd < 0.0 {
            return Err(DomainError::validation(
                "negative_pid_gains",
                "PID gains `(kp, ki, kd)` must be non-negative",
            ));
        }

        Ok(Self {
            cfg,
            inner: Mutex::new(LoopState {
                current_replicas: cfg.min_replicas,
                ewma_arrival_rps: 0.0,
                integral_error: 0.0,
                prev_utilization: None,
                ticks_since_scale_up: cfg.scale_down_cooldown_ticks,
            }),
        })
    }

    pub const fn config(&self) -> PidAutoscalerConfig {
        self.cfg
    }

    /// Evaluates one control step given instantaneous `arrival_rps`, `p95_service_time_secs`, and `observed_utilization`.
    pub fn evaluate_tick(
        &self,
        arrival_rps: f64,
        p95_service_time_secs: f64,
        observed_utilization: f64,
    ) -> AutoscalerDecision {
        let clean_rps = arrival_rps.max(0.0);
        let clean_w = p95_service_time_secs.clamp(0.000_1, 300.0);
        let clean_u = observed_utilization.clamp(0.0, 2.0);

        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        guard.ewma_arrival_rps = if guard.ewma_arrival_rps <= 0.0 {
            clean_rps
        } else {
            0.6 * clean_rps + 0.4 * guard.ewma_arrival_rps
        };

        // 1. Little's Law Feed-Forward: L = lambda * W, scaled by target_utilization
        let effective_capacity = self.cfg.per_replica_concurrency * self.cfg.target_utilization;
        let ff_raw = (guard.ewma_arrival_rps * clean_w / effective_capacity).ceil();
        let littles_law_feedforward =
            (ff_raw as u32).clamp(self.cfg.min_replicas, self.cfg.max_replicas);

        // 2. Clamped Anti-Windup PID feedback on utilization error
        let err = clean_u - self.cfg.target_utilization;
        let max_span = f64::from(self.cfg.max_replicas);
        guard.integral_error = (guard.integral_error + err).clamp(-max_span, max_span);
        let deriv = match guard.prev_utilization {
            Some(prev_u) => clean_u - prev_u,
            None => 0.0,
        };
        guard.prev_utilization = Some(clean_u);

        let pid_adjustment =
            (self.cfg.kp * err) + (self.cfg.ki * guard.integral_error) + (self.cfg.kd * deriv);
        let desired_f64 = (f64::from(littles_law_feedforward) + pid_adjustment).round();
        let bounded =
            (desired_f64.max(0.0) as u32).clamp(self.cfg.min_replicas, self.cfg.max_replicas);

        // 3. Asymmetric Scale-Down Cooldown Hysteresis
        let mut cooldown_blocked_scale_down = false;
        let recommended = if bounded > guard.current_replicas {
            guard.current_replicas = bounded;
            guard.ticks_since_scale_up = 0;
            bounded
        } else if bounded < guard.current_replicas {
            guard.ticks_since_scale_up = guard.ticks_since_scale_up.saturating_add(1);
            if guard.ticks_since_scale_up <= self.cfg.scale_down_cooldown_ticks {
                cooldown_blocked_scale_down = true;
                guard.current_replicas
            } else {
                guard.current_replicas = bounded;
                bounded
            }
        } else {
            guard.ticks_since_scale_up = guard.ticks_since_scale_up.saturating_add(1);
            bounded
        };

        AutoscalerDecision {
            recommended_replicas: recommended,
            littles_law_feedforward,
            pid_adjustment,
            clamped_integral: guard.integral_error,
            cooldown_blocked_scale_down,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_and_littles_law_scale_up_fast_on_traffic_surge_and_clamp_integral_windup() {
        let cfg = PidAutoscalerConfig {
            min_replicas: 2,
            max_replicas: 32,
            target_utilization: 0.70,
            per_replica_concurrency: 50.0,
            kp: 4.0,
            ki: 0.8,
            kd: 0.5,
            scale_down_cooldown_ticks: 3,
        };
        let scaler = PredictivePidAutoscaler::new(cfg).expect("valid PID autoscaler");

        // Surge: 1,000 RPS * 0.40s service time = 400 concurrent requests -> ~12+ replicas needed!
        let mut last = scaler.evaluate_tick(1_000.0, 0.40, 0.95);
        for _ in 0..5 {
            last = scaler.evaluate_tick(1_000.0, 0.40, 0.95);
        }
        assert!(last.recommended_replicas >= 8);
        assert!(last.recommended_replicas <= 32);

        // Extreme overload hits ceiling `max_replicas = 32` while clamping anti-windup integral!
        for _ in 0..30 {
            last = scaler.evaluate_tick(10_000.0, 1.0, 1.0);
        }
        assert_eq!(last.recommended_replicas, 32);
        assert!(last.clamped_integral <= 32.0);
    }

    #[test]
    fn asymmetric_cooldown_prevents_premature_scale_down_oscillation_and_validates_bounds() {
        let cfg = PidAutoscalerConfig {
            min_replicas: 2,
            max_replicas: 20,
            target_utilization: 0.65,
            per_replica_concurrency: 40.0,
            kp: 3.0,
            ki: 0.5,
            kd: 0.2,
            scale_down_cooldown_ticks: 3,
        };
        let scaler = PredictivePidAutoscaler::new(cfg).expect("valid scaler");
        let up = scaler.evaluate_tick(800.0, 0.50, 0.92);
        assert!(up.recommended_replicas >= 6);

        // Immediate lull on ticks 1, 2, & 3 must hold replicas due to `scale_down_cooldown_ticks = 3`!
        let hold1 = scaler.evaluate_tick(20.0, 0.05, 0.10);
        assert!(hold1.cooldown_blocked_scale_down);
        assert_eq!(hold1.recommended_replicas, up.recommended_replicas);

        let hold2 = scaler.evaluate_tick(20.0, 0.05, 0.10);
        assert!(hold2.cooldown_blocked_scale_down);

        let hold3 = scaler.evaluate_tick(20.0, 0.05, 0.10);
        assert!(hold3.cooldown_blocked_scale_down);

        // On tick 4 (> 3 cooldown ticks), safe scale-down engages while respecting `min_replicas = 2`
        let down = scaler.evaluate_tick(20.0, 0.05, 0.10);
        assert!(!down.cooldown_blocked_scale_down);
        assert!(down.recommended_replicas < up.recommended_replicas);
        assert!(down.recommended_replicas >= 2);

        let mut bad = cfg;
        bad.min_replicas = 0;
        assert!(PredictivePidAutoscaler::new(bad).is_err());
    }
}
