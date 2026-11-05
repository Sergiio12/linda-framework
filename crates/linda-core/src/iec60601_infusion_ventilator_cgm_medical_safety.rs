//! Class III Life-Critical Medical Device Alarms, Smart Drug-Library Infusion & Closed-Loop
//! Automated Insulin Delivery (`IEC 60601-1-8` / `IEC 60601-2-24` `DERS` Dose Error Reduction,
//! `ISO 80601-2-12` `ARDSNet` Lung-Protective Ventilation, and `FDA iCGM / ACE` Hybrid Closed-Loop
//! `IOB` Predictive Low-Glucose Suspend).
//!
//! Designed with Clean Architecture, SOLID single-responsibility safety interlocks, exact integer
//! clinical arithmetic, and zero panics in production code (`AUD-07`).

use std::error::Error;
use std::fmt;

/// `ARDSNet` lung-protective maximum plateau pressure (`30 cmH2O`).
pub const ARDSNET_MAX_PLATEAU_CM_H2O: u32 = 30;

/// `ARDSNet` lung-protective maximum alveolar driving pressure $\Delta P = P_{\text{plat}} - \text{PEEP}$ (`15 cmH2O`).
pub const ARDSNET_MAX_DRIVING_PRESSURE_CM_H2O: u32 = 15;

/// `ADA` / `FDA iCGM` Level 1 hypoglycemia threshold (`70 mg/dL`) triggering Predictive Low-Glucose Suspend (`PLGS`).
pub const CGM_LEVEL1_HYPOGLYCEMIA_MG_DL: i32 = 70;

/// `ADA` / `FDA iCGM` Level 2 urgent clinical hypoglycemia alarm threshold (`54 mg/dL`).
pub const CGM_LEVEL2_URGENT_LOW_MG_DL: i32 = 54;

/// Domain error returned by `IEC 60601` Infusion, `ISO 80601` Ventilator, and `AID` Closed-Loop guards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MedicalDeviceSafetyError {
    InvalidClinicalBounds(&'static str),
    DersHardMaxDoseExceeded {
        requested_ng_kg_min: u64,
        hard_max_ng_kg_min: u64,
    },
    DownstreamLineOcclusion {
        pressure_mmhg: u32,
        occlusion_limit_mmhg: u32,
    },
    AirInLineUltrasonicBubbleHazard {
        bubble_ul: u32,
        max_bubble_ul: u32,
    },
    BarotraumaHazardDetected {
        plateau_cm_h2o: u32,
        driving_pressure_cm_h2o: u32,
    },
    VentilatorCircuitDisconnectOrApnea {
        apnea_elapsed_ms: u64,
    },
    InsulinOnBoardCeilingExceeded {
        active_iob_milli_units: u64,
        max_iob_milli_units: u64,
    },
}

impl fmt::Display for MedicalDeviceSafetyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidClinicalBounds(msg) => write!(f, "invalid medical safety limit: {msg}"),
            Self::DersHardMaxDoseExceeded {
                requested_ng_kg_min,
                hard_max_ng_kg_min,
            } => write!(
                f,
                "IEC 60601-2-24 DERS hard ceiling blocked {requested_ng_kg_min} ng/kg/min (max {hard_max_ng_kg_min})"
            ),
            Self::DownstreamLineOcclusion {
                pressure_mmhg,
                occlusion_limit_mmhg,
            } => write!(
                f,
                "downstream IV occlusion {pressure_mmhg} mmHg >= limit {occlusion_limit_mmhg} mmHg"
            ),
            Self::AirInLineUltrasonicBubbleHazard {
                bubble_ul,
                max_bubble_ul,
            } => write!(
                f,
                "ultrasonic air-in-line {bubble_ul} uL >= venous embolism threshold {max_bubble_ul} uL"
            ),
            Self::BarotraumaHazardDetected {
                plateau_cm_h2o,
                driving_pressure_cm_h2o,
            } => write!(
                f,
                "ISO 80601-2-12 barotrauma alarm: Pplat={plateau_cm_h2o} cmH2O, dP={driving_pressure_cm_h2o} cmH2O"
            ),
            Self::VentilatorCircuitDisconnectOrApnea { apnea_elapsed_ms } => write!(
                f,
                "IEC 60601-1-8 high-priority apnea / circuit disconnect ({apnea_elapsed_ms} ms)"
            ),
            Self::InsulinOnBoardCeilingExceeded {
                active_iob_milli_units,
                max_iob_milli_units,
            } => write!(
                f,
                "AID IOB {active_iob_milli_units} mU exceeds safety ceiling {max_iob_milli_units} mU"
            ),
        }
    }
}

impl Error for MedicalDeviceSafetyError {}

/// Outcome of `IEC 60601-2-24` Smart Infusion Pump `DERS` evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfusionSafetyVerdict {
    InfusionPermittedWithinSoftRange,
    SoftMaxClinicianDoubleCheckRequired,
}

/// `IEC 60601-2-24` Smart Infusion Pump `DERS` (`Dose Error Reduction System`), Occlusion & Air-in-Line Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Iec60601DrugLibraryDoseErrorReductionGuard {
    soft_max_ng_kg_min: u64,
    hard_max_ng_kg_min: u64,
    max_occlusion_mmhg: u32,
    max_single_air_bubble_ul: u32,
}

impl Iec60601DrugLibraryDoseErrorReductionGuard {
    /// Creates a `DERS` drug-library profile (e.g., Norepinephrine `soft=300 ng/kg/min`, `hard=1000 ng/kg/min`, `300 mmHg`, `50 uL`).
    pub fn new(
        soft_max_ng_kg_min: u64,
        hard_max_ng_kg_min: u64,
        max_occlusion_mmhg: u32,
        max_single_air_bubble_ul: u32,
    ) -> Result<Self, MedicalDeviceSafetyError> {
        if soft_max_ng_kg_min == 0
            || hard_max_ng_kg_min <= soft_max_ng_kg_min
            || max_occlusion_mmhg == 0
            || max_single_air_bubble_ul == 0
        {
            return Err(MedicalDeviceSafetyError::InvalidClinicalBounds(
                "require 0 < soft_max < hard_max, max_occlusion_mmhg > 0, and max_air_ul > 0",
            ));
        }
        Ok(Self {
            soft_max_ng_kg_min,
            hard_max_ng_kg_min,
            max_occlusion_mmhg,
            max_single_air_bubble_ul,
        })
    }

    /// Evaluates IV infusion dose rate, downstream line pressure, and ultrasonic air-bubble sensor.
    pub fn evaluate_infusion_command(
        &self,
        requested_ng_kg_min: u64,
        downstream_pressure_mmhg: u32,
        detected_air_bubble_ul: u32,
    ) -> Result<InfusionSafetyVerdict, MedicalDeviceSafetyError> {
        if detected_air_bubble_ul >= self.max_single_air_bubble_ul {
            return Err(MedicalDeviceSafetyError::AirInLineUltrasonicBubbleHazard {
                bubble_ul: detected_air_bubble_ul,
                max_bubble_ul: self.max_single_air_bubble_ul,
            });
        }
        if downstream_pressure_mmhg >= self.max_occlusion_mmhg {
            return Err(MedicalDeviceSafetyError::DownstreamLineOcclusion {
                pressure_mmhg: downstream_pressure_mmhg,
                occlusion_limit_mmhg: self.max_occlusion_mmhg,
            });
        }
        if requested_ng_kg_min > self.hard_max_ng_kg_min {
            return Err(MedicalDeviceSafetyError::DersHardMaxDoseExceeded {
                requested_ng_kg_min,
                hard_max_ng_kg_min: self.hard_max_ng_kg_min,
            });
        }
        if requested_ng_kg_min > self.soft_max_ng_kg_min {
            Ok(InfusionSafetyVerdict::SoftMaxClinicianDoubleCheckRequired)
        } else {
            Ok(InfusionSafetyVerdict::InfusionPermittedWithinSoftRange)
        }
    }
}

/// Breath-by-breath mechanical telemetry for `ISO 80601-2-12` ICU Ventilator supervision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VentilatorBreathCycle {
    pub plateau_pressure_cm_h2o: u32,
    pub peep_cm_h2o: u32,
    pub tidal_volume_ml: u32,
    pub predicted_body_weight_kg: u32,
    pub time_since_last_spontaneous_or_mandatory_ms: u64,
}

/// `ISO 80601-2-12` / `ARDSNet` Lung-Protective ICU Mechanical Ventilator Interlock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LungProtectiveMechanicalVentilatorGuard {
    max_apnea_ms: u64,
}

impl LungProtectiveMechanicalVentilatorGuard {
    /// Creates a lung-protective ventilator guard with `IEC 60601-1-8` apnea window (`e.g. 20_000 ms`).
    #[must_use]
    pub const fn new(max_apnea_ms: u64) -> Self {
        Self { max_apnea_ms }
    }

    /// Verifies `ARDSNet` plateau (`<= 30 cmH2O`), driving pressure (`<= 15 cmH2O`), apnea, and returns `(driving_cm_h2o, ml_per_kg_x10)`.
    pub fn evaluate_breath_cycle(
        &self,
        cycle: VentilatorBreathCycle,
    ) -> Result<(u32, u32), MedicalDeviceSafetyError> {
        if cycle.predicted_body_weight_kg == 0 {
            return Err(MedicalDeviceSafetyError::InvalidClinicalBounds(
                "predicted body weight (PBW) must be > 0 kg",
            ));
        }
        if cycle.time_since_last_spontaneous_or_mandatory_ms > self.max_apnea_ms
            || cycle.plateau_pressure_cm_h2o < 3
        {
            return Err(
                MedicalDeviceSafetyError::VentilatorCircuitDisconnectOrApnea {
                    apnea_elapsed_ms: cycle.time_since_last_spontaneous_or_mandatory_ms,
                },
            );
        }
        let driving_pressure = cycle
            .plateau_pressure_cm_h2o
            .saturating_sub(cycle.peep_cm_h2o);
        if cycle.plateau_pressure_cm_h2o > ARDSNET_MAX_PLATEAU_CM_H2O
            || driving_pressure > ARDSNET_MAX_DRIVING_PRESSURE_CM_H2O
        {
            return Err(MedicalDeviceSafetyError::BarotraumaHazardDetected {
                plateau_cm_h2o: cycle.plateau_pressure_cm_h2o,
                driving_pressure_cm_h2o: driving_pressure,
            });
        }
        let ml_per_kg_x10 =
            (cycle.tidal_volume_ml.saturating_mul(10)) / cycle.predicted_body_weight_kg;
        Ok((driving_pressure, ml_per_kg_x10))
    }
}

/// Closed-loop Automated Insulin Delivery (`AID`) control decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosedLoopInsulinAction {
    DeliverMicroBolusMilliUnits(u64),
    PredictiveLowGlucoseBasalSuspend,
    UrgentLevel2HypoglycemiaAlarm,
}

/// `FDA iCGM / ACE` Hybrid Closed-Loop Automated Insulin Delivery (`AID`) `IOB` & `PLGS` Safety Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedLoopInsulinAidIobHypoglycemiaGuard {
    target_glucose_mg_dl: i32,
    insulin_sensitivity_mg_dl_per_unit: u32,
    max_iob_milli_units: u64,
}

impl ClosedLoopInsulinAidIobHypoglycemiaGuard {
    /// Creates an `AID` controller guard (`target=110 mg/dL`, `ISF=50 mg/dL/U`, `max_iob=5000 mU`).
    pub fn new(
        target_glucose_mg_dl: i32,
        insulin_sensitivity_mg_dl_per_unit: u32,
        max_iob_milli_units: u64,
    ) -> Result<Self, MedicalDeviceSafetyError> {
        if !(80..=160).contains(&target_glucose_mg_dl)
            || insulin_sensitivity_mg_dl_per_unit == 0
            || max_iob_milli_units == 0
        {
            return Err(MedicalDeviceSafetyError::InvalidClinicalBounds(
                "target glucose must be 80..=160 mg/dL with positive ISF and max IOB",
            ));
        }
        Ok(Self {
            target_glucose_mg_dl,
            insulin_sensitivity_mg_dl_per_unit,
            max_iob_milli_units,
        })
    }

    /// Evaluates current `iCGM` glucose (`mg/dL`), trend (`deci-mg/dL/min`), and active `IOB` (`mU`) over a `30 min` horizon.
    pub fn evaluate_cgm_and_dose(
        &self,
        current_glucose_mg_dl: i32,
        trend_deci_mg_dl_per_min: i32,
        active_iob_milli_units: u64,
    ) -> Result<(i32, ClosedLoopInsulinAction), MedicalDeviceSafetyError> {
        if active_iob_milli_units > self.max_iob_milli_units {
            return Err(MedicalDeviceSafetyError::InsulinOnBoardCeilingExceeded {
                active_iob_milli_units,
                max_iob_milli_units: self.max_iob_milli_units,
            });
        }
        // 30-minute linear forecast: current + 30 * (trend / 10) = current + 3 * trend_deci
        let forecast_30m_mg_dl =
            current_glucose_mg_dl.saturating_add(trend_deci_mg_dl_per_min.saturating_mul(3));

        if current_glucose_mg_dl < CGM_LEVEL2_URGENT_LOW_MG_DL
            || forecast_30m_mg_dl < CGM_LEVEL2_URGENT_LOW_MG_DL
        {
            return Ok((
                forecast_30m_mg_dl,
                ClosedLoopInsulinAction::UrgentLevel2HypoglycemiaAlarm,
            ));
        }
        if current_glucose_mg_dl < CGM_LEVEL1_HYPOGLYCEMIA_MG_DL
            || forecast_30m_mg_dl < CGM_LEVEL1_HYPOGLYCEMIA_MG_DL
        {
            return Ok((
                forecast_30m_mg_dl,
                ClosedLoopInsulinAction::PredictiveLowGlucoseBasalSuspend,
            ));
        }

        if forecast_30m_mg_dl <= self.target_glucose_mg_dl {
            return Ok((
                forecast_30m_mg_dl,
                ClosedLoopInsulinAction::DeliverMicroBolusMilliUnits(0),
            ));
        }
        let excess_mg_dl = (forecast_30m_mg_dl - self.target_glucose_mg_dl) as u64;
        let gross_milli_units = (excess_mg_dl.saturating_mul(1_000))
            / u64::from(self.insulin_sensitivity_mg_dl_per_unit);
        let net_milli_units = gross_milli_units
            .saturating_sub(active_iob_milli_units)
            .min(
                self.max_iob_milli_units
                    .saturating_sub(active_iob_milli_units),
            );
        Ok((
            forecast_30m_mg_dl,
            ClosedLoopInsulinAction::DeliverMicroBolusMilliUnits(net_milli_units),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ders_infusion_guard_enforces_soft_hard_ceilings_occlusion_and_air_bubble_cutoff() {
        let ders =
            Iec60601DrugLibraryDoseErrorReductionGuard::new(300, 1_000, 300, 50).expect("DERS");
        assert_eq!(
            ders.evaluate_infusion_command(200, 120, 5)
                .expect("nominal"),
            InfusionSafetyVerdict::InfusionPermittedWithinSoftRange
        );
        assert_eq!(
            ders.evaluate_infusion_command(450, 120, 5).expect("soft"),
            InfusionSafetyVerdict::SoftMaxClinicianDoubleCheckRequired
        );
        assert!(matches!(
            ders.evaluate_infusion_command(1_250, 120, 5),
            Err(MedicalDeviceSafetyError::DersHardMaxDoseExceeded { .. })
        ));
        assert!(matches!(
            ders.evaluate_infusion_command(150, 120, 65),
            Err(MedicalDeviceSafetyError::AirInLineUltrasonicBubbleHazard { .. })
        ));
    }

    #[test]
    fn ardsnet_ventilator_guard_enforces_driving_pressure_and_apnea_disconnect_alarm() {
        let vent = LungProtectiveMechanicalVentilatorGuard::new(20_000);
        let (dp, vt_kg_x10) = vent
            .evaluate_breath_cycle(VentilatorBreathCycle {
                plateau_pressure_cm_h2o: 22,
                peep_cm_h2o: 10,
                tidal_volume_ml: 420,
                predicted_body_weight_kg: 70,
                time_since_last_spontaneous_or_mandatory_ms: 3_500,
            })
            .expect("lung-protective breath");
        assert_eq!(dp, 12);
        assert_eq!(vt_kg_x10, 60); // 6.0 mL/kg PBW

        assert!(matches!(
            vent.evaluate_breath_cycle(VentilatorBreathCycle {
                plateau_pressure_cm_h2o: 29,
                peep_cm_h2o: 8, // dP = 21 > 15 cmH2O!
                tidal_volume_ml: 420,
                predicted_body_weight_kg: 70,
                time_since_last_spontaneous_or_mandatory_ms: 3_500,
            }),
            Err(MedicalDeviceSafetyError::BarotraumaHazardDetected { .. })
        ));
    }

    #[test]
    fn closed_loop_aid_suspends_basal_on_plgs_forecast_and_subtracts_active_iob() {
        let aid = ClosedLoopInsulinAidIobHypoglycemiaGuard::new(110, 50, 5_000).expect("AID");
        // Current 95 mg/dL falling -1.2 mg/dL/min (-12 deci) -> 30m forecast = 59 mg/dL -> PLGS suspend!
        let (fc, suspend) = aid.evaluate_cgm_and_dose(95, -12, 800).expect("PLGS");
        assert_eq!(fc, 59);
        assert_eq!(
            suspend,
            ClosedLoopInsulinAction::PredictiveLowGlucoseBasalSuspend
        );

        // Current 210 mg/dL flat, active IOB 500 mU -> gross (210-110)/50 = 2000 mU -> net 1500 mU
        let (_, bolus) = aid.evaluate_cgm_and_dose(210, 0, 500).expect("bolus");
        assert_eq!(
            bolus,
            ClosedLoopInsulinAction::DeliverMicroBolusMilliUnits(1_500)
        );
    }
}
