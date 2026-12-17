//! Which vehicle a parcel goes in when it is scanned in the warehouse
//! (RUT-01, "Assignment in the warehouse" in `docs/specification.md`).
//!
//! The rules are pure functions so they are tested without a database. The
//! API decides which vehicles are in service and have an available driver
//! (rule 1) and hands the survivors over as [`Candidate`]s.

use crate::geo::{Point, distance_m};

/// The parcel being scanned.
#[derive(Debug, Clone, PartialEq)]
pub struct Parcel {
    pub weight_g: u64,
    /// `None` when the dimensions were not recorded.
    pub volume_cm3: Option<u64>,
    /// `None` until the address has been geocoded.
    pub destination: Option<Point>,
}

/// A vehicle in service whose driver is available today, and what it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub vehicle_id: i32,
    pub max_load_g: u64,
    /// `None` when the vehicle has no volume limit recorded.
    pub max_volume_cm3: Option<u64>,
    /// Weight of the parcels already assigned to it.
    pub loaded_g: u64,
    /// Volume of the parcels already assigned to it that have dimensions.
    pub loaded_volume_cm3: u64,
    /// Destinations of the parcels already assigned to it.
    pub stops: Vec<Point>,
}

/// Why a vehicle cannot take the parcel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    Weight,
    Volume,
}

impl Candidate {
    /// Whether the remaining load and volume can take the parcel (rule 2).
    pub fn check(&self, parcel: &Parcel) -> Result<(), Rejection> {
        let weight = self.loaded_g.saturating_add(parcel.weight_g);
        if weight > self.max_load_g {
            return Err(Rejection::Weight);
        }
        // A limit that is not recorded, or a parcel without dimensions, cannot reject it.
        if let (Some(max), Some(volume)) = (self.max_volume_cm3, parcel.volume_cm3)
            && self.loaded_volume_cm3.saturating_add(volume) > max
        {
            return Err(Rejection::Volume);
        }
        Ok(())
    }

    /// Distance from the destination to the closest stop it already has.
    fn distance_to_stops_m(&self, destination: Point) -> Option<f64> {
        self.stops
            .iter()
            .map(|stop| distance_m(*stop, destination))
            .min_by(f64::total_cmp)
    }
}

/// The vehicles that can take the parcel, best first (rules 2 and 3). The
/// first one is the suggestion and the rest are what the operator can pick
/// instead.
///
/// Best is the vehicle whose stops are closest to the destination. A vehicle
/// with no stops yet comes after those that have some, since it adds a whole
/// new trip; ties go to the one with more room left and then to the lowest id,
/// so the answer never changes between two scans.
pub fn rank(parcel: &Parcel, candidates: &[Candidate]) -> Vec<i32> {
    let mut fitting: Vec<(&Candidate, Option<f64>)> = candidates
        .iter()
        .filter(|candidate| candidate.check(parcel).is_ok())
        .map(|candidate| {
            let distance = parcel
                .destination
                .and_then(|destination| candidate.distance_to_stops_m(destination));
            (candidate, distance)
        })
        .collect();
    fitting.sort_by(|(a, a_distance), (b, b_distance)| {
        let by_distance = match (a_distance, b_distance) {
            (Some(a), Some(b)) => a.total_cmp(b),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        by_distance
            .then_with(|| remaining_g(b).cmp(&remaining_g(a)))
            .then_with(|| a.vehicle_id.cmp(&b.vehicle_id))
    });
    fitting
        .into_iter()
        .map(|(candidate, _)| candidate.vehicle_id)
        .collect()
}

fn remaining_g(candidate: &Candidate) -> u64 {
    candidate.max_load_g.saturating_sub(candidate.loaded_g)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MALAGA: Point = Point {
        lat: 36.72,
        lon: -4.42,
    };
    const NEAR_MALAGA: Point = Point {
        lat: 36.73,
        lon: -4.43,
    };
    const SEVILLE: Point = Point {
        lat: 37.39,
        lon: -5.99,
    };

    fn van(vehicle_id: i32, stops: Vec<Point>) -> Candidate {
        Candidate {
            vehicle_id,
            max_load_g: 1_000_000,
            max_volume_cm3: None,
            loaded_g: 0,
            loaded_volume_cm3: 0,
            stops,
        }
    }

    fn parcel(weight_g: u64) -> Parcel {
        Parcel {
            weight_g,
            volume_cm3: None,
            destination: Some(MALAGA),
        }
    }

    #[test]
    fn picks_the_vehicle_whose_stops_are_closest() {
        let vans = [van(1, vec![SEVILLE]), van(2, vec![NEAR_MALAGA, SEVILLE])];
        assert_eq!(rank(&parcel(500), &vans), vec![2, 1]);
    }

    #[test]
    fn a_vehicle_with_stops_beats_an_empty_one() {
        let vans = [van(1, vec![]), van(2, vec![SEVILLE])];
        assert_eq!(rank(&parcel(500), &vans), vec![2, 1]);
    }

    #[test]
    fn skips_a_vehicle_that_cannot_take_the_weight() {
        let mut motorbike = van(1, vec![NEAR_MALAGA]);
        motorbike.max_load_g = 20_000;
        let vans = [motorbike, van(2, vec![SEVILLE])];
        assert_eq!(rank(&parcel(50_000), &vans), vec![2]);
    }

    #[test]
    fn counts_what_is_already_loaded() {
        let mut full = van(1, vec![NEAR_MALAGA]);
        full.max_load_g = 10_000;
        full.loaded_g = 9_000;
        assert!(full.check(&parcel(1_000)).is_ok());
        assert_eq!(full.check(&parcel(1_001)), Err(Rejection::Weight));
    }

    #[test]
    fn skips_a_vehicle_without_volume_left() {
        let mut small = van(1, vec![NEAR_MALAGA]);
        small.max_volume_cm3 = Some(100_000);
        small.loaded_volume_cm3 = 80_000;
        let mut bulky = parcel(500);
        bulky.volume_cm3 = Some(30_000);
        assert_eq!(small.check(&bulky), Err(Rejection::Volume));
        // Without dimensions the volume cannot reject it.
        assert!(small.check(&parcel(500)).is_ok());
    }

    #[test]
    fn nobody_fits() {
        assert!(rank(&parcel(5_000_000), &[van(1, vec![]), van(2, vec![])]).is_empty());
        assert!(rank(&parcel(1), &[]).is_empty());
    }

    #[test]
    fn without_coordinates_the_roomiest_vehicle_wins() {
        let mut busy = van(1, vec![NEAR_MALAGA]);
        busy.loaded_g = 600_000;
        let vans = [busy, van(2, vec![SEVILLE])];
        let mut unlocated = parcel(500);
        unlocated.destination = None;
        assert_eq!(rank(&unlocated, &vans), vec![2, 1]);
    }

    #[test]
    fn ties_go_to_the_lowest_id() {
        let vans = [van(7, vec![]), van(3, vec![])];
        assert_eq!(rank(&parcel(500), &vans), vec![3, 7]);
    }
}
