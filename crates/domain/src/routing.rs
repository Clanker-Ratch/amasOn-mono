//! Order of the stops of a route (RUT-02, "Route calculation" in
//! `docs/specification.md`).
//!
//! The manager confirms or reorders the result, so a simple heuristic is
//! enough: nearest neighbour, with straight-line distances until the OSRM
//! time matrix exists.

use crate::geo::{Point, distance_m};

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
}
