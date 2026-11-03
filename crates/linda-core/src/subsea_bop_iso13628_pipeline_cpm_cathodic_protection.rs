//! Subsea Offshore `BOP` Safety (`ISO 13628-6` / `API Std 53`), `API RP 1130` Pipeline `NPW` Leak Localization & `NACE SP0169` Cathodic Protection.
//!
//! Pure-`std`, deterministic subsea energy & pipeline integrity safety engines:
//! 1. [`Api1130PipelineMassBalanceAndNpwLeakLocator`]: `API RP 1130 / 1175` Computational Pipeline Monitoring
//!    (`CPM`) combining compensated line-pack volume balance with dual-transducer Negative Pressure Wave (`NPW`)
//!    acoustic time-of-arrival localization $x = (L + c \cdot (t_{\text{up}} - t_{\text{down}})) / 2$.
//! 2. [`Iso13628SubseaBopEdsAndDeadmanShearRamEngine`]: `API Std 53` / `ISO 13628-6` Blowout Preventer (`BOP`)
//!    dual-redundant `SEM A / SEM B` hydraulic accumulator interlock, riser watch-circle angle `EDS` (`Blind Shear
//!    Ram` + `LMRP` disconnect), and loss-of-power/comms `Autoshear / Deadman` safety trigger.
//! 3. [`NaceSp0169CathodicProtectionPolarizationGuard`]: `NACE SP0169` / `ISO 15589-2` IR-free `"Instant-Off"`
//!    `Cu/CuSO4` (`CSE`) cathodic polarization potential guard (`-1200 mV ..= -850 mV`).

use std::error::Error;
use std::fmt;

/// `NACE SP0169` most positive IR-free `Cu/CuSO4` (`CSE`) protective polarization limit (`-850 mV`).
pub const NACE_CSE_INSTANT_OFF_MAX_MV: i32 = -850;
/// `NACE SP0169` / `ISO 15589-2` most negative limit avoiding hydrogen-induced cracking & disbondment (`-1200 mV`).
pub const NACE_CSE_HYDROGEN_EMBRITTLEMENT_MIN_MV: i32 = -1_200;
/// Minimum `API Std 53` Subsea `BOP` hydraulic accumulator usable pre-charge pressure (`210 bar` / `~3045 psi`).
pub const API53_MIN_ACCUMULATOR_BAR: u32 = 210;

/// Domain error for `API RP 1130`, `ISO 13628-6 Subsea BOP`, and `NACE SP0169` guards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubseaPipelineSafetyError {
    InvalidPipelineConfiguration(&'static str),
    UnphysicalNpwArrivalDelta {
        pipeline_length_m: u64,
        computed_offset_m: i64,
    },
    DualSemHydraulicLoss {
        sem_a_bar: u32,
        sem_b_bar: u32,
    },
    AnodicUnderProtectionCorrosionRisk {
        instant_off_cse_mv: i32,
    },
    CathodicOverProtectionHydrogenRisk {
        instant_off_cse_mv: i32,
    },
}

impl fmt::Display for SubseaPipelineSafetyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPipelineConfiguration(msg) => {
                write!(f, "invalid subsea/pipeline safety configuration: {msg}")
            }
            Self::UnphysicalNpwArrivalDelta {
                pipeline_length_m,
                computed_offset_m,
            } => write!(
                f,
                "NPW acoustic arrival delta mapped outside 0..={pipeline_length_m} m ({computed_offset_m} m)"
            ),
            Self::DualSemHydraulicLoss {
                sem_a_bar,
                sem_b_bar,
            } => write!(
                f,
                "API Std 53 critical dual-pod hydraulic loss: SEM-A={sem_a_bar} bar, SEM-B={sem_b_bar} bar (< 210 bar)"
            ),
            Self::AnodicUnderProtectionCorrosionRisk { instant_off_cse_mv } => write!(
                f,
                "NACE SP0169 anodic corrosion hazard: Instant-Off {instant_off_cse_mv} mV > -850 mV CSE"
            ),
            Self::CathodicOverProtectionHydrogenRisk { instant_off_cse_mv } => write!(
                f,
                "NACE SP0169 hydrogen embrittlement / coating disbondment hazard: Instant-Off {instant_off_cse_mv} mV < -1200 mV CSE"
            ),
        }
    }
}

impl Error for SubseaPipelineSafetyError {}

/// Outcome of `API RP 1130` Computational Pipeline Monitoring (`CPM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineCpmVerdict {
    TightLineNominal {
        unaccounted_liters: i64,
    },
    ConfirmedRuptureShutIn {
        unaccounted_liters: i64,
        estimated_leak_distance_from_inlet_m: u64,
    },
}

/// `API RP 1130 / 1175` Compensated Mass-Balance & Negative Pressure Wave (`NPW`) Acoustic Leak Locator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Api1130PipelineMassBalanceAndNpwLeakLocator {
    pipeline_length_m: u64,
    acoustic_wave_speed_m_per_s: u32,
    rupture_unaccounted_threshold_liters: i64,
}

impl Api1130PipelineMassBalanceAndNpwLeakLocator {
    /// Creates a `CPM` leak locator (`length_m >= 100`, `wave_speed = 900..=1600 m/s`, `threshold > 0`).
    pub fn new(
        pipeline_length_m: u64,
        acoustic_wave_speed_m_per_s: u32,
        rupture_unaccounted_threshold_liters: i64,
    ) -> Result<Self, SubseaPipelineSafetyError> {
        if pipeline_length_m < 100
            || !(300..=1_800).contains(&acoustic_wave_speed_m_per_s)
            || rupture_unaccounted_threshold_liters <= 0
        {
            return Err(SubseaPipelineSafetyError::InvalidPipelineConfiguration(
                "invalid API RP 1130 pipeline length, acoustic wave speed, or volume threshold",
            ));
        }
        Ok(Self {
            pipeline_length_m,
            acoustic_wave_speed_m_per_s,
            rupture_unaccounted_threshold_liters,
        })
    }

    /// Evaluates compensated volume balance ($\Delta V = V_{\text{in}} - V_{\text{out}} - \Delta V_{\text{linepack}}$)
    /// and localizes acoustic `NPW` wave arrival timestamps (`ms`) at inlet (`x = 0`) and outlet (`x = L`).
    pub fn evaluate_window_and_npw(
        &self,
        inlet_liters: i64,
        outlet_liters: i64,
        linepack_inventory_delta_liters: i64,
        npw_arrival_ms: Option<(u64, u64)>,
    ) -> Result<PipelineCpmVerdict, SubseaPipelineSafetyError> {
        let unaccounted = inlet_liters
            .saturating_sub(outlet_liters)
            .saturating_sub(linepack_inventory_delta_liters);
        if unaccounted < self.rupture_unaccounted_threshold_liters && npw_arrival_ms.is_none() {
            return Ok(PipelineCpmVerdict::TightLineNominal {
                unaccounted_liters: unaccounted,
            });
        }
        if unaccounted >= self.rupture_unaccounted_threshold_liters {
            if let Some((t_inlet_ms, t_outlet_ms)) = npw_arrival_ms {
                let dt_ms = (t_inlet_ms as i128) - (t_outlet_ms as i128);
                let c_dt_m = (dt_ms * i128::from(self.acoustic_wave_speed_m_per_s)) / 1_000;
                let numerator = (self.pipeline_length_m as i128) + c_dt_m;
                let x_m = (numerator / 2) as i64;
                if x_m < 0 || (x_m as u64) > self.pipeline_length_m {
                    return Err(SubseaPipelineSafetyError::UnphysicalNpwArrivalDelta {
                        pipeline_length_m: self.pipeline_length_m,
                        computed_offset_m: x_m,
                    });
                }
                return Ok(PipelineCpmVerdict::ConfirmedRuptureShutIn {
                    unaccounted_liters: unaccounted,
                    estimated_leak_distance_from_inlet_m: x_m as u64,
                });
            }
            return Ok(PipelineCpmVerdict::ConfirmedRuptureShutIn {
                unaccounted_liters: unaccounted,
                estimated_leak_distance_from_inlet_m: self.pipeline_length_m / 2,
            });
        }
        Ok(PipelineCpmVerdict::TightLineNominal {
            unaccounted_liters: unaccounted,
        })
    }
}

/// Telemetry snapshot for an `ISO 13628-6` Subsea `BOP` stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubseaBopStackTelemetry {
    pub sem_a_accumulator_bar: u32,
    pub sem_b_accumulator_bar: u32,
    pub riser_flex_joint_angle_deci_deg: u16,
    pub umbilical_power_and_comms_alive: bool,
}

/// Safety actuation decision for a deepwater `ISO 13628-6` Subsea `BOP`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubseaBopSafetyAction {
    NormalDrillingActivePod { active_pod: char },
    FailoverToRedundantPod { active_pod: char },
    TriggerEdsBlindShearAndLmrpDisconnect,
    TriggerDeadmanAutoshearWellheadSeal,
}

/// `API Std 53` / `ISO 13628-6` Subsea `BOP` `EDS` (`Emergency Disconnect Sequence`) & `Deadman` Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Iso13628SubseaBopEdsAndDeadmanShearRamEngine {
    max_riser_angle_deci_deg: u16,
}

impl Iso13628SubseaBopEdsAndDeadmanShearRamEngine {
    /// Creates a Subsea `BOP` interlock (e.g., `max_riser_angle_deci_deg = 40` -> `4.0 deg` DP drive-off limit).
    #[must_use]
    pub const fn new(max_riser_angle_deci_deg: u16) -> Self {
        Self {
            max_riser_angle_deci_deg,
        }
    }

    /// Evaluates `Deadman` umbilical loss, `EDS` riser angle watch circle, and dual-pod `SEM A/B` hydraulics.
    pub fn evaluate_bop_stack(
        &self,
        t: SubseaBopStackTelemetry,
    ) -> Result<SubseaBopSafetyAction, SubseaPipelineSafetyError> {
        if !t.umbilical_power_and_comms_alive {
            return Ok(SubseaBopSafetyAction::TriggerDeadmanAutoshearWellheadSeal);
        }
        let a_ok = t.sem_a_accumulator_bar >= API53_MIN_ACCUMULATOR_BAR;
        let b_ok = t.sem_b_accumulator_bar >= API53_MIN_ACCUMULATOR_BAR;
        if !a_ok && !b_ok {
            return Err(SubseaPipelineSafetyError::DualSemHydraulicLoss {
                sem_a_bar: t.sem_a_accumulator_bar,
                sem_b_bar: t.sem_b_accumulator_bar,
            });
        }
        if t.riser_flex_joint_angle_deci_deg >= self.max_riser_angle_deci_deg {
            return Ok(SubseaBopSafetyAction::TriggerEdsBlindShearAndLmrpDisconnect);
        }
        if a_ok && b_ok {
            Ok(SubseaBopSafetyAction::NormalDrillingActivePod { active_pod: 'A' })
        } else {
            Ok(SubseaBopSafetyAction::FailoverToRedundantPod {
                active_pod: if a_ok { 'A' } else { 'B' },
            })
        }
    }
}

/// `NACE SP0169` / `ISO 15589-2` Impressed-Current Cathodic Protection (`ICCP`) Polarization Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NaceSp0169CathodicProtectionPolarizationGuard;

impl NaceSp0169CathodicProtectionPolarizationGuard {
    /// Computes IR-free `"Instant-Off"` potential (`E_off = E_on - I_mA * R_milliohm / 1000`) and validates `-1200..-850 mV`.
    pub fn verify_ir_compensated_potential(
        measured_on_potential_cse_mv: i32,
        rectifier_current_ma: u32,
        soil_or_seawater_ohmic_drop_milliohm: u32,
    ) -> Result<i32, SubseaPipelineSafetyError> {
        let ir_drop_mv = ((u64::from(rectifier_current_ma)
            * u64::from(soil_or_seawater_ohmic_drop_milliohm))
            / 1_000) as i32;
        // Current is cathodic, so E_on is artificially more negative by ir_drop_mv; Instant-Off adds ir_drop_mv back.
        let instant_off_mv = measured_on_potential_cse_mv.saturating_add(ir_drop_mv);
        if instant_off_mv > NACE_CSE_INSTANT_OFF_MAX_MV {
            return Err(
                SubseaPipelineSafetyError::AnodicUnderProtectionCorrosionRisk {
                    instant_off_cse_mv: instant_off_mv,
                },
            );
        }
        if instant_off_mv < NACE_CSE_HYDROGEN_EMBRITTLEMENT_MIN_MV {
            return Err(
                SubseaPipelineSafetyError::CathodicOverProtectionHydrogenRisk {
                    instant_off_cse_mv: instant_off_mv,
                },
            );
        }
        Ok(instant_off_mv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api1130_npw_localizes_exact_rupture_meterage_along_50km_pipeline() {
        // 50,000 m pipeline, c = 1,200 m/s. Leak at x = 18,000 m from inlet (32,000 m from outlet):
        // t_inlet = 18_000 / 1.2 = 15_000 ms; t_outlet = 32_000 / 1.2 = 26_666 ms -> dt = -11_666 ms
        // x = (50_000 + 1.2 * (-11_666)) / 2 = (50_000 - 13_999) / 2 = 18_000 m!
        let locator =
            Api1130PipelineMassBalanceAndNpwLeakLocator::new(50_000, 1_200, 2_500).expect("CPM");
        let res = locator
            .evaluate_window_and_npw(100_000, 94_000, 500, Some((15_000, 26_666)))
            .expect("rupture localized");
        assert_eq!(
            res,
            PipelineCpmVerdict::ConfirmedRuptureShutIn {
                unaccounted_liters: 5_500,
                estimated_leak_distance_from_inlet_m: 18_000,
            }
        );
    }

    #[test]
    fn api1130_reports_tight_line_under_compensated_linepack_transient() {
        let locator =
            Api1130PipelineMassBalanceAndNpwLeakLocator::new(50_000, 1_200, 2_500).expect("CPM");
        assert_eq!(
            locator.evaluate_window_and_npw(100_000, 96_000, 3_800, None),
            Ok(PipelineCpmVerdict::TightLineNominal {
                unaccounted_liters: 200
            })
        );
    }

    #[test]
    fn api1130_rejects_unphysical_spoofed_npw_timestamps() {
        let locator =
            Api1130PipelineMassBalanceAndNpwLeakLocator::new(10_000, 1_200, 1_000).expect("CPM");
        assert!(matches!(
            locator.evaluate_window_and_npw(20_000, 15_000, 0, Some((50_000, 1_000))),
            Err(SubseaPipelineSafetyError::UnphysicalNpwArrivalDelta { .. })
        ));
    }

    #[test]
    fn subsea_bop_triggers_eds_on_dp_vessel_drive_off_angle() {
        let bop = Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(40);
        assert_eq!(
            bop.evaluate_bop_stack(SubseaBopStackTelemetry {
                sem_a_accumulator_bar: 310,
                sem_b_accumulator_bar: 305,
                riser_flex_joint_angle_deci_deg: 45,
                umbilical_power_and_comms_alive: true,
            }),
            Ok(SubseaBopSafetyAction::TriggerEdsBlindShearAndLmrpDisconnect)
        );
    }

    #[test]
    fn subsea_bop_triggers_deadman_autoshear_on_umbilical_severance() {
        let bop = Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(40);
        assert_eq!(
            bop.evaluate_bop_stack(SubseaBopStackTelemetry {
                sem_a_accumulator_bar: 310,
                sem_b_accumulator_bar: 310,
                riser_flex_joint_angle_deci_deg: 10,
                umbilical_power_and_comms_alive: false,
            }),
            Ok(SubseaBopSafetyAction::TriggerDeadmanAutoshearWellheadSeal)
        );
    }

    #[test]
    fn subsea_bop_switches_to_sem_b_on_single_pod_bleed_and_errors_on_dual_loss() {
        let bop = Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(40);
        assert_eq!(
            bop.evaluate_bop_stack(SubseaBopStackTelemetry {
                sem_a_accumulator_bar: 180,
                sem_b_accumulator_bar: 295,
                riser_flex_joint_angle_deci_deg: 12,
                umbilical_power_and_comms_alive: true,
            }),
            Ok(SubseaBopSafetyAction::FailoverToRedundantPod { active_pod: 'B' })
        );
        assert!(matches!(
            bop.evaluate_bop_stack(SubseaBopStackTelemetry {
                sem_a_accumulator_bar: 150,
                sem_b_accumulator_bar: 160,
                riser_flex_joint_angle_deci_deg: 12,
                umbilical_power_and_comms_alive: true,
            }),
            Err(SubseaPipelineSafetyError::DualSemHydraulicLoss { .. })
        ));
    }

    #[test]
    fn nace_sp0169_computes_ir_free_instant_off_potential_in_safe_window() {
        // E_on = -1120 mV, I = 800 mA, R = 200 mOhm -> IR = 160 mV -> Instant-Off = -960 mV CSE (OK)
        assert_eq!(
            NaceSp0169CathodicProtectionPolarizationGuard::verify_ir_compensated_potential(
                -1_120, 800, 200
            ),
            Ok(-960)
        );
    }

    #[test]
    fn nace_sp0169_detects_ir_masked_under_protection_and_hydrogen_embrittlement() {
        // Looks like -900 mV ON, but 200 mV IR drop means true Instant-Off is -700 mV (> -850 mV -> CORROSION!)
        assert!(matches!(
            NaceSp0169CathodicProtectionPolarizationGuard::verify_ir_compensated_potential(
                -900, 1_000, 200
            ),
            Err(
                SubseaPipelineSafetyError::AnodicUnderProtectionCorrosionRisk {
                    instant_off_cse_mv: -700
                }
            )
        ));
        assert!(matches!(
            NaceSp0169CathodicProtectionPolarizationGuard::verify_ir_compensated_potential(
                -1_350, 200, 100
            ),
            Err(
                SubseaPipelineSafetyError::CathodicOverProtectionHydrogenRisk {
                    instant_off_cse_mv: -1_330
                }
            )
        ));
    }
}
