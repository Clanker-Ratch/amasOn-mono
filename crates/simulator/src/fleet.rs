//! The ten simulated vans and their fixed routes in Málaga.
//!
//! Routes are hand-picked loops between well-known places, joined by straight
//! lines. Real road geometry comes with SIM-02, once routes exist in the API.

use std::time::Duration;

use chrono::{DateTime, Utc};
use domain::tracking::VehiclePosition;

use crate::geo::{Point, Route};

/// One simulated van driving its route in a loop at a constant speed.
#[derive(Debug, Clone)]
pub struct Van {
    pub id: String,
    pub speed_kmh: f64,
    pub route: Route,
    /// Leaves its route after [`DEVIATION_START`] to test the deviation alarm.
    pub deviates: bool,
}

/// Simulated time a deviating van keeps to its route before leaving it.
const DEVIATION_START: Duration = Duration::from_secs(60);
/// How far north a deviating van drifts: 0.03 degrees are about 3.3 km, over
/// the 2 km default threshold of the alarm.
const DEVIATION_LAT: f64 = 0.03;

impl Van {
    /// Position after `elapsed` of simulated time since the start.
    fn position_at(
        &self,
        elapsed: Duration,
        timestamp: DateTime<Utc>,
        speed: f64,
    ) -> VehiclePosition {
        let point = self
            .route
            .point_at(self.speed_kmh / 3.6 * elapsed.as_secs_f64());
        let drift = if self.deviates && elapsed >= DEVIATION_START {
            DEVIATION_LAT
        } else {
            0.0
        };
        VehiclePosition {
            vehicle: self.id.clone(),
            lat: point.lat + drift,
            lon: point.lon,
            // Report the accelerated speed so it matches the distance observed
            // between two messages sent in real time.
            speed: self.speed_kmh * speed,
            timestamp,
            simulated: true,
        }
    }
}

// (speed in km/h, waypoints as (lat, lon))
const ROUTES: [(f64, &[(f64, f64)]); 10] = [
    // Historic centre: Plaza de la Constitución, Alameda, Muelle Uno, La Merced
    (
        25.0,
        &[
            (36.7213, -4.4214),
            (36.7175, -4.4235),
            (36.7166, -4.4155),
            (36.7190, -4.4170),
            (36.7240, -4.4180),
        ],
    ),
    // East coast: port, La Malagueta, Baños del Carmen, Pedregalejo
    (
        35.0,
        &[
            (36.7185, -4.4130),
            (36.7190, -4.4060),
            (36.7205, -4.3900),
            (36.7230, -4.3780),
            (36.7215, -4.3950),
        ],
    ),
    // El Palo
    (
        30.0,
        &[
            (36.7235, -4.3620),
            (36.7250, -4.3550),
            (36.7210, -4.3700),
            (36.7225, -4.3800),
        ],
    ),
    // Teatinos and the university campus
    (
        40.0,
        &[
            (36.7160, -4.4760),
            (36.7230, -4.4690),
            (36.7190, -4.4620),
            (36.7130, -4.4700),
        ],
    ),
    // Carretera de Cádiz, Huelin and La Misericordia
    (
        30.0,
        &[
            (36.7075, -4.4380),
            (36.7030, -4.4430),
            (36.6990, -4.4500),
            (36.7050, -4.4520),
            (36.7100, -4.4450),
        ],
    ),
    // Airport area
    (
        50.0,
        &[
            (36.6750, -4.4920),
            (36.6850, -4.4740),
            (36.6930, -4.4600),
            (36.6820, -4.4800),
        ],
    ),
    // Parque Tecnológico de Andalucía
    (
        45.0,
        &[
            (36.7350, -4.5560),
            (36.7310, -4.5470),
            (36.7250, -4.5520),
            (36.7290, -4.5600),
        ],
    ),
    // Ciudad Jardín and the north
    (
        30.0,
        &[
            (36.7370, -4.4250),
            (36.7450, -4.4230),
            (36.7420, -4.4160),
            (36.7320, -4.4190),
        ],
    ),
    // Polígono Guadalhorce
    (
        40.0,
        &[
            (36.6990, -4.4790),
            (36.7050, -4.4880),
            (36.6950, -4.4950),
            (36.6910, -4.4850),
        ],
    ),
    // Cruz de Humilladero and Carranque
    (
        30.0,
        &[
            (36.7170, -4.4400),
            (36.7230, -4.4430),
            (36.7260, -4.4350),
            (36.7200, -4.4320),
        ],
    ),
];

/// The ten vans of the fixed-route simulation, named `van-1` to `van-10`.
pub fn malaga_fleet() -> Vec<Van> {
    ROUTES
        .iter()
        .enumerate()
        .map(|(i, &(speed_kmh, waypoints))| Van {
            id: format!("van-{}", i + 1),
            speed_kmh,
            route: Route::new(
                waypoints
                    .iter()
                    .map(|&(lat, lon)| Point { lat, lon })
                    .collect(),
            )
            .expect("fixed routes have at least two distinct waypoints"),
            deviates: false,
        })
        .collect()
}

/// Makes the van with this id leave its route. Returns `false` if the fleet
/// has no such van.
pub fn force_deviation(fleet: &mut [Van], id: &str) -> bool {
    fleet
        .iter_mut()
        .find(|van| van.id == id)
        .is_some_and(|van| {
            van.deviates = true;
            true
        })
}

/// Positions of every van after `real_elapsed` of wall-clock time, with time
/// accelerated by `speed` (1.0 is real time).
pub fn snapshot(
    fleet: &[Van],
    real_elapsed: Duration,
    speed: f64,
    timestamp: DateTime<Utc>,
) -> Vec<VehiclePosition> {
    let elapsed = real_elapsed.mul_f64(speed);
    fleet
        .iter()
        .map(|van| van.position_at(elapsed, timestamp, speed))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::distance_m;

    fn point(p: &VehiclePosition) -> Point {
        Point {
            lat: p.lat,
            lon: p.lon,
        }
    }

    #[test]
    fn has_ten_vans_with_unique_ids_inside_malaga() {
        let fleet = malaga_fleet();
        assert_eq!(fleet.len(), 10);

        let mut ids: Vec<_> = fleet.iter().map(|van| van.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 10);

        // Rough bounding box of the Málaga municipality.
        for &(_, waypoints) in &ROUTES {
            for &(lat, lon) in waypoints {
                assert!((36.65..=36.80).contains(&lat) && (-4.60..=-4.30).contains(&lon));
            }
        }
    }

    #[test]
    fn vans_move_at_their_speed() {
        let fleet = malaga_fleet();
        let now = Utc::now();
        let start = snapshot(&fleet, Duration::ZERO, 1.0, now);
        let later = snapshot(&fleet, Duration::from_secs(5), 1.0, now);

        for ((van, a), b) in fleet.iter().zip(&start).zip(&later) {
            let expected_m = van.speed_kmh / 3.6 * 5.0;
            // Straight line distance can only be shorter when a corner is cut.
            let moved_m = distance_m(point(a), point(b));
            assert!(
                moved_m > 0.0 && moved_m <= expected_m + 0.5,
                "{}: {moved_m}",
                van.id
            );
        }
    }

    #[test]
    fn a_deviating_van_leaves_its_route_after_a_minute() {
        let mut fleet = malaga_fleet();
        assert!(force_deviation(&mut fleet, "van-3"));
        assert!(!force_deviation(&mut fleet, "van-99"));
        let now = Utc::now();
        let normal = malaga_fleet();

        let before = snapshot(&fleet, Duration::from_secs(30), 1.0, now);
        let expected = snapshot(&normal, Duration::from_secs(30), 1.0, now);
        assert_eq!(before, expected);

        let after = snapshot(&fleet, Duration::from_secs(90), 1.0, now);
        let expected = snapshot(&normal, Duration::from_secs(90), 1.0, now);
        for (i, (a, e)) in after.iter().zip(&expected).enumerate() {
            let moved = distance_m(point(a), point(e));
            // Only van-3 (index 2) is about 3.3 km away from where it should be.
            assert_eq!(moved > 3000.0, i == 2, "{}: {moved}", a.vehicle);
        }
    }

    #[test]
    fn speed_accelerates_time() {
        let fleet = malaga_fleet();
        let now = Utc::now();
        let fast = snapshot(&fleet, Duration::from_secs(5), 10.0, now);
        let slow = snapshot(&fleet, Duration::from_secs(50), 1.0, now);

        for (van, (f, s)) in fleet.iter().zip(fast.iter().zip(&slow)) {
            assert!(distance_m(point(f), point(s)) < 0.01);
            assert_eq!(f.speed, van.speed_kmh * 10.0);
        }
    }
}
