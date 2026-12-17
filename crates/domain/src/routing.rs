//! Order of the stops of a route (RUT-02, "Route calculation" in
//! `docs/specification.md`).
//!
//! The manager confirms or reorders the result, so a simple heuristic is
//! enough: nearest neighbour, with straight-line distances until the OSRM
//! time matrix exists.

use chrono::{DateTime, Duration, Utc};

use crate::geo::{Point, distance_m};

/// A road is longer than the straight line between two stops. A flat factor
/// is a rough stand-in until the OSRM time matrix is used.
const ROAD_FACTOR: f64 = 1.3;

/// A stop to place on the route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub id: i32,
    /// `None` until the address has been geocoded.
    pub location: Option<Point>,
}

/// Orders the stops starting from the depot: each next stop is the closest one
/// to the previous. With no depot the route starts at the first located stop.
/// Stops without a location go last, by id, because there is nothing to
/// measure them with and the manager can move them.
pub fn nearest_neighbour(depot: Option<Point>, stops: &[Stop]) -> Vec<i32> {
    let mut located: Vec<(i32, Point)> = stops
        .iter()
        .filter_map(|stop| stop.location.map(|location| (stop.id, location)))
        .collect();
    // A fixed starting order makes ties and the no-depot start deterministic.
    located.sort_by_key(|(id, _)| *id);
    let mut unlocated: Vec<i32> = stops
        .iter()
        .filter(|stop| stop.location.is_none())
        .map(|stop| stop.id)
        .collect();
    unlocated.sort_unstable();

    let mut ordered = Vec::with_capacity(stops.len());
    let mut current = depot;
    while !located.is_empty() {
        let next = match current {
            Some(from) => located
                .iter()
                .enumerate()
                .min_by(|(_, (_, a)), (_, (_, b))| {
                    distance_m(from, *a).total_cmp(&distance_m(from, *b))
                })
                .map_or(0, |(index, _)| index),
            None => 0,
        };
        let (id, location) = located.remove(next);
        ordered.push(id);
        current = Some(location);
    }
    ordered.extend(unlocated);
    ordered
}

/// Parameters of the estimate, all configurable (`setting` table).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    /// Average driving speed in km/h, including traffic lights and the like.
    pub speed_kmh: f64,
    /// Time spent at each stop: parking, walking to the door, the handover.
    pub minutes_per_stop: u32,
}

/// When the vehicle reaches each stop (RUT-03), in the order given: the
/// departure plus the driving time from the previous point plus the fixed time
/// spent at each earlier stop. A stop without a location cannot be measured,
/// so it is reached right after the previous one and the vehicle is taken to
/// stay where it was.
///
/// It is computed once, with the order of the route; it does not follow the
/// traffic.
pub fn arrival_times(
    departure: DateTime<Utc>,
    depot: Option<Point>,
    stops: &[Option<Point>],
    pace: Pace,
) -> Vec<DateTime<Utc>> {
    let service = Duration::minutes(i64::from(pace.minutes_per_stop));
    let mut clock = departure;
    let mut position = depot;
    let mut arrivals = Vec::with_capacity(stops.len());
    for (index, stop) in stops.iter().enumerate() {
        if index > 0 {
            clock += service;
        }
        if let (Some(from), Some(to)) = (position, stop) {
            let seconds = distance_m(from, *to) * ROAD_FACTOR / (pace.speed_kmh / 3.6);
            clock += Duration::seconds(seconds.round() as i64);
        }
        arrivals.push(clock);
        position = stop.or(position);
    }
    arrivals
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: i32, lon: f64) -> Stop {
        Stop {
            id,
            location: Some(Point { lat: 0.0, lon }),
        }
    }

    const DEPOT: Point = Point { lat: 0.0, lon: 0.0 };

    #[test]
    fn goes_to_the_closest_stop_each_time() {
        let stops = [at(1, 0.30), at(2, 0.10), at(3, 0.20)];
        assert_eq!(nearest_neighbour(Some(DEPOT), &stops), vec![2, 3, 1]);
    }

    #[test]
    fn starts_from_the_depot_not_from_the_first_stop() {
        // Stop 1 is first in the list, but stop 2 is the one next to the depot.
        let stops = [at(1, 0.50), at(2, 0.01)];
        assert_eq!(nearest_neighbour(Some(DEPOT), &stops), vec![2, 1]);
    }

    #[test]
    fn without_a_depot_it_starts_at_the_lowest_id() {
        let stops = [at(5, 0.30), at(2, 0.10), at(9, 0.20)];
        assert_eq!(nearest_neighbour(None, &stops), vec![2, 9, 5]);
    }

    #[test]
    fn stops_without_location_go_last() {
        let stops = [
            Stop {
                id: 1,
                location: None,
            },
            at(2, 0.10),
            Stop {
                id: 0,
                location: None,
            },
        ];
        assert_eq!(nearest_neighbour(Some(DEPOT), &stops), vec![2, 0, 1]);
    }

    #[test]
    fn handles_nothing_and_one_stop() {
        assert!(nearest_neighbour(Some(DEPOT), &[]).is_empty());
        assert_eq!(nearest_neighbour(Some(DEPOT), &[at(4, 1.0)]), vec![4]);
    }

    fn at_9() -> DateTime<Utc> {
        use chrono::TimeZone;
        Utc.with_ymd_and_hms(2026, 12, 18, 8, 0, 0).unwrap()
    }

    const PACE: Pace = Pace {
        speed_kmh: 30.0,
        minutes_per_stop: 5,
    };

    #[test]
    fn adds_driving_time_and_the_time_spent_at_each_stop() {
        // 0.1 degrees of longitude on the equator is about 11.1 km, which is
        // 14.5 km by road at 1.3 and 29 minutes at 30 km/h.
        let stops = [
            Some(Point { lat: 0.0, lon: 0.1 }),
            Some(Point { lat: 0.0, lon: 0.2 }),
        ];
        let arrivals = arrival_times(at_9(), Some(DEPOT), &stops, PACE);
        let first = (arrivals[0] - at_9()).num_seconds();
        assert!((1700..=1760).contains(&first), "{first}");
        // The second comes after the stay at the first and another equal drive.
        let second = (arrivals[1] - arrivals[0]).num_seconds();
        assert!((second - (5 * 60 + first)).abs() <= 1, "{second}");
    }

    #[test]
    fn a_longer_stay_moves_every_later_stop() {
        let stops = [
            Some(Point { lat: 0.0, lon: 0.1 }),
            Some(Point { lat: 0.0, lon: 0.2 }),
        ];
        let slow = Pace {
            minutes_per_stop: 15,
            ..PACE
        };
        let quick = arrival_times(at_9(), Some(DEPOT), &stops, PACE);
        let long = arrival_times(at_9(), Some(DEPOT), &stops, slow);
        assert_eq!(long[0], quick[0]);
        assert_eq!(long[1] - quick[1], Duration::minutes(10));
    }

    #[test]
    fn a_stop_without_location_follows_the_previous_one() {
        let stops = [
            Some(Point { lat: 0.0, lon: 0.1 }),
            None,
            Some(Point { lat: 0.0, lon: 0.1 }),
        ];
        let arrivals = arrival_times(at_9(), Some(DEPOT), &stops, PACE);
        assert_eq!(arrivals[1] - arrivals[0], Duration::minutes(5));
        // The third is at the same place as the first: no driving, only the stays.
        assert_eq!(arrivals[2] - arrivals[1], Duration::minutes(5));
    }

    #[test]
    fn without_a_depot_the_first_stop_is_at_the_departure() {
        let stops = [Some(Point { lat: 0.0, lon: 0.1 })];
        assert_eq!(arrival_times(at_9(), None, &stops, PACE), vec![at_9()]);
        assert!(arrival_times(at_9(), None, &[], PACE).is_empty());
    }
}
