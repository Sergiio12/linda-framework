// SPDX-License-Identifier: MIT OR Apache-2.0
//! OGC `Well-Known Binary` (`WKB`) + IETF `RFC 7946 GeoJSON` Winding Verifier,
//! 2D Hilbert Curve Spatial Index & Geofencing, and `ISO 11783 (ISOBUS)` Telemetry.
//!
//! Pure-Rust deterministic spatial & precision-agronomy engines (`AUD-07` zero-panic):
//! - [`OgcWkbAndRfc7946SpatialCodec`]: Little-endian IEEE-754 OGC WKB `Point` (`1`) and
//!   `Polygon` (`3`) wire codec + RFC 7946 §3.1.6 Right-Hand-Rule winding verifier.
//! - [`HilbertSpatialIndexEngine`]: Order-16 (`u32`) 2D Hilbert curve locality-preserving
//!   spatial index, Ray-Casting Point-in-Polygon geofence containment, and Haversine distance.
//! - [`Iso11783IsobusTelemetryCodec`]: SAE J1939 / ISO 11783 29-bit Extended CAN ID (`PGN`)
//!   decoder and Variable-Rate Application (`DDI`) prescription bounds checker.

use std::error::Error;
use std::fmt;

/// Mean WGS84 Earth radius in meters (IUGG standard).
pub const WGS84_MEAN_EARTH_RADIUS_M: f64 = 6_371_008.8;

/// Spatial, WKB/GeoJSON, and ISOBUS domain errors.
#[derive(Debug, Clone, PartialEq)]
pub enum SpatialIsobusError {
    OutOfBoundsCoordinate {
        lon_deg: f64,
        lat_deg: f64,
    },
    TruncatedWkbBuffer {
        actual: usize,
        minimum: usize,
    },
    UnsupportedWkbByteOrder(u8),
    UnsupportedWkbGeometryType(u32),
    PolygonRingTooShort(usize),
    UnclosedLinearRing,
    ExteriorRingMustBeCounterClockwise {
        signed_area: f64,
    },
    InteriorHoleRingMustBeClockwise {
        signed_area: f64,
    },
    InvalidCanExtendedId(u32),
    InvalidIsobusPriority(u8),
    InvalidIsobusPgn(u32),
    PrescriptionRateOutOfBounds {
        requested_ml_ha: u32,
        min_ml_ha: u32,
        max_ml_ha: u32,
    },
}

impl Eq for SpatialIsobusError {}

impl fmt::Display for SpatialIsobusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBoundsCoordinate { lon_deg, lat_deg } => write!(
                f,
                "WGS84 coordinate ({lon_deg}, {lat_deg}) must be finite within [-180, 180] x [-90, 90]"
            ),
            Self::TruncatedWkbBuffer { actual, minimum } => {
                write!(f, "OGC WKB buffer truncated: {actual} bytes < minimum {minimum}")
            }
            Self::UnsupportedWkbByteOrder(bo) => {
                write!(f, "unsupported OGC WKB byte order `{bo:#x}` (expected little-endian 0x01)")
            }
            Self::UnsupportedWkbGeometryType(gt) => {
                write!(f, "unsupported OGC WKB geometry type `{gt}`")
            }
            Self::PolygonRingTooShort(n) => {
                write!(f, "RFC 7946 linear ring requires >= 4 positions (got {n})")
            }
            Self::UnclosedLinearRing => {
                write!(f, "RFC 7946 linear ring first and last coordinates must be identical")
            }
            Self::ExteriorRingMustBeCounterClockwise { signed_area } => write!(
                f,
                "RFC 7946 §3.1.6 violation: exterior polygon ring must be counter-clockwise (signed_area={signed_area:.6} <= 0)"
            ),
            Self::InteriorHoleRingMustBeClockwise { signed_area } => write!(
                f,
                "RFC 7946 §3.1.6 violation: interior hole ring must be clockwise (signed_area={signed_area:.6} >= 0)"
            ),
            Self::InvalidCanExtendedId(id) => {
                write!(f, "ISO 11783 29-bit CAN identifier `{id:#x}` exceeds 0x1FFFFFFF")
            }
            Self::InvalidIsobusPriority(p) => {
                write!(f, "ISO 11783 3-bit priority `{p}` exceeds 7")
            }
            Self::InvalidIsobusPgn(pgn) => {
                write!(f, "ISO 11783 18-bit PGN `{pgn:#x}` exceeds 0x3FFFF")
            }
            Self::PrescriptionRateOutOfBounds {
                requested_ml_ha,
                min_ml_ha,
                max_ml_ha,
            } => write!(
                f,
                "ISOBUS VRA prescription `{requested_ml_ha}` mL/ha outside [{min_ml_ha}, {max_ml_ha}]"
            ),
        }
    }
}

impl Error for SpatialIsobusError {}

/// Validated WGS84 geographic coordinate (`longitude`, `latitude` in decimal degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wgs84Point {
    pub lon_deg: f64,
    pub lat_deg: f64,
}

impl Wgs84Point {
    pub fn new(lon_deg: f64, lat_deg: f64) -> Result<Self, SpatialIsobusError> {
        if !lon_deg.is_finite()
            || !lat_deg.is_finite()
            || !(-180.0..=180.0).contains(&lon_deg)
            || !(-90.0..=90.0).contains(&lat_deg)
        {
            return Err(SpatialIsobusError::OutOfBoundsCoordinate { lon_deg, lat_deg });
        }
        Ok(Self { lon_deg, lat_deg })
    }
}

/// OGC `Well-Known Binary` (`WKB`) little-endian codec + IETF `RFC 7946` polygon winding verifier.
#[derive(Debug, Clone, Default)]
pub struct OgcWkbAndRfc7946SpatialCodec;

impl OgcWkbAndRfc7946SpatialCodec {
    pub fn encode_point_wkb(pt: Wgs84Point) -> [u8; 21] {
        let mut out = [0u8; 21];
        out[0] = 0x01; // WKB_NDR little-endian
        out[1..5].copy_from_slice(&1u32.to_le_bytes()); // Point = 1
        out[5..13].copy_from_slice(&pt.lon_deg.to_le_bytes());
        out[13..21].copy_from_slice(&pt.lat_deg.to_le_bytes());
        out
    }

    pub fn decode_point_wkb(raw: &[u8]) -> Result<Wgs84Point, SpatialIsobusError> {
        if raw.len() < 21 {
            return Err(SpatialIsobusError::TruncatedWkbBuffer {
                actual: raw.len(),
                minimum: 21,
            });
        }
        if raw[0] != 0x01 {
            return Err(SpatialIsobusError::UnsupportedWkbByteOrder(raw[0]));
        }
        let geom_type = u32::from_le_bytes([raw[1], raw[2], raw[3], raw[4]]);
        if geom_type != 1 {
            return Err(SpatialIsobusError::UnsupportedWkbGeometryType(geom_type));
        }
        let mut lon_b = [0u8; 8];
        let mut lat_b = [0u8; 8];
        lon_b.copy_from_slice(&raw[5..13]);
        lat_b.copy_from_slice(&raw[13..21]);
        Wgs84Point::new(f64::from_le_bytes(lon_b), f64::from_le_bytes(lat_b))
    }

    /// Computes planar/equirectangular shoelace signed area (`> 0` = CCW, `< 0` = CW).
    pub fn signed_ring_area(ring: &[Wgs84Point]) -> Result<f64, SpatialIsobusError> {
        if ring.len() < 4 {
            return Err(SpatialIsobusError::PolygonRingTooShort(ring.len()));
        }
        let first = ring[0];
        let last = ring[ring.len() - 1];
        if (first.lon_deg - last.lon_deg).abs() > 1e-12
            || (first.lat_deg - last.lat_deg).abs() > 1e-12
        {
            return Err(SpatialIsobusError::UnclosedLinearRing);
        }
        let mut sum = 0.0;
        for pair in ring.windows(2) {
            sum += (pair[0].lon_deg * pair[1].lat_deg) - (pair[1].lon_deg * pair[0].lat_deg);
        }
        Ok(0.5 * sum)
    }

    /// Enforces RFC 7946 §3.1.6 Right-Hand Rule: exterior ring CCW (`> 0`), holes CW (`< 0`),
    /// and emits OGC WKB `Polygon (3)`.
    pub fn encode_rfc7946_polygon_wkb(
        rings: &[Vec<Wgs84Point>],
    ) -> Result<Vec<u8>, SpatialIsobusError> {
        if rings.is_empty() {
            return Err(SpatialIsobusError::PolygonRingTooShort(0));
        }
        for (idx, ring) in rings.iter().enumerate() {
            let area = Self::signed_ring_area(ring)?;
            if idx == 0 && area <= 0.0 {
                return Err(SpatialIsobusError::ExteriorRingMustBeCounterClockwise {
                    signed_area: area,
                });
            }
            if idx > 0 && area >= 0.0 {
                return Err(SpatialIsobusError::InteriorHoleRingMustBeClockwise {
                    signed_area: area,
                });
            }
        }
        let mut out = Vec::with_capacity(9 + rings.iter().map(|r| 4 + r.len() * 16).sum::<usize>());
        out.push(0x01); // little-endian
        out.extend_from_slice(&3u32.to_le_bytes()); // Polygon = 3
        out.extend_from_slice(&(rings.len() as u32).to_le_bytes());
        for ring in rings {
            out.extend_from_slice(&(ring.len() as u32).to_le_bytes());
            for pt in ring {
                out.extend_from_slice(&pt.lon_deg.to_le_bytes());
                out.extend_from_slice(&pt.lat_deg.to_le_bytes());
            }
        }
        Ok(out)
    }
}

/// Order-16 (`u32`) 2D Hilbert Curve Spatial Index & Ray-Casting Geofence Engine.
#[derive(Debug, Clone, Default)]
pub struct HilbertSpatialIndexEngine;

impl HilbertSpatialIndexEngine {
    /// Maps WGS84 `(lon, lat)` onto an order-16 (`65536 x 65536` grid -> `u32`) Hilbert curve key.
    pub fn hilbert_key_order16(pt: Wgs84Point) -> u32 {
        let nx = (((pt.lon_deg + 180.0) / 360.0).clamp(0.0, 1.0) * 65_535.0) as u32;
        let ny = (((pt.lat_deg + 90.0) / 180.0).clamp(0.0, 1.0) * 65_535.0) as u32;
        hilbert_xy_to_d(16, nx, ny)
    }

    /// Ray-casting Point-in-Polygon containment check over a closed ring.
    pub fn ring_contains_point(ring: &[Wgs84Point], target: Wgs84Point) -> bool {
        if ring.len() < 4 {
            return false;
        }
        let mut inside = false;
        for edge in ring.windows(2) {
            let (x1, y1) = (edge[0].lon_deg, edge[0].lat_deg);
            let (x2, y2) = (edge[1].lon_deg, edge[1].lat_deg);
            let intersects = ((y1 > target.lat_deg) != (y2 > target.lat_deg))
                && (target.lon_deg < (x2 - x1) * (target.lat_deg - y1) / (y2 - y1) + x1);
            if intersects {
                inside = !inside;
            }
        }
        inside
    }

    /// Computes geodesic Haversine great-circle distance in meters between two `Wgs84Point`s.
    pub fn haversine_distance_meters(a: Wgs84Point, b: Wgs84Point) -> f64 {
        let dlat = (b.lat_deg - a.lat_deg).to_radians();
        let dlon = (b.lon_deg - a.lon_deg).to_radians();
        let lat1 = a.lat_deg.to_radians();
        let lat2 = b.lat_deg.to_radians();
        let sin_dlat = (dlat * 0.5).sin();
        let sin_dlon = (dlon * 0.5).sin();
        let h = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
        2.0 * WGS84_MEAN_EARTH_RADIUS_M * h.clamp(0.0, 1.0).sqrt().asin()
    }
}

fn hilbert_xy_to_d(order: u32, mut x: u32, mut y: u32) -> u32 {
    let mut d: u32 = 0;
    let mut s = 1u32 << (order - 1);
    while s > 0 {
        let rx = u32::from((x & s) > 0);
        let ry = u32::from((y & s) > 0);
        d = d.wrapping_add(s * s * ((3 * rx) ^ ry));
        if ry == 0 {
            if rx == 1 {
                x = s.wrapping_mul(2).wrapping_sub(1).wrapping_sub(x);
                y = s.wrapping_mul(2).wrapping_sub(1).wrapping_sub(y);
            }
            core::mem::swap(&mut x, &mut y);
        }
        s >>= 1;
    }
    d
}

/// Decoded ISO 11783 (ISOBUS) / SAE J1939 29-bit Extended CAN Frame Header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsobusCanHeader {
    pub priority: u8,
    pub pgn: u32,
    pub source_address: u8,
}

/// ISO 11783 (`ISOBUS`) J1939 29-bit CAN Header Codec & Variable-Rate Prescription Guard.
#[derive(Debug, Clone, Default)]
pub struct Iso11783IsobusTelemetryCodec;

impl Iso11783IsobusTelemetryCodec {
    pub fn encode_can29_id(hdr: IsobusCanHeader) -> Result<u32, SpatialIsobusError> {
        if hdr.priority > 7 {
            return Err(SpatialIsobusError::InvalidIsobusPriority(hdr.priority));
        }
        if hdr.pgn > 0x0003_FFFF {
            return Err(SpatialIsobusError::InvalidIsobusPgn(hdr.pgn));
        }
        Ok((u32::from(hdr.priority) << 26) | (hdr.pgn << 8) | u32::from(hdr.source_address))
    }

    pub fn decode_can29_id(can_id: u32) -> Result<IsobusCanHeader, SpatialIsobusError> {
        if can_id > 0x1FFF_FFFF {
            return Err(SpatialIsobusError::InvalidCanExtendedId(can_id));
        }
        Ok(IsobusCanHeader {
            priority: ((can_id >> 26) & 0x07) as u8,
            pgn: (can_id >> 8) & 0x0003_FFFF,
            source_address: (can_id & 0xFF) as u8,
        })
    }

    /// Validates an ISO 11783-10 Task Controller Variable-Rate Application (`DDI 1` volume/area)
    /// setpoint in mL/ha against agronomic safety limits.
    pub fn validate_vra_prescription_rate(
        requested_ml_ha: u32,
        min_ml_ha: u32,
        max_ml_ha: u32,
    ) -> Result<u32, SpatialIsobusError> {
        if !(min_ml_ha..=max_ml_ha).contains(&requested_ml_ha) {
            return Err(SpatialIsobusError::PrescriptionRateOutOfBounds {
                requested_ml_ha,
                min_ml_ha,
                max_ml_ha,
            });
        }
        Ok(requested_ml_ha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_ogc_wkb_and_enforces_rfc7946_counter_clockwise_polygon_winding() {
        let madrid = Wgs84Point::new(-3.7038, 40.4168).expect("Madrid WGS84");
        let wkb = OgcWkbAndRfc7946SpatialCodec::encode_point_wkb(madrid);
        let decoded = OgcWkbAndRfc7946SpatialCodec::decode_point_wkb(&wkb).expect("decode WKB");
        assert_eq!(decoded, madrid);

        // Counter-clockwise exterior parcel around Extremadura:
        let ccw_exterior = vec![
            Wgs84Point::new(-5.90, 39.40).expect("p0"),
            Wgs84Point::new(-5.80, 39.40).expect("p1"),
            Wgs84Point::new(-5.80, 39.50).expect("p2"),
            Wgs84Point::new(-5.90, 39.50).expect("p3"),
            Wgs84Point::new(-5.90, 39.40).expect("p4"),
        ];
        let poly_wkb = OgcWkbAndRfc7946SpatialCodec::encode_rfc7946_polygon_wkb(
            std::slice::from_ref(&ccw_exterior),
        )
        .expect("valid CCW exterior ring");
        assert_eq!(poly_wkb.len(), 9 + 4 + 5 * 16);

        // Reversed (clockwise) exterior ring violates RFC 7946 §3.1.6!
        let mut cw_bad = ccw_exterior;
        cw_bad.reverse();
        assert!(matches!(
            OgcWkbAndRfc7946SpatialCodec::encode_rfc7946_polygon_wkb(&[cw_bad]),
            Err(SpatialIsobusError::ExteriorRingMustBeCounterClockwise { .. })
        ));
    }

    #[test]
    fn preserves_hilbert_spatial_locality_and_evaluates_geofence_and_haversine() {
        let parcel = vec![
            Wgs84Point::new(-5.90, 39.40).expect("p0"),
            Wgs84Point::new(-5.80, 39.40).expect("p1"),
            Wgs84Point::new(-5.80, 39.50).expect("p2"),
            Wgs84Point::new(-5.90, 39.50).expect("p3"),
            Wgs84Point::new(-5.90, 39.40).expect("p4"),
        ];
        let tractor_in = Wgs84Point::new(-5.85, 39.45).expect("inside");
        let tractor_near = Wgs84Point::new(-5.8501, 39.4501).expect("nearby");
        let far_tokyo = Wgs84Point::new(139.6917, 35.6895).expect("Tokyo");

        assert!(HilbertSpatialIndexEngine::ring_contains_point(
            &parcel, tractor_in
        ));
        assert!(!HilbertSpatialIndexEngine::ring_contains_point(
            &parcel, far_tokyo
        ));

        let h_in = HilbertSpatialIndexEngine::hilbert_key_order16(tractor_in);
        let h_near = HilbertSpatialIndexEngine::hilbert_key_order16(tractor_near);
        let h_far = HilbertSpatialIndexEngine::hilbert_key_order16(far_tokyo);
        assert!(h_in.abs_diff(h_near) < h_in.abs_diff(h_far));

        let dist_m = HilbertSpatialIndexEngine::haversine_distance_meters(tractor_in, tractor_near);
        assert!(dist_m > 10.0 && dist_m < 20.0);
    }

    #[test]
    fn roundtrips_iso11783_isobus_can29_pgn_and_guards_vra_prescription_bounds() {
        // PGN 0x00CB00 (51968 = Process Data Message TC-to-ECU), Priority 3, SA 0x80
        let hdr = IsobusCanHeader {
            priority: 3,
            pgn: 0x00CB00,
            source_address: 0x80,
        };
        let can_id = Iso11783IsobusTelemetryCodec::encode_can29_id(hdr).expect("encode CAN29");
        assert_eq!(
            Iso11783IsobusTelemetryCodec::decode_can29_id(can_id).expect("decode CAN29"),
            hdr
        );
        assert_eq!(
            Iso11783IsobusTelemetryCodec::validate_vra_prescription_rate(125_000, 50_000, 250_000)
                .expect("valid VRA rate"),
            125_000
        );
        assert!(matches!(
            Iso11783IsobusTelemetryCodec::validate_vra_prescription_rate(400_000, 50_000, 250_000),
            Err(SpatialIsobusError::PrescriptionRateOutOfBounds { .. })
        ));
    }
}
