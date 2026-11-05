//! Earthquake Early Warning (`EEW` Allen `STA/LTA` + `Eurocode 8 EN 1998-1` `PGA`), Structural
//! Health Monitoring (`SHM` Thermal-Compensated Modal Eigenfrequency Drift), and `NOAA DART`
//! Deep-Ocean Tsunameter Bottom Pressure Recorder (`BPR`) Wave-Train Detection.
//!
//! Built with Clean Architecture, SOLID principles, pure integer fixed-point math, and zero panics (`AUD-07`).

use std::error::Error;
use std::fmt;

/// Standard gravity in micro-$g$ (`1,000,000 ug = 1.0 g = 9.80665 m/s^2`).
pub const ONE_G_IN_MICRO_G: u64 = 1_000_000;

/// Minimum consecutive `15 s` `NOAA DART` BPR samples required to confirm a long-period tsunami wave train (`3`).
pub const DART_TSUNAMI_CONFIRMATION_SAMPLES: usize = 3;

/// Domain error returned by Seismic EEW, Structural SHM, and DART Tsunami engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeismicShmsTsunamiError {
    /// Invalid STA/LTA window length or Eurocode 8 PGA threshold configuration.
    InvalidSeismicConfiguration(&'static str),
    /// Waveform sample slice shorter than `lta_window_len`.
    InsufficientWaveformSamples { provided: usize, minimum: usize },
    /// Invalid baseline structural eigenfrequency (`f0_milli_hz == 0`).
    InvalidModalBaseline(&'static str),
    /// Invalid DART BPR tsunami water-column threshold (`threshold_mm == 0`).
    InvalidDartThreshold,
}

impl fmt::Display for SeismicShmsTsunamiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSeismicConfiguration(msg) => {
                write!(f, "invalid seismic EEW configuration: {msg}")
            }
            Self::InsufficientWaveformSamples { provided, minimum } => write!(
                f,
                "insufficient accelerometer samples: got {provided}, need at least {minimum}"
            ),
            Self::InvalidModalBaseline(msg) => write!(f, "invalid SHM modal baseline: {msg}"),
            Self::InvalidDartThreshold => {
                f.write_str("DART BPR tsunami threshold_mm must be greater than zero")
            }
        }
    }
}

impl Error for SeismicShmsTsunamiError {}

/// Exact integer floor square root ($\lfloor \sqrt{n} \rfloor$) via Newton-Heron iteration.
#[must_use]
pub const fn integer_sqrt_u128(n: u128) -> u64 {
    if n <= 1 {
        return n as u64;
    }
    let mut x0 = 1_u128 << ((128 - n.leading_zeros()).div_ceil(2));
    loop {
        let x1 = (x0 + n / x0) / 2;
        if x1 >= x0 {
            return x0 as u64;
        }
        x0 = x1;
    }
}

/// `Eurocode 8 EN 1998-1` & Earthquake Early Warning (`EEW`) automated protection verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeismicResponseVerdict {
    /// Ambient micro-tremor noise below STA/LTA P-wave trigger and OBE threshold.
    QuietBackground,
    /// P-wave arrival picked or Operating Basis Earthquake (`OBE`) threshold reached: slow trains & park elevators.
    OperatingBasisEarthquakeAlert,
    /// Safe Shutdown Earthquake (`SSE`) PGA exceeded: close gas valves, trip turbines, and isolate high-voltage buses!
    SafeShutdownEarthquakeScram,
}

/// Summary telemetry produced by `SeismicPWaveStaLtaAndPgaIntensityEngine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeismicEewEvaluation {
    /// Allen `STA/LTA` energy ratio scaled by `100` (`450` = `4.50x`).
    pub sta_lta_centi_ratio: u64,
    /// Triaxial vector-norm Peak Ground Acceleration (`PGA`) in milli-$g$ (`250` = `0.25 g`).
    pub pga_milli_g: u64,
    /// Automated civil/industrial protection decision.
    pub verdict: SeismicResponseVerdict,
}

/// Real-time Allen `STA/LTA` P-wave picker and `Eurocode 8` triaxial `PGA` intensity classifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeismicPWaveStaLtaAndPgaIntensityEngine {
    sta_window_len: usize,
    lta_window_len: usize,
    pwave_trigger_centi_ratio: u64,
    obe_pga_milli_g: u64,
    sse_pga_milli_g: u64,
}

impl SeismicPWaveStaLtaAndPgaIntensityEngine {
    /// Constructs an `EEW` engine with `STA`/`LTA` sample lengths and `OBE`/`SSE` `PGA` thresholds (in milli-$g$).
    pub fn new(
        sta_window_len: usize,
        lta_window_len: usize,
        pwave_trigger_centi_ratio: u64,
        obe_pga_milli_g: u64,
        sse_pga_milli_g: u64,
    ) -> Result<Self, SeismicShmsTsunamiError> {
        if sta_window_len == 0 || lta_window_len <= sta_window_len {
            return Err(SeismicShmsTsunamiError::InvalidSeismicConfiguration(
                "require 0 < sta_window_len < lta_window_len",
            ));
        }
        if obe_pga_milli_g == 0 || sse_pga_milli_g <= obe_pga_milli_g {
            return Err(SeismicShmsTsunamiError::InvalidSeismicConfiguration(
                "require 0 < obe_pga_milli_g < sse_pga_milli_g",
            ));
        }
        Ok(Self {
            sta_window_len,
            lta_window_len,
            pwave_trigger_centi_ratio: pwave_trigger_centi_ratio.max(150),
            obe_pga_milli_g,
            sse_pga_milli_g,
        })
    }

    /// Evaluates triaxial gravity-subtracted strong-motion samples `(ax_ug, ay_ug, az_ug)` in micro-$g$.
    pub fn evaluate_triaxial_window(
        &self,
        samples_ug: &[(i32, i32, i32)],
    ) -> Result<SeismicEewEvaluation, SeismicShmsTsunamiError> {
        if samples_ug.len() < self.lta_window_len {
            return Err(SeismicShmsTsunamiError::InsufficientWaveformSamples {
                provided: samples_ug.len(),
                minimum: self.lta_window_len,
            });
        }
        let tail = &samples_ug[samples_ug.len() - self.lta_window_len..];
        let mut lta_energy_sum = 0_u128;
        let mut sta_energy_sum = 0_u128;
        let mut peak_norm_sq = 0_u128;
        let sta_start = self.lta_window_len - self.sta_window_len;

        for (idx, &(ax, ay, az)) in tail.iter().enumerate() {
            let ex = (ax as i128).unsigned_abs();
            let ey = (ay as i128).unsigned_abs();
            let ez = (az as i128).unsigned_abs();
            let norm_sq = ex
                .saturating_mul(ex)
                .saturating_add(ey.saturating_mul(ey))
                .saturating_add(ez.saturating_mul(ez));
            peak_norm_sq = peak_norm_sq.max(norm_sq);
            let char_fn = integer_sqrt_u128(norm_sq) as u128;
            if idx >= sta_start {
                sta_energy_sum = sta_energy_sum.saturating_add(char_fn);
            } else {
                lta_energy_sum = lta_energy_sum.saturating_add(char_fn);
            }
        }

        let sta_mean = sta_energy_sum / (self.sta_window_len as u128);
        let pre_event_len = (self.lta_window_len - self.sta_window_len) as u128;
        let lta_mean = (lta_energy_sum / pre_event_len).max(1);
        let sta_lta_centi_ratio = ((sta_mean.saturating_mul(100)) / lta_mean) as u64;
        let pga_milli_g = integer_sqrt_u128(peak_norm_sq) / 1_000;

        let verdict = if pga_milli_g >= self.sse_pga_milli_g {
            SeismicResponseVerdict::SafeShutdownEarthquakeScram
        } else if pga_milli_g >= self.obe_pga_milli_g
            || sta_lta_centi_ratio >= self.pwave_trigger_centi_ratio
        {
            SeismicResponseVerdict::OperatingBasisEarthquakeAlert
        } else {
            SeismicResponseVerdict::QuietBackground
        };

        Ok(SeismicEewEvaluation {
            sta_lta_centi_ratio,
            pga_milli_g,
            verdict,
        })
    }
}

/// Structural integrity health classification from `BridgeModalFrequencyDegradationTracker`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructuralModalHealthVerdict {
    /// Relative stiffness loss below warning threshold (`< warning_stiffness_loss_bps`).
    HealthyElasticSpan,
    /// Moderate stiffness degradation (`>= warning_stiffness_loss_bps`): dispatch NDT ultrasonic inspection.
    MicroCrackingInspectionRequired,
    /// Severe stiffness loss (`>= critical_stiffness_loss_bps`): close bridge/dam span for pier scour or tendon rupture!
    CriticalTendonOrScourClosure,
}

/// `ISO 14963` Structural Health Monitoring (`SHM`) modal eigenfrequency tracker with thermal compensation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeModalFrequencyDegradationTracker {
    baseline_f0_milli_hz: u64,
    reference_temp_deci_c: i32,
    thermal_coeff_uhz_per_deci_c: i64,
    warning_stiffness_loss_bps: u64,
    critical_stiffness_loss_bps: u64,
}

impl BridgeModalFrequencyDegradationTracker {
    /// Creates an SHM modal tracker ($\Delta K / K_0 \approx 2 \Delta f / f_0$ in basis points).
    pub fn new(
        baseline_f0_milli_hz: u64,
        reference_temp_deci_c: i32,
        thermal_coeff_uhz_per_deci_c: i64,
        warning_stiffness_loss_bps: u64,
        critical_stiffness_loss_bps: u64,
    ) -> Result<Self, SeismicShmsTsunamiError> {
        if baseline_f0_milli_hz < 50 {
            return Err(SeismicShmsTsunamiError::InvalidModalBaseline(
                "baseline eigenfrequency must be >= 50 mHz (0.05 Hz)",
            ));
        }
        if warning_stiffness_loss_bps == 0
            || critical_stiffness_loss_bps <= warning_stiffness_loss_bps
        {
            return Err(SeismicShmsTsunamiError::InvalidModalBaseline(
                "require 0 < warning_stiffness_loss_bps < critical_stiffness_loss_bps",
            ));
        }
        Ok(Self {
            baseline_f0_milli_hz,
            reference_temp_deci_c,
            thermal_coeff_uhz_per_deci_c,
            warning_stiffness_loss_bps,
            critical_stiffness_loss_bps,
        })
    }

    /// Evaluates observed fundamental frequency (`mHz`) at `ambient_temp_deci_c`, returning `(stiffness_loss_bps, verdict)`.
    #[must_use]
    pub fn evaluate_span_eigenfrequency(
        &self,
        observed_f_milli_hz: u64,
        ambient_temp_deci_c: i32,
    ) -> (u64, StructuralModalHealthVerdict) {
        let delta_t = i64::from(ambient_temp_deci_c) - i64::from(self.reference_temp_deci_c);
        // Steel/concrete softens slightly as temperature rises; compensate back to reference temperature
        let thermal_correction_mhz =
            (delta_t.saturating_mul(self.thermal_coeff_uhz_per_deci_c)) / 1_000;
        let corrected_f_mhz = (observed_f_milli_hz as i64)
            .saturating_add(thermal_correction_mhz)
            .max(1) as u64;

        let stiffness_loss_bps = if corrected_f_mhz >= self.baseline_f0_milli_hz {
            0
        } else {
            let df = self.baseline_f0_milli_hz - corrected_f_mhz;
            // dK/K0 ~= 2 * df / f0 -> scaled by 10_000 bps
            (df.saturating_mul(20_000)) / self.baseline_f0_milli_hz
        };

        let verdict = if stiffness_loss_bps >= self.critical_stiffness_loss_bps {
            StructuralModalHealthVerdict::CriticalTendonOrScourClosure
        } else if stiffness_loss_bps >= self.warning_stiffness_loss_bps {
            StructuralModalHealthVerdict::MicroCrackingInspectionRequired
        } else {
            StructuralModalHealthVerdict::HealthyElasticSpan
        };
        (stiffness_loss_bps, verdict)
    }
}

/// `NOAA DART` Bottom Pressure Recorder (`BPR`) deep-ocean tsunameter anomaly detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoaaDartBprTsunamiWaveletDetector {
    anomaly_threshold_mm: u32,
    consecutive_exceedances: usize,
}

impl NoaaDartBprTsunamiWaveletDetector {
    /// Creates a `NOAA DART` tsunameter detector triggering emergency acoustic telemetry on `>= 3` sustained exceedances.
    pub fn new(anomaly_threshold_mm: u32) -> Result<Self, SeismicShmsTsunamiError> {
        if anomaly_threshold_mm == 0 {
            return Err(SeismicShmsTsunamiError::InvalidDartThreshold);
        }
        Ok(Self {
            anomaly_threshold_mm,
            consecutive_exceedances: 0,
        })
    }

    /// Processes a `15 s` sea-floor pressure sample (`observed_column_mm` minus `predicted_tide_mm`), returning `true` when Emergency Mode triggers.
    pub fn ingest_bpr_sample(&mut self, observed_column_mm: i64, predicted_tide_mm: i64) -> bool {
        let residual_mm = (observed_column_mm - predicted_tide_mm).unsigned_abs();
        if residual_mm >= u64::from(self.anomaly_threshold_mm) {
            self.consecutive_exceedances += 1;
        } else {
            self.consecutive_exceedances = 0;
        }
        self.consecutive_exceedances >= DART_TSUNAMI_CONFIRMATION_SAMPLES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sta_lta_picks_p_wave_arrival_and_eurocode8_triggers_sse_scram_at_high_pga() {
        let eew = SeismicPWaveStaLtaAndPgaIntensityEngine::new(4, 16, 350, 80, 250)
            .expect("valid EEW config");
        let mut waveform = [(800_i32, 600_i32, 1_000_i32); 16]; // ~1.4 mg ambient noise
        let calm = eew.evaluate_triaxial_window(&waveform).expect("calm");
        assert_eq!(calm.verdict, SeismicResponseVerdict::QuietBackground);

        // Inject P-wave arrival (20 mg -> STA/LTA > 3.5x, PGA < 80 mg OBE)
        for sample in waveform[12..].iter_mut() {
            *sample = (12_000, 9_000, 15_000);
        }
        let pwave = eew.evaluate_triaxial_window(&waveform).expect("pwave");
        assert!(pwave.sta_lta_centi_ratio >= 350);
        assert_eq!(
            pwave.verdict,
            SeismicResponseVerdict::OperatingBasisEarthquakeAlert
        );

        // Inject destructive S-wave peak (300 mg >= 250 mg SSE)
        waveform[15] = (300_000, 0, 0);
        let sse = eew.evaluate_triaxial_window(&waveform).expect("sse");
        assert_eq!(sse.pga_milli_g, 300);
        assert_eq!(
            sse.verdict,
            SeismicResponseVerdict::SafeShutdownEarthquakeScram
        );
    }

    #[test]
    fn bridge_modal_tracker_compensates_summer_heating_and_flags_tendon_stiffness_loss() {
        // Baseline f0 = 1,200 mHz (1.20 Hz) at 20.0 C, thermal coeff = +150 uHz per 0.1 C
        let shm = BridgeModalFrequencyDegradationTracker::new(1_200, 200, 150, 300, 1_000)
            .expect("valid bridge SHM");
        // At 35.0 C (+150 deci-C), thermal drop is 22.5 mHz; observing 1,178 mHz restores ~1,200 mHz -> 0 bps loss!
        let (loss_hot, v_hot) = shm.evaluate_span_eigenfrequency(1_178, 350);
        assert_eq!(loss_hot, 0);
        assert_eq!(v_hot, StructuralModalHealthVerdict::HealthyElasticSpan);

        // At 20.0 C, drop to 1,120 mHz -> df = 80 mHz -> dK/K0 = 2 * 80 / 1200 = 13.33% (1,333 bps >= 1,000 bps)
        let (loss_dmg, v_dmg) = shm.evaluate_span_eigenfrequency(1_120, 200);
        assert_eq!(loss_dmg, 1_333);
        assert_eq!(
            v_dmg,
            StructuralModalHealthVerdict::CriticalTendonOrScourClosure
        );
    }

    #[test]
    fn noaa_dart_bpr_ignores_single_rayleigh_spike_and_confirms_three_sample_tsunami_wave() {
        let mut dart = NoaaDartBprTsunamiWaveletDetector::new(30).expect("30 mm tsunami threshold");
        // Single seismic Rayleigh spike (+85 mm) followed by normal astronomical tide -> false!
        assert!(!dart.ingest_bpr_sample(4_000_085, 4_000_000));
        assert!(!dart.ingest_bpr_sample(4_000_004, 4_000_000));

        // Sustained long-period tsunami crest (+42 mm, +48 mm, +51 mm) -> triggers Emergency Mode on 3rd sample!
        assert!(!dart.ingest_bpr_sample(4_000_042, 4_000_000));
        assert!(!dart.ingest_bpr_sample(4_000_048, 4_000_000));
        assert!(dart.ingest_bpr_sample(4_000_051, 4_000_000));
    }
}
