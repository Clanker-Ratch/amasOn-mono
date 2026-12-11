//! Geometry helpers to move a point along a route.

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

/// Closed route: after the last waypoint the vehicle drives back to the first.
#[derive(Debug, Clone)]
pub struct Route {
    waypoints: Vec<Point>,
    /// Distance from the first waypoint to the start of each segment.
    segment_starts_m: Vec<f64>,
    length_m: f64,
}

impl Route {
    /// Returns `None` if the route has fewer than two distinct waypoints.
    pub fn new(waypoints: Vec<Point>) -> Option<Self> {
        let mut segment_starts_m = Vec::with_capacity(waypoints.len());
        let mut length_m = 0.0;
        for (i, &from) in waypoints.iter().enumerate() {
            segment_starts_m.push(length_m);
            length_m += distance_m(from, waypoints[(i + 1) % waypoints.len()]);
        }
        (waypoints.len() >= 2 && length_m > 0.0).then_some(Self {
            waypoints,
            segment_starts_m,
            length_m,
        })
    }

    pub fn length_m(&self) -> f64 {
        self.length_m
    }

    /// Point reached after driving `driven_m` meters from the first waypoint,
    /// looping over the route as many times as needed.
    pub fn point_at(&self, driven_m: f64) -> Point {
        let driven_m = driven_m.rem_euclid(self.length_m);
        // Last segment whose start is not past the driven distance.
        let i = self
            .segment_starts_m
            .partition_point(|&start| start <= driven_m)
            - 1;
        let from = self.waypoints[i];
        let to = self.waypoints[(i + 1) % self.waypoints.len()];
        let segment_m = distance_m(from, to);
        let t = if segment_m > 0.0 {
            (driven_m - self.segment_starts_m[i]) / segment_m
        } else {
            0.0
        };
        // Linear interpolation is accurate enough for city-sized segments.
        Point {
            lat: from.lat + (to.lat - from.lat) * t,
            lon: from.lon + (to.lon - from.lon) * t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Route {
        Route::new(vec![
            Point { lat: 0.0, lon: 0.0 },
            Point {
                lat: 0.0,
                lon: 0.01,
            },
            Point {
                lat: 0.01,
                lon: 0.01,
            },
            Point {
                lat: 0.01,
                lon: 0.0,
            },
        ])
        .unwrap()
    }

    fn assert_close(a: Point, b: Point) {
        assert!(distance_m(a, b) < 0.5, "{a:?} is not close to {b:?}");
    }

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

    #[test]
    fn starts_at_the_first_waypoint() {
        assert_close(square().point_at(0.0), Point { lat: 0.0, lon: 0.0 });
    }

    #[test]
    fn interpolates_inside_a_segment() {
        let route = square();
        let side = distance_m(
            Point { lat: 0.0, lon: 0.0 },
            Point {
                lat: 0.0,
                lon: 0.01,
            },
        );
        assert_close(
            route.point_at(side / 2.0),
            Point {
                lat: 0.0,
                lon: 0.005,
            },
        );
        assert_close(
            route.point_at(side * 1.5),
            Point {
                lat: 0.005,
                lon: 0.01,
            },
        );
    }

    #[test]
    fn loops_back_to_the_start() {
        let route = square();
        assert_close(
            route.point_at(route.length_m()),
            Point { lat: 0.0, lon: 0.0 },
        );
        assert_close(
            route.point_at(route.length_m() * 3.0),
            Point { lat: 0.0, lon: 0.0 },
        );
    }

    #[test]
    fn rejects_degenerate_routes() {
        assert!(Route::new(vec![Point { lat: 1.0, lon: 1.0 }]).is_none());
        assert!(Route::new(vec![Point { lat: 1.0, lon: 1.0 }; 3]).is_none());
    }
}
