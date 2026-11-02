//! RTCM 10403.3 (`0xD3` + Qualcomm `CRC-24Q`) RTK GNSS Differential Correction Framing,
//! `RAIM` (`Receiver Autonomous Integrity Monitoring`) Fault Detection & Exclusion (`FDE`),
//! and Tightly-Coupled IMU / Wheel-Odometry Dead-Reckoning Holdover Engine.
//!
//! Pure-`std`, fixed-point integer navigation & integrity primitives (zero floating-point
//! nondeterminism, zero panics) for autonomous robotics, rail/maritime guidance, and precision IoT.

use std::error::Error;
use std::fmt;

/// RTCM 10403.3 transport layer preamble byte (`0xD3` = `1101_0011`).
pub const RTCM3_PREAMBLE_BYTE: u8 = 0xD3;

/// Qualcomm 24-bit `CRC-24Q` generator polynomial (`0x0186_4CFB`) mandated by RTCM 10403.3 & SBAS.
pub const CRC24Q_POLYNOMIAL: u32 = 0x0186_4CFB;

/// Typed errors for RTCM 3.3 framing, RAIM satellite integrity, and IMU dead-reckoning holdover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GnssIntegrityError {
    InvalidRtcmMessageNumber {
        message_number: u16,
    },
    RtcmPayloadTooLarge {
        payload_bytes: usize,
    },
    TruncatedRtcmFrame {
        needed: usize,
        actual: usize,
    },
    InvalidRtcmPreamble {
        header_byte: u8,
    },
    Crc24qMismatch {
        expected: u32,
        computed: u32,
    },
    InsufficientSatellitesForRaim {
        tracked: usize,
    },
    RaimIntegrityAlertDoNotUse {
        hpl_mm: u32,
        hal_mm: u32,
        max_residual_mm: u32,
    },
    DeadReckoningHoldoverExceeded {
        uncertainty_mm: u32,
        max_holdover_mm: u32,
    },
}

impl fmt::Display for GnssIntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRtcmMessageNumber { message_number } => write!(
                f,
                "RTCM 3.3 message number {message_number} outside valid [1001..=4095] range"
            ),
            Self::RtcmPayloadTooLarge { payload_bytes } => write!(
                f,
                "RTCM 3.3 payload ({payload_bytes}B) exceeds 1023-byte 10-bit length field"
            ),
            Self::TruncatedRtcmFrame { needed, actual } => write!(
                f,
                "truncated RTCM 3.3 frame: needed {needed} bytes, got {actual}"
            ),
            Self::InvalidRtcmPreamble { header_byte } => write!(
                f,
                "invalid RTCM 3.3 preamble 0x{header_byte:02X} (expected 0xD3 or non-zero reserved bits)"
            ),
            Self::Crc24qMismatch { expected, computed } => write!(
                f,
                "RTCM 3.3 CRC-24Q mismatch: expected 0x{expected:06X}, computed 0x{computed:06X}"
            ),
            Self::InsufficientSatellitesForRaim { tracked } => write!(
                f,
                "RAIM requires >= 5 tracked GNSS satellites, got {tracked}"
            ),
            Self::RaimIntegrityAlertDoNotUse {
                hpl_mm,
                hal_mm,
                max_residual_mm,
            } => write!(
                f,
                "RAIM DO-NOT-USE alert: HPL={hpl_mm}mm (HAL={hal_mm}mm), max_residual={max_residual_mm}mm"
            ),
            Self::DeadReckoningHoldoverExceeded {
                uncertainty_mm,
                max_holdover_mm,
            } => write!(
                f,
                "GNSS outage dead-reckoning uncertainty {uncertainty_mm}mm exceeds safety limit {max_holdover_mm}mm"
            ),
        }
    }
}

impl Error for GnssIntegrityError {}

/// Decoded RTCM 10403.3 differential correction message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRtcm3Frame {
    pub message_number: u16,
    pub body_after_header: Vec<u8>,
    pub crc24q: u32,
}

/// Stateless RTCM 10403.3 (`0xD3` + 10-bit length + 12-bit message ID + `CRC-24Q`) codec.
#[derive(Debug, Default, Clone, Copy)]
pub struct Rtcm3RtkFrameCodec;

impl Rtcm3RtkFrameCodec {
    /// Computes the exact 24-bit Qualcomm `CRC-24Q` checksum over `data`.
    #[must_use]
    pub fn compute_crc24q(data: &[u8]) -> u32 {
        let mut crc: u32 = 0;
        for &byte in data {
            crc ^= u32::from(byte) << 16;
            for _ in 0..8 {
                crc <<= 1;
                if (crc & 0x0100_0000) != 0 {
                    crc ^= CRC24Q_POLYNOMIAL;
                }
            }
        }
        crc & 0x00FF_FFFF
    }

    /// Encodes an RTCM 3.3 message (`1005` station ARP, `1077` GPS MSM7, `1097` Galileo MSM7, etc.).
    /// The 12-bit `message_number` is packed into the first 12 bits of the payload (padded with 4 zero bits).
    pub fn encode_frame(
        message_number: u16,
        body_after_header: &[u8],
    ) -> Result<Vec<u8>, GnssIntegrityError> {
        if !(1001..=4095).contains(&message_number) {
            return Err(GnssIntegrityError::InvalidRtcmMessageNumber { message_number });
        }
        let payload_len = 2_usize.saturating_add(body_after_header.len());
        if payload_len > 1023 {
            return Err(GnssIntegrityError::RtcmPayloadTooLarge {
                payload_bytes: payload_len,
            });
        }
        let mut frame = Vec::with_capacity(3 + payload_len + 3);
        frame.push(RTCM3_PREAMBLE_BYTE);
        frame.push(((payload_len >> 8) & 0x03) as u8);
        frame.push((payload_len & 0xFF) as u8);
        // 12-bit message number in the upper 12 bits of the first 2 payload bytes
        let msg_hdr = message_number << 4;
        frame.extend_from_slice(&msg_hdr.to_be_bytes());
        frame.extend_from_slice(body_after_header);

        let crc = Self::compute_crc24q(&frame);
        frame.push(((crc >> 16) & 0xFF) as u8);
        frame.push(((crc >> 8) & 0xFF) as u8);
        frame.push((crc & 0xFF) as u8);
        Ok(frame)
    }

    /// Verifies `CRC-24Q` and extracts the 12-bit message number and payload body.
    pub fn decode_and_verify_frame(wire: &[u8]) -> Result<DecodedRtcm3Frame, GnssIntegrityError> {
        if wire.len() < 8 {
            return Err(GnssIntegrityError::TruncatedRtcmFrame {
                needed: 8,
                actual: wire.len(),
            });
        }
        if wire[0] != RTCM3_PREAMBLE_BYTE || (wire[1] & 0xFC) != 0 {
            return Err(GnssIntegrityError::InvalidRtcmPreamble {
                header_byte: wire[0],
            });
        }
        let payload_len = (usize::from(wire[1] & 0x03) << 8) | usize::from(wire[2]);
        let total_len = 3 + payload_len + 3;
        if payload_len < 2 || wire.len() < total_len {
            return Err(GnssIntegrityError::TruncatedRtcmFrame {
                needed: total_len.max(8),
                actual: wire.len(),
            });
        }
        let crc_offset = 3 + payload_len;
        let expected_crc = (u32::from(wire[crc_offset]) << 16)
            | (u32::from(wire[crc_offset + 1]) << 8)
            | u32::from(wire[crc_offset + 2]);
        let computed_crc = Self::compute_crc24q(&wire[..crc_offset]);
        if expected_crc != computed_crc {
            return Err(GnssIntegrityError::Crc24qMismatch {
                expected: expected_crc,
                computed: computed_crc,
            });
        }
        let msg_hdr = u16::from_be_bytes([wire[3], wire[4]]);
        let message_number = msg_hdr >> 4;
        if !(1001..=4095).contains(&message_number) {
            return Err(GnssIntegrityError::InvalidRtcmMessageNumber { message_number });
        }
        Ok(DecodedRtcm3Frame {
            message_number,
            body_after_header: wire[5..crc_offset].to_vec(),
            crc24q: computed_crc,
        })
    }
}

/// Per-satellite pseudorange residual observation in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SatellitePseudorangeResidual {
    pub sv_prn: u16,
    pub residual_mm: i32,
}

/// Verified RAIM Fault Detection and Exclusion (`FDE`) summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaimEvaluationReport {
    pub active_satellites: usize,
    pub excluded_faulty_prn: Option<u16>,
    pub rms_residual_mm: u32,
    pub horizontal_protection_level_mm: u32,
}

/// Receiver Autonomous Integrity Monitoring (`RAIM`) engine with single-fault `FDE` isolation.
#[derive(Debug, Clone, Copy)]
pub struct RaimFaultDetectionAndExclusion {
    outlier_residual_gate_mm: u32,
    horizontal_alert_limit_mm: u32,
}

impl RaimFaultDetectionAndExclusion {
    #[must_use]
    pub const fn new(outlier_residual_gate_mm: u32, horizontal_alert_limit_mm: u32) -> Self {
        Self {
            outlier_residual_gate_mm,
            horizontal_alert_limit_mm,
        }
    }

    fn integer_sqrt_u64(n: u64) -> u32 {
        if n <= 1 {
            return n as u32;
        }
        let mut x0 = n;
        let mut x1 = x0.div_ceil(2);
        while x1 < x0 {
            x0 = x1;
            x1 = (x0 + n / x0) / 2;
        }
        x0 as u32
    }

    fn compute_rms_and_max(obs: &[SatellitePseudorangeResidual]) -> (u32, u32, usize) {
        let mut sum_sq: u64 = 0;
        let mut max_abs: u32 = 0;
        let mut worst_idx: usize = 0;
        for (idx, item) in obs.iter().enumerate() {
            let abs_r = item.residual_mm.unsigned_abs();
            if abs_r > max_abs {
                max_abs = abs_r;
                worst_idx = idx;
            }
            sum_sq = sum_sq.saturating_add(u64::from(abs_r).saturating_mul(u64::from(abs_r)));
        }
        let mean_sq = sum_sq / (obs.len().max(1) as u64);
        (Self::integer_sqrt_u64(mean_sq), max_abs, worst_idx)
    }

    /// Evaluates pseudorange residuals and `hdop_centi` (`100` = `HDOP 1.00`), isolating a single
    /// spoofed/multipath satellite when `>= 6` SVs are visible.
    pub fn evaluate_epoch(
        &self,
        observations: &[SatellitePseudorangeResidual],
        hdop_centi: u32,
    ) -> Result<RaimEvaluationReport, GnssIntegrityError> {
        if observations.len() < 5 {
            return Err(GnssIntegrityError::InsufficientSatellitesForRaim {
                tracked: observations.len(),
            });
        }
        let (mut rms_mm, mut max_abs_mm, worst_idx) = Self::compute_rms_and_max(observations);
        let mut excluded_prn = None;
        let mut active_count = observations.len();

        if max_abs_mm > self.outlier_residual_gate_mm && observations.len() >= 6 {
            let mut filtered = Vec::with_capacity(observations.len() - 1);
            for (idx, item) in observations.iter().enumerate() {
                if idx != worst_idx {
                    filtered.push(*item);
                } else {
                    excluded_prn = Some(item.sv_prn);
                }
            }
            let (new_rms, new_max, _) = Self::compute_rms_and_max(&filtered);
            rms_mm = new_rms;
            max_abs_mm = new_max;
            active_count = filtered.len();
        }

        // K_fa_md ~ 5.33x integrity multiplier scaled with HDOP_centi:
        // HPL_mm = ceil((rms_mm * 533 * hdop_centi) / 10_000)
        let numer = u64::from(rms_mm)
            .saturating_mul(533)
            .saturating_mul(u64::from(hdop_centi.max(50)));
        let hpl_mm = numer.div_ceil(10_000) as u32;

        if max_abs_mm > self.outlier_residual_gate_mm || hpl_mm > self.horizontal_alert_limit_mm {
            return Err(GnssIntegrityError::RaimIntegrityAlertDoNotUse {
                hpl_mm,
                hal_mm: self.horizontal_alert_limit_mm,
                max_residual_mm: max_abs_mm,
            });
        }

        Ok(RaimEvaluationReport {
            active_satellites: active_count,
            excluded_faulty_prn: excluded_prn,
            rms_residual_mm: rms_mm,
            horizontal_protection_level_mm: hpl_mm,
        })
    }
}

/// Tightly-coupled fixed-point wheel-odometry + MEMS gyro dead-reckoning holdover engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImuOdometryDeadReckoningFuser {
    east_mm: i64,
    north_mm: i64,
    heading_mrad: i32,
    uncertainty_mm: u32,
    max_holdover_mm: u32,
}

impl ImuOdometryDeadReckoningFuser {
    /// Full circle in milliradians (`2 * pi * 1000` rounded to `6_283` mrad).
    pub const TWO_PI_MRAD: i32 = 6_283;

    #[must_use]
    pub const fn new(max_holdover_mm: u32) -> Self {
        Self {
            east_mm: 0,
            north_mm: 0,
            heading_mrad: 0,
            uncertainty_mm: 15,
            max_holdover_mm,
        }
    }

    /// Resets navigation state and collapses position covariance upon receiving a verified RTK Fixed epoch.
    pub fn reset_on_rtk_fix(
        &mut self,
        east_mm: i64,
        north_mm: i64,
        heading_mrad: i32,
        rtk_sigma_mm: u32,
    ) {
        self.east_mm = east_mm;
        self.north_mm = north_mm;
        self.heading_mrad = heading_mrad.rem_euclid(Self::TWO_PI_MRAD);
        self.uncertainty_mm = rtk_sigma_mm.max(10);
    }

    #[must_use]
    pub const fn position_en_mm(&self) -> (i64, i64) {
        (self.east_mm, self.north_mm)
    }

    #[must_use]
    pub const fn uncertainty_mm(&self) -> u32 {
        self.uncertainty_mm
    }

    /// Integer cosine/sine approximation in `[ -1000 .. +1000 ]` (`1000 = 1.0`) for `angle_mrad`.
    fn sin_cos_per_mille(angle_mrad: i32) -> (i64, i64) {
        let half_pi = 1_571_i32;
        let pi = 3_142_i32;
        let a = angle_mrad.rem_euclid(Self::TWO_PI_MRAD);
        let (quad_angle, sin_sign, cos_sign) = if a <= half_pi {
            (i64::from(a), 1_i64, 1_i64)
        } else if a <= pi {
            (i64::from(pi - a), 1_i64, -1_i64)
        } else if a <= pi + half_pi {
            (i64::from(a - pi), -1_i64, -1_i64)
        } else {
            (i64::from(Self::TWO_PI_MRAD - a), -1_i64, 1_i64)
        };
        // 3rd-order Taylor around 0 in milliradians: sin(x) ~ x - x^3 / 6_000_000, cos(x) ~ 1000 - x^2 / 2_000
        let x2 = quad_angle * quad_angle;
        let x3 = x2 * quad_angle;
        let sin_mag = (quad_angle - x3 / 6_000_000).clamp(0, 1_000);
        let cos_mag = (1_000 - x2 / 2_000 + (x2 * x2) / 24_000_000_000).clamp(0, 1_000);
        (sin_sign * sin_mag, cos_sign * cos_mag)
    }

    /// Propagates dead-reckoning kinematics during a GNSS tunnel/jamming outage step.
    pub fn propagate_outage_step(
        &mut self,
        wheel_delta_mm: i32,
        yaw_rate_mrad_s: i32,
        gyro_bias_mrad_s: i32,
        dt_ms: u32,
    ) -> Result<(i64, i64, u32), GnssIntegrityError> {
        let unbiased_rate = yaw_rate_mrad_s.saturating_sub(gyro_bias_mrad_s);
        let delta_heading = (i64::from(unbiased_rate) * i64::from(dt_ms) / 1_000) as i32;
        self.heading_mrad = (self.heading_mrad + delta_heading).rem_euclid(Self::TWO_PI_MRAD);

        let (sin_pm, cos_pm) = Self::sin_cos_per_mille(self.heading_mrad);
        // Heading 0 mrad = North (+north_mm), pi/2 mrad = East (+east_mm)
        self.east_mm += i64::from(wheel_delta_mm) * sin_pm / 1_000;
        self.north_mm += i64::from(wheel_delta_mm) * cos_pm / 1_000;

        // Odometry slip (~2% of distance) + residual gyro drift (~5 mm per 100 ms)
        let slip_growth = wheel_delta_mm.unsigned_abs().div_ceil(50);
        let time_growth = dt_ms.div_ceil(20);
        self.uncertainty_mm = self
            .uncertainty_mm
            .saturating_add(slip_growth)
            .saturating_add(time_growth);

        if self.uncertainty_mm > self.max_holdover_mm {
            return Err(GnssIntegrityError::DeadReckoningHoldoverExceeded {
                uncertainty_mm: self.uncertainty_mm,
                max_holdover_mm: self.max_holdover_mm,
            });
        }
        Ok((self.east_mm, self.north_mm, self.uncertainty_mm))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_verifies_rtcm3_crc24q_frames_and_rejects_corrupted_bits() {
        let msm7_body = b"GPS-MSM7-EPOCH-CACERES-BASE01";
        let mut wire = Rtcm3RtkFrameCodec::encode_frame(1077, msm7_body).expect("encode 1077");
        assert_eq!(wire[0], RTCM3_PREAMBLE_BYTE);

        let decoded = Rtcm3RtkFrameCodec::decode_and_verify_frame(&wire).expect("valid crc24q");
        assert_eq!(decoded.message_number, 1077);
        assert_eq!(decoded.body_after_header, msm7_body);

        // Flip 1 bit in payload -> CRC-24Q must reject!
        wire[6] ^= 0x04;
        assert!(matches!(
            Rtcm3RtkFrameCodec::decode_and_verify_frame(&wire),
            Err(GnssIntegrityError::Crc24qMismatch { .. })
        ));
    }

    #[test]
    fn raim_fde_excludes_single_spoofed_satellite_and_raises_alert_on_dual_fault() {
        let raim = RaimFaultDetectionAndExclusion::new(350, 1_500);
        let single_fault = [
            SatellitePseudorangeResidual {
                sv_prn: 3,
                residual_mm: 40,
            },
            SatellitePseudorangeResidual {
                sv_prn: 7,
                residual_mm: -35,
            },
            SatellitePseudorangeResidual {
                sv_prn: 11,
                residual_mm: 25,
            },
            SatellitePseudorangeResidual {
                sv_prn: 19,
                residual_mm: -20,
            },
            SatellitePseudorangeResidual {
                sv_prn: 24,
                residual_mm: 4_800,
            },
            SatellitePseudorangeResidual {
                sv_prn: 28,
                residual_mm: 30,
            },
        ];
        let report = raim
            .evaluate_epoch(&single_fault, 110)
            .expect("FDE excludes PRN 24");
        assert_eq!(report.excluded_faulty_prn, Some(24));
        assert_eq!(report.active_satellites, 5);
        assert!(report.horizontal_protection_level_mm <= 1_500);

        // Two simultaneous spoofed satellites cannot be repaired by single-fault FDE -> DO NOT USE!
        let mut dual_fault = single_fault;
        dual_fault[1].residual_mm = -3_900;
        assert!(matches!(
            raim.evaluate_epoch(&dual_fault, 110),
            Err(GnssIntegrityError::RaimIntegrityAlertDoNotUse { .. })
        ));
    }

    #[test]
    fn imu_odometry_dead_reckoning_propagates_tunnel_kinematics_and_enforces_holdover_budget() {
        let mut fuser = ImuOdometryDeadReckoningFuser::new(250);
        fuser.reset_on_rtk_fix(10_000, 20_000, 0, 15);

        let (e1, n1, u1) = fuser
            .propagate_outage_step(2_000, 10, 10, 100)
            .expect("within holdover budget");
        assert_eq!(e1, 10_000);
        assert_eq!(n1, 22_000);
        assert!(u1 > 15 && u1 <= 250);

        // Extended GNSS blackout eventually breaches 250 mm lane-keeping safety ceiling
        let mut breached = false;
        for _ in 0..10 {
            if fuser.propagate_outage_step(2_500, 0, 0, 200).is_err() {
                breached = true;
                break;
            }
        }
        assert!(breached);
    }
}
