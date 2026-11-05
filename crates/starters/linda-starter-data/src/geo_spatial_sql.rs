//! 6-engine Geo-Spatial Bounding-Box & Haversine Great-Circle Proximity SQL Catalog
//! (`linda_starter_data::geo_spatial_sql`).
//!
//! Enables sub-millisecond proximity searches ("nearest clinics / stores / IoT sensors
//! within `R` meters") across **all 6 SQL engines** (SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server, and Oracle Database) WITHOUT requiring external spatial
//! extensions (`PostGIS`, `Oracle Locator`, etc.):
//! 1. Computes an index-friendly `GeoBoundingBox` (`lat BETWEEN min_lat AND max_lat`)
//!    so standard B-Tree composite indexes eliminate >99% of rows immediately.
//! 2. Refines surviving rows with the exact spherical **Haversine** formula (`ASIN(SQRT(...))`).

use crate::dialect::{DialectError, SqlDialect};
use crate::query_builder::{BuiltQuery, SqlValue};

/// IUGG mean Earth radius in meters (`6_371_008.8` m).
pub const EARTH_MEAN_RADIUS_METERS: f64 = 6_371_008.8;

/// Validated WGS-84 geographic coordinate (`latitude` in `-90..=90`, `longitude` in `-180..=180`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoPoint {
    latitude: f64,
    longitude: f64,
}

impl GeoPoint {
    /// Validates WGS-84 bounds and rejects `NaN` / `Infinity`.
    pub fn new(latitude: f64, longitude: f64) -> Result<Self, DialectError> {
        if !latitude.is_finite() || !(-90.0..=90.0).contains(&latitude) {
            return Err(DialectError::InvalidIdentifier {
                dialect: "wgs84",
                identifier: format!("{latitude}"),
                reason: "latitude must be finite in -90.0..=90.0",
            });
        }
        if !longitude.is_finite() || !(-180.0..=180.0).contains(&longitude) {
            return Err(DialectError::InvalidIdentifier {
                dialect: "wgs84",
                identifier: format!("{longitude}"),
                reason: "longitude must be finite in -180.0..=180.0",
            });
        }
        Ok(Self {
            latitude,
            longitude,
        })
    }

    /// Latitude in decimal degrees.
    #[must_use]
    pub const fn latitude(self) -> f64 {
        self.latitude
    }

    /// Longitude in decimal degrees.
    #[must_use]
    pub const fn longitude(self) -> f64 {
        self.longitude
    }

    /// Great-circle Haversine distance in meters between `self` and `other`.
    #[must_use]
    pub fn haversine_distance_meters(self, other: Self) -> f64 {
        let lat1 = self.latitude.to_radians();
        let lat2 = other.latitude.to_radians();
        let dlat = (other.latitude - self.latitude).to_radians();
        let dlon = (other.longitude - self.longitude).to_radians();
        let a = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
        2.0 * EARTH_MEAN_RADIUS_METERS * a.clamp(0.0, 1.0).sqrt().asin()
    }
}

/// Axis-aligned WGS-84 bounding box used for B-Tree index pre-filtering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoBoundingBox {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl GeoBoundingBox {
    /// Computes a conservative bounding box around `center` for `radius_meters > 0`.
    pub fn around(center: GeoPoint, radius_meters: f64) -> Result<Self, DialectError> {
        if !radius_meters.is_finite() || radius_meters <= 0.0 || radius_meters > 20_000_000.0 {
            return Err(DialectError::InvalidIdentifier {
                dialect: "wgs84",
                identifier: format!("{radius_meters}"),
                reason: "radius_meters must be finite in (0.0, 20_000_000.0]",
            });
        }
        let angular_rad = radius_meters / EARTH_MEAN_RADIUS_METERS;
        let delta_lat = angular_rad.to_degrees();
        let min_lat = (center.latitude - delta_lat).max(-90.0);
        let max_lat = (center.latitude + delta_lat).min(90.0);

        let cos_lat = center.latitude.to_radians().cos().abs();
        let (min_lon, max_lon) = if min_lat <= -89.9 || max_lat >= 89.9 || cos_lat < 1e-6 {
            (-180.0, 180.0)
        } else {
            let delta_lon = (angular_rad / cos_lat).to_degrees();
            if delta_lon >= 180.0 {
                (-180.0, 180.0)
            } else {
                (
                    (center.longitude - delta_lon).max(-180.0),
                    (center.longitude + delta_lon).min(180.0),
                )
            }
        };
        Ok(Self {
            min_lat,
            max_lat,
            min_lon,
            max_lon,
        })
    }
}

/// 6-engine SQL catalog for B-Tree bounding-box + Haversine proximity search.
pub struct GeoSpatialSqlCatalog;

impl GeoSpatialSqlCatalog {
    /// Builds a parameterized proximity query returning rows within `radius_meters` of `center`,
    /// ordered by ascending `distance_meters` and capped at `limit`.
    #[allow(clippy::too_many_arguments)]
    pub fn select_within_radius_sql(
        dialect: SqlDialect,
        table_name: &str,
        lat_column: &str,
        lon_column: &str,
        center: GeoPoint,
        radius_meters: f64,
        limit: u32,
    ) -> Result<BuiltQuery, DialectError> {
        let q_table = dialect.quote_identifier(table_name)?;
        let q_lat = dialect.quote_identifier(lat_column)?;
        let q_lon = dialect.quote_identifier(lon_column)?;
        let bbox = GeoBoundingBox::around(center, radius_meters)?;
        let safe_limit = limit.clamp(1, 1_000);

        // Degree-to-radian factor (pi / 180) works identically across all 6 engines
        // (including Oracle, which lacks a built-in `RADIANS()` function!).
        const DEG_TO_RAD: &str = "0.017453292519943295";
        let p_clat1 = dialect.placeholder(1);
        let p_clat2 = dialect.placeholder(2);
        let p_clon = dialect.placeholder(3);
        let p_min_lat = dialect.placeholder(4);
        let p_max_lat = dialect.placeholder(5);
        let p_min_lon = dialect.placeholder(6);
        let p_max_lon = dialect.placeholder(7);
        let p_radius = dialect.placeholder(8);

        let pow_dlat = format!("POWER(SIN(({q_lat} - {p_clat1}) * {DEG_TO_RAD} * 0.5), 2)");
        let pow_dlon = format!(
            "COS({p_clat2} * {DEG_TO_RAD}) * COS({q_lat} * {DEG_TO_RAD}) * POWER(SIN(({q_lon} - {p_clon}) * {DEG_TO_RAD} * 0.5), 2)"
        );
        let dist_expr = format!("(12742017.6 * ASIN(SQRT({pow_dlat} + {pow_dlon})))");

        let inner = format!(
            "SELECT t.*, {dist_expr} AS distance_meters FROM {q_table} t \
             WHERE {q_lat} BETWEEN {p_min_lat} AND {p_max_lat} \
             AND {q_lon} BETWEEN {p_min_lon} AND {p_max_lon}"
        );

        let sql = match dialect {
            SqlDialect::Mssql => format!(
                "SELECT TOP ({safe_limit}) * FROM ({inner}) geo_q \
                 WHERE distance_meters <= {p_radius} ORDER BY distance_meters ASC"
            ),
            SqlDialect::Oracle => format!(
                "SELECT * FROM ({inner}) geo_q \
                 WHERE distance_meters <= {p_radius} ORDER BY distance_meters ASC \
                 FETCH FIRST {safe_limit} ROWS ONLY"
            ),
            SqlDialect::Sqlite | SqlDialect::Postgres | SqlDialect::MySql | SqlDialect::MariaDb => {
                format!(
                    "SELECT * FROM ({inner}) geo_q \
                     WHERE distance_meters <= {p_radius} ORDER BY distance_meters ASC \
                     LIMIT {safe_limit}"
                )
            }
        };

        Ok(BuiltQuery {
            dialect,
            sql,
            params: vec![
                SqlValue::Float64(center.latitude),
                SqlValue::Float64(center.latitude),
                SqlValue::Float64(center.longitude),
                SqlValue::Float64(bbox.min_lat),
                SqlValue::Float64(bbox.max_lat),
                SqlValue::Float64(bbox.min_lon),
                SqlValue::Float64(bbox.max_lon),
                SqlValue::Float64(radius_meters),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_haversine_distance_and_generates_six_engine_proximity_sql() {
        // Cáceres (39.4753, -6.3724) -> Mérida (38.9161, -6.3437) ~ 62.2 km
        let caceres = GeoPoint::new(39.4753, -6.3724).unwrap();
        let merida = GeoPoint::new(38.9161, -6.3437).unwrap();
        let dist_km = caceres.haversine_distance_meters(merida) / 1_000.0;
        assert!((61.5..=63.0).contains(&dist_km), "dist_km={dist_km}");

        for dialect in [
            SqlDialect::Sqlite,
            SqlDialect::Postgres,
            SqlDialect::MySql,
            SqlDialect::MariaDb,
            SqlDialect::Mssql,
            SqlDialect::Oracle,
        ] {
            let q = GeoSpatialSqlCatalog::select_within_radius_sql(
                dialect,
                "vet_clinics",
                "latitude",
                "longitude",
                caceres,
                25_000.0,
                10,
            )
            .expect("valid geo proximity query");
            assert!(q.sql.contains("ASIN(SQRT("), "{dialect:?}: {}", q.sql);
            assert_eq!(q.params.len(), 8);
        }

        assert!(GeoPoint::new(95.0, 0.0).is_err());
        assert!(GeoPoint::new(0.0, -181.0).is_err());
        assert!(GeoBoundingBox::around(caceres, -10.0).is_err());
    }
}
