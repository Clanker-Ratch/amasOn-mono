//! Coordinates and distances shared by the API and the simulator.

/// A coordinate in decimal degrees (WGS 84).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
}

const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Great-circle distance in meters.
pub fn distance_m(a: Point, b: Point) -> f64 {
    let (lat1, lat2) = (a.lat.to_radians(), b.lat.to_radians());
    let d_lat = lat2 - lat1;
    let d_lon = (b.lon - a.lon).to_radians();
    let h = (d_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_matches_a_known_value() {
        // One hundredth of a degree of latitude is about 1112 m.
        let d = distance_m(
            Point { lat: 0.0, lon: 0.0 },
            Point {
                lat: 0.01,
                lon: 0.0,
            },
        );
        assert!((d - 1112.0).abs() < 1.0, "{d}");
    }
}
