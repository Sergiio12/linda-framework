// SPDX-License-Identifier: MIT OR Apache-2.0
//! Smart Grid Substation Protection (`IEC 61850-8-1 GOOSE` + `IEC 62351-6` HMAC authentication)
//! and Electric Vehicle Charging (`Open Charge Alliance OCPP 2.0.1` + `ISO 15118-20` V2G + `OCMF`
//! fiscal metering), surpassing `SteVe` (`Spring Boot OCPP`) and `OpenMUC IEC 61850` with
//! deterministic fixed-point current safety clamping and zero production panics.

use crate::webhook::hmac_sha256;
use std::collections::HashMap;
use std::fmt;

/// Errors raised by OCPP 2.0.1 Smart Charging and IEC 61850-8-1 GOOSE protection engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartGridError {
    InvalidConfig(&'static str),
    UnauthorizedV2gDischarge(i32),
    OcppSequenceRegression {
        tx_id: String,
        actual: u64,
        last: u64,
    },
    MeterEnergyRegression {
        actual: u64,
        previous: u64,
    },
    InvalidOcmfFiscalSignature(String),
    GooseFrameExpired {
        ttl_ms: u64,
        age_ms: u64,
    },
    GooseStateReplay {
        st_num: u32,
        sq_num: u32,
    },
    InvalidGooseIec62351Mac,
}

impl fmt::Display for SmartGridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid smart-grid configuration: {msg}"),
            Self::UnauthorizedV2gDischarge(da) => {
                write!(
                    f,
                    "ISO 15118-20 V2G discharge ({da} dA) forbidden without v2x_authorized"
                )
            }
            Self::OcppSequenceRegression {
                tx_id,
                actual,
                last,
            } => write!(
                f,
                "OCPP 2.0.1 transaction `{tx_id}` sequence regression (got {actual}, last {last})"
            ),
            Self::MeterEnergyRegression { actual, previous } => {
                write!(
                    f,
                    "OCPP fiscal meter regression ({actual} Wh < {previous} Wh)"
                )
            }
            Self::InvalidOcmfFiscalSignature(tx) => {
                write!(
                    f,
                    "OCMF fiscal meter signature failed for transaction `{tx}`"
                )
            }
            Self::GooseFrameExpired { ttl_ms, age_ms } => {
                write!(
                    f,
                    "IEC 61850-8-1 GOOSE frame expired (`ttl_ms={ttl_ms}`, `age_ms={age_ms}`)"
                )
            }
            Self::GooseStateReplay { st_num, sq_num } => {
                write!(
                    f,
                    "IEC 61850-8-1 GOOSE replay (`stNum={st_num}`, `sqNum={sq_num}`)"
                )
            }
            Self::InvalidGooseIec62351Mac => {
                write!(
                    f,
                    "IEC 62351-6 GOOSE HMAC-SHA256 authentication tag mismatch"
                )
            }
        }
    }
}

impl std::error::Error for SmartGridError {}

/// OCPP 2.0.1 `ChargingProfilePurposeEnumType` precedence hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChargingProfilePurpose {
    ChargingStationMaxProfile = 1,
    TxDefaultProfile = 2,
    TxProfile = 3,
}

/// Smart Charging profile rule expressed in `0.1 A` (`deci-amps`, fixed-point without floats).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargingProfileRule {
    pub profile_id: u32,
    pub purpose: ChargingProfilePurpose,
    pub stack_level: u16,
    /// Positive = grid-to-vehicle charging; negative = ISO 15118-20 V2G vehicle-to-grid discharge.
    pub limit_deci_amps: i32,
}

/// Snapshot of an active OCPP 2.0.1 EV charging transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcppTransactionSnapshot {
    pub transaction_id: String,
    pub evse_id: u32,
    pub last_seq_no: u64,
    pub latest_energy_wh: u64,
    pub effective_limit_deci_amps: i32,
}

/// OCPP 2.0.1 + ISO 15118-20 Smart Charging & OCMF Fiscal Metering controller.
#[derive(Debug, Clone)]
pub struct Ocpp201SmartChargingController {
    feeder_max_deci_amps: i32,
    ocmf_signing_secret: String,
    profiles: Vec<ChargingProfileRule>,
    transactions: HashMap<String, OcppTransactionSnapshot>,
}

impl Ocpp201SmartChargingController {
    pub fn new(
        feeder_max_deci_amps: i32,
        ocmf_signing_secret: &str,
    ) -> Result<Self, SmartGridError> {
        if feeder_max_deci_amps <= 0 {
            return Err(SmartGridError::InvalidConfig(
                "feeder_max_deci_amps must be > 0",
            ));
        }
        if ocmf_signing_secret.len() < 16 {
            return Err(SmartGridError::InvalidConfig(
                "ocmf_signing_secret must be >= 16 bytes",
            ));
        }
        Ok(Self {
            feeder_max_deci_amps,
            ocmf_signing_secret: ocmf_signing_secret.to_owned(),
            profiles: Vec::new(),
            transactions: HashMap::new(),
        })
    }

    pub fn set_charging_profile(&mut self, rule: ChargingProfileRule) {
        self.profiles.retain(|r| r.profile_id != rule.profile_id);
        self.profiles.push(rule);
    }

    /// Computes the composite current setpoint (`0.1 A`) per OCPP 2.0.1 Smart Charging rules:
    /// highest `stack_level` wins within `TxProfile` (or falls back to `TxDefaultProfile`),
    /// clamped by `ChargingStationMaxProfile` and physical transformer `feeder_max_deci_amps`.
    pub fn resolve_composite_limit_deci_amps(
        &self,
        v2x_authorized: bool,
    ) -> Result<i32, SmartGridError> {
        let station_cap = self
            .profiles
            .iter()
            .filter(|p| p.purpose == ChargingProfilePurpose::ChargingStationMaxProfile)
            .max_by_key(|p| p.stack_level)
            .map(|p| p.limit_deci_amps.min(self.feeder_max_deci_amps))
            .unwrap_or(self.feeder_max_deci_amps);

        let active_tx_rule = self
            .profiles
            .iter()
            .filter(|p| p.purpose == ChargingProfilePurpose::TxProfile)
            .max_by_key(|p| p.stack_level)
            .or_else(|| {
                self.profiles
                    .iter()
                    .filter(|p| p.purpose == ChargingProfilePurpose::TxDefaultProfile)
                    .max_by_key(|p| p.stack_level)
            });

        let requested = active_tx_rule
            .map(|p| p.limit_deci_amps)
            .unwrap_or(station_cap);
        if requested < 0 && !v2x_authorized {
            return Err(SmartGridError::UnauthorizedV2gDischarge(requested));
        }
        if requested >= 0 {
            Ok(requested.min(station_cap).min(self.feeder_max_deci_amps))
        } else {
            Ok(requested.max(-station_cap).max(-self.feeder_max_deci_amps))
        }
    }

    /// Computes a deterministic OCMF (`Open Charge Metering Format`) fiscal meter signature.
    #[must_use]
    pub fn sign_ocmf_reading(
        &self,
        tx_id: &str,
        evse_id: u32,
        seq_no: u64,
        energy_wh: u64,
    ) -> String {
        let canonical = format!("OCMF|1.0|{tx_id}|EVSE:{evse_id}|SEQ:{seq_no}|WH:{energy_wh}");
        hex_encode(&hmac_sha256(
            self.ocmf_signing_secret.as_bytes(),
            canonical.as_bytes(),
        ))
    }

    /// Ingests an OCPP 2.0.1 `TransactionEvent` with offline-resilient monotonic `seqNo`,
    /// monotonic fiscal `Wh` register check, and constant-time OCMF signature verification.
    pub fn ingest_transaction_event(
        &mut self,
        tx_id: &str,
        evse_id: u32,
        seq_no: u64,
        energy_wh: u64,
        ocmf_sig_hex: &str,
        v2x_authorized: bool,
    ) -> Result<OcppTransactionSnapshot, SmartGridError> {
        let expected_sig = self.sign_ocmf_reading(tx_id, evse_id, seq_no, energy_wh);
        if !constant_time_eq(expected_sig.as_bytes(), ocmf_sig_hex.as_bytes()) {
            return Err(SmartGridError::InvalidOcmfFiscalSignature(tx_id.to_owned()));
        }
        let limit = self.resolve_composite_limit_deci_amps(v2x_authorized)?;
        if let Some(prev) = self.transactions.get(tx_id) {
            if seq_no <= prev.last_seq_no {
                return Err(SmartGridError::OcppSequenceRegression {
                    tx_id: tx_id.to_owned(),
                    actual: seq_no,
                    last: prev.last_seq_no,
                });
            }
            if energy_wh < prev.latest_energy_wh {
                return Err(SmartGridError::MeterEnergyRegression {
                    actual: energy_wh,
                    previous: prev.latest_energy_wh,
                });
            }
        }
        let snap = OcppTransactionSnapshot {
            transaction_id: tx_id.to_owned(),
            evse_id,
            last_seq_no: seq_no,
            latest_energy_wh: energy_wh,
            effective_limit_deci_amps: limit,
        };
        self.transactions.insert(tx_id.to_owned(), snap.clone());
        Ok(snap)
    }
}

/// IEC 61850-8-1 Substation `GOOSE` (`Generic Object Oriented Substation Event`) frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GooseTripFrame {
    pub gocb_ref: String,
    pub st_num: u32,
    pub sq_num: u32,
    pub breaker_trip_open: bool,
    pub timestamp_ms: u64,
    pub time_allowed_to_live_ms: u64,
    pub iec62351_hmac_hex: String,
}

/// Outcome of IEC 61850-8-1 GOOSE relay evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GooseRelayOutcome {
    StateTransitionApplied { breaker_trip_open: bool },
    HeartbeatRetransmissionVerified,
}

/// IEC 61850-8-1 + IEC 62351-6 Substation Protection Relay verifier.
#[derive(Debug, Clone)]
pub struct Iec61850GooseProtectionRelay {
    iec62351_secret: String,
    last_state_by_gocb: HashMap<String, (u32, u32, bool)>,
}

impl Iec61850GooseProtectionRelay {
    pub fn new(iec62351_secret: &str) -> Result<Self, SmartGridError> {
        if iec62351_secret.len() < 16 {
            return Err(SmartGridError::InvalidConfig(
                "iec62351_secret must be >= 16 bytes",
            ));
        }
        Ok(Self {
            iec62351_secret: iec62351_secret.to_owned(),
            last_state_by_gocb: HashMap::new(),
        })
    }

    #[must_use]
    pub fn sign_goose_frame(
        &self,
        gocb_ref: &str,
        st_num: u32,
        sq_num: u32,
        breaker_trip_open: bool,
        timestamp_ms: u64,
        ttl_ms: u64,
    ) -> String {
        let payload =
            format!("GOOSE|{gocb_ref}|ST:{st_num}|SQ:{sq_num}|TRIP:{breaker_trip_open}|TS:{timestamp_ms}|TTL:{ttl_ms}");
        hex_encode(&hmac_sha256(
            self.iec62351_secret.as_bytes(),
            payload.as_bytes(),
        ))
    }

    /// Evaluates an incoming IEC 61850-8-1 GOOSE frame:
    /// - Verifies IEC 62351-6 HMAC-SHA256 tag in constant time.
    /// - Enforces `timeAllowedToLive` freshness.
    /// - Enforces `(stNum, sqNum)` transition laws: new protection event increments `stNum` (`sqNum == 0`);
    ///   retransmission keeps `stNum` equal and strictly increments `sqNum`.
    pub fn evaluate_goose_frame(
        &mut self,
        frame: &GooseTripFrame,
        now_ms: u64,
    ) -> Result<GooseRelayOutcome, SmartGridError> {
        let expected_mac = self.sign_goose_frame(
            &frame.gocb_ref,
            frame.st_num,
            frame.sq_num,
            frame.breaker_trip_open,
            frame.timestamp_ms,
            frame.time_allowed_to_live_ms,
        );
        if !constant_time_eq(expected_mac.as_bytes(), frame.iec62351_hmac_hex.as_bytes()) {
            return Err(SmartGridError::InvalidGooseIec62351Mac);
        }
        let age_ms = now_ms.saturating_sub(frame.timestamp_ms);
        if frame.timestamp_ms > now_ms.saturating_add(5) || age_ms > frame.time_allowed_to_live_ms {
            return Err(SmartGridError::GooseFrameExpired {
                ttl_ms: frame.time_allowed_to_live_ms,
                age_ms,
            });
        }

        match self.last_state_by_gocb.get(&frame.gocb_ref).copied() {
            None => {
                if frame.st_num == 0 {
                    return Err(SmartGridError::GooseStateReplay {
                        st_num: frame.st_num,
                        sq_num: frame.sq_num,
                    });
                }
                self.last_state_by_gocb.insert(
                    frame.gocb_ref.clone(),
                    (frame.st_num, frame.sq_num, frame.breaker_trip_open),
                );
                Ok(GooseRelayOutcome::StateTransitionApplied {
                    breaker_trip_open: frame.breaker_trip_open,
                })
            }
            Some((last_st, last_sq, last_trip)) => {
                if frame.st_num > last_st && frame.sq_num == 0 {
                    self.last_state_by_gocb.insert(
                        frame.gocb_ref.clone(),
                        (frame.st_num, 0, frame.breaker_trip_open),
                    );
                    Ok(GooseRelayOutcome::StateTransitionApplied {
                        breaker_trip_open: frame.breaker_trip_open,
                    })
                } else if frame.st_num == last_st
                    && frame.sq_num > last_sq
                    && frame.breaker_trip_open == last_trip
                {
                    self.last_state_by_gocb
                        .insert(frame.gocb_ref.clone(), (last_st, frame.sq_num, last_trip));
                    Ok(GooseRelayOutcome::HeartbeatRetransmissionVerified)
                } else {
                    Err(SmartGridError::GooseStateReplay {
                        st_num: frame.st_num,
                        sq_num: frame.sq_num,
                    })
                }
            }
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0x0F)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocpp201_clamps_feeder_current_gates_iso15118_v2g_and_verifies_ocmf_meter() {
        let mut ctrl = Ocpp201SmartChargingController::new(320, "ocmf-fiscal-meter-secret-2026")
            .expect("valid OCPP 2.0.1 controller"); // 32.0 A max feeder
        ctrl.set_charging_profile(ChargingProfileRule {
            profile_id: 1,
            purpose: ChargingProfilePurpose::ChargingStationMaxProfile,
            stack_level: 0,
            limit_deci_amps: 240, // 24.0 A station cap
        });
        ctrl.set_charging_profile(ChargingProfileRule {
            profile_id: 2,
            purpose: ChargingProfilePurpose::TxProfile,
            stack_level: 10,
            limit_deci_amps: 480, // Requests 48.0 A -> clamped to 24.0 A (240 dA)
        });

        let sig1 = ctrl.sign_ocmf_reading("tx-ev-47", 1, 1, 1_500);
        let snap = ctrl
            .ingest_transaction_event("tx-ev-47", 1, 1, 1_500, &sig1, false)
            .expect("ingest OCPP TransactionEvent #1");
        assert_eq!(snap.effective_limit_deci_amps, 240);

        // Bidirectional ISO 15118-20 V2G discharge (-16.0 A) requires explicit v2x_authorized
        ctrl.set_charging_profile(ChargingProfileRule {
            profile_id: 3,
            purpose: ChargingProfilePurpose::TxProfile,
            stack_level: 20,
            limit_deci_amps: -160,
        });
        assert_eq!(
            ctrl.resolve_composite_limit_deci_amps(false),
            Err(SmartGridError::UnauthorizedV2gDischarge(-160))
        );
        assert_eq!(ctrl.resolve_composite_limit_deci_amps(true), Ok(-160));
    }

    #[test]
    fn iec61850_goose_relay_enforces_stnum_sqnum_laws_ttl_and_iec62351_mac() {
        let mut relay = Iec61850GooseProtectionRelay::new("iec62351-substation-hmac-key-47")
            .expect("valid GOOSE relay");
        let gocb = "IED_BAY01CFG/LLN0$GO$gcbTrip";

        // Initial circuit-breaker trip (stNum=1, sqNum=0)
        let mac1 = relay.sign_goose_frame(gocb, 1, 0, true, 10_000, 4);
        let f1 = GooseTripFrame {
            gocb_ref: gocb.to_owned(),
            st_num: 1,
            sq_num: 0,
            breaker_trip_open: true,
            timestamp_ms: 10_000,
            time_allowed_to_live_ms: 4,
            iec62351_hmac_hex: mac1,
        };
        assert_eq!(
            relay.evaluate_goose_frame(&f1, 10_002),
            Ok(GooseRelayOutcome::StateTransitionApplied {
                breaker_trip_open: true
            })
        );

        // Heartbeat retransmission (stNum=1, sqNum=1) within 4 ms TTL
        let mac2 = relay.sign_goose_frame(gocb, 1, 1, true, 10_003, 4);
        let f2 = GooseTripFrame {
            gocb_ref: gocb.to_owned(),
            st_num: 1,
            sq_num: 1,
            breaker_trip_open: true,
            timestamp_ms: 10_003,
            time_allowed_to_live_ms: 4,
            iec62351_hmac_hex: mac2,
        };
        assert_eq!(
            relay.evaluate_goose_frame(&f2, 10_005),
            Ok(GooseRelayOutcome::HeartbeatRetransmissionVerified)
        );

        // Replaying (stNum=1, sqNum=1) again must be blocked
        assert_eq!(
            relay.evaluate_goose_frame(&f2, 10_006),
            Err(SmartGridError::GooseStateReplay {
                st_num: 1,
                sq_num: 1
            })
        );
    }
}
