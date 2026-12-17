//! Route deviation alarm (TRK-02): how far a vehicle is from its route and
//! for how long it has been too far.

use chrono::{DateTime, Duration, Utc};

use crate::geo::{Point, distance_m};

/// Threshold of a route when nobody changed it.
pub const DEFAULT_THRESHOLD_M: u32 = 2_000;
/// Largest threshold a route can have.
pub const MAX_THRESHOLD_M: u32 = 10_000;
/// A van must stay over the threshold for longer than this to raise the
/// alarm, so a poor GPS reading does not trigger a false one.
pub const MIN_DEVIATION: Duration = Duration::minutes(2);

/// Distance in meters from `point` to the closest point of the polyline, or
/// `None` when the route has no points.
pub fn distance_to_route_m(point: Point, route: &[Point]) -> Option<f64> {
    match route {
        [] => None,
        [only] => Some(distance_m(point, *only)),
        _ => route
            .windows(2)
            .map(|segment| distance_to_segment_m(point, segment[0], segment[1]))
            .min_by(f64::total_cmp),
    }
}

/// Distance to one segment on a plane centred on `point`. Segments of a
/// route are short, so the error of ignoring the curvature is negligible.
fn distance_to_segment_m(point: Point, from: Point, to: Point) -> f64 {
    const METERS_PER_DEGREE: f64 = 111_195.0;
    let lon_scale = point.lat.to_radians().cos();
    let local = |p: Point| {
        (
            (p.lon - point.lon) * lon_scale * METERS_PER_DEGREE,
            (p.lat - point.lat) * METERS_PER_DEGREE,
        )
    };
    let (ax, ay) = local(from);
    let (bx, by) = local(to);
    let (dx, dy) = (bx - ax, by - ay);
    let length_sq = dx * dx + dy * dy;
    // Fraction of the segment closest to the point; the point is the origin.
    let t = if length_sq > 0.0 {
        (-(ax * dx + ay * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ax + t * dx).hypot(ay + t * dy)
}

/// Keeps a threshold in the allowed range, because it is typed by a person.
pub fn clamp_threshold_m(threshold_m: u32) -> u32 {
    threshold_m.clamp(1, MAX_THRESHOLD_M)
}

/// Follows one vehicle and says when its deviation becomes an alarm.
#[derive(Debug, Default, Clone)]
pub struct DeviationMonitor {
    /// When the vehicle went over the threshold, while it stays over it.
    over_since: Option<DateTime<Utc>>,
    /// The alarm of the current deviation was already raised.
    raised: bool,
}

impl DeviationMonitor {
    /// Feeds one position. Returns `true` once per deviation: when the
    /// vehicle has been over the threshold for more than [`MIN_DEVIATION`].
    /// Coming back under the threshold ends the deviation.
    pub fn observe(&mut self, distance_m: f64, threshold_m: u32, at: DateTime<Utc>) -> bool {
        if distance_m <= f64::from(threshold_m) {
            *self = Self::default();
            return false;
        }
        let since = *self.over_since.get_or_insert(at);
        if self.raised || at - since <= MIN_DEVIATION {
            return false;
        }
        self.raised = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn point(lat: f64, lon: f64) -> Point {
        Point { lat, lon }
    }

    fn at(seconds: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 17, 9, 0, 0).unwrap() + Duration::seconds(seconds)
    }

    #[test]
    fn distance_to_a_segment_is_perpendicular_inside_it() {
        let route = [point(36.70, -4.45), point(36.70, -4.40)];
        // 0.01 degrees of latitude north of the middle: about 1112 m.
        let d = distance_to_route_m(point(36.71, -4.425), &route).unwrap();
        assert!((d - 1112.0).abs() < 5.0, "{d}");
    }

    #[test]
    fn distance_beyond_the_end_is_to_the_end_point() {
        let route = [point(36.70, -4.45), point(36.70, -4.40)];
        let end = point(36.70, -4.40);
        let outside = point(36.70, -4.38);
        let d = distance_to_route_m(outside, &route).unwrap();
        assert!((d - distance_m(outside, end)).abs() < 5.0, "{d}");
    }

    #[test]
    fn distance_uses_the_closest_segment() {
        let route = [point(0.0, 0.0), point(0.0, 0.1), point(0.1, 0.1)];
        let d = distance_to_route_m(point(0.05, 0.1), &route).unwrap();
        assert!(d < 1.0, "{d}");
    }

    #[test]
    fn route_without_points_has_no_distance() {
        assert_eq!(distance_to_route_m(point(0.0, 0.0), &[]), None);
        let d = distance_to_route_m(point(0.0, 0.01), &[point(0.0, 0.0)]).unwrap();
        assert!((d - 1112.0).abs() < 5.0, "{d}");
    }

    #[test]
    fn threshold_is_kept_in_range() {
        assert_eq!(clamp_threshold_m(0), 1);
        assert_eq!(clamp_threshold_m(500), 500);
        assert_eq!(clamp_threshold_m(50_000), MAX_THRESHOLD_M);
    }

    #[test]
    fn alarm_needs_more_than_two_minutes_over_the_threshold() {
        let mut monitor = DeviationMonitor::default();
        assert!(!monitor.observe(3000.0, 2000, at(0)));
        assert!(!monitor.observe(3000.0, 2000, at(60)));
        // Exactly two minutes is not "more than" two minutes.
        assert!(!monitor.observe(3000.0, 2000, at(120)));
        assert!(monitor.observe(3000.0, 2000, at(125)));
    }

    #[test]
    fn alarm_is_raised_once_per_deviation() {
        let mut monitor = DeviationMonitor::default();
        monitor.observe(3000.0, 2000, at(0));
        assert!(monitor.observe(3000.0, 2000, at(130)));
        assert!(!monitor.observe(3000.0, 2000, at(135)));
        assert!(!monitor.observe(3000.0, 2000, at(600)));
    }

    #[test]
    fn coming_back_resets_the_timer_and_allows_a_new_alarm() {
        let mut monitor = DeviationMonitor::default();
        monitor.observe(3000.0, 2000, at(0));
        monitor.observe(3000.0, 2000, at(100));
        // A short return to the route restarts the two minutes.
        assert!(!monitor.observe(500.0, 2000, at(105)));
        assert!(!monitor.observe(3000.0, 2000, at(110)));
        assert!(!monitor.observe(3000.0, 2000, at(200)));
        assert!(monitor.observe(3000.0, 2000, at(235)));
        assert!(!monitor.observe(100.0, 2000, at(240)));
        monitor.observe(3000.0, 2000, at(300));
        assert!(monitor.observe(3000.0, 2000, at(430)));
    }

    #[test]
    fn a_distance_equal_to_the_threshold_is_not_a_deviation() {
        let mut monitor = DeviationMonitor::default();
        assert!(!monitor.observe(2000.0, 2000, at(0)));
        assert!(!monitor.observe(2000.0, 2000, at(500)));
    }
}
