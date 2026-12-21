//! Who drives each vehicle today (#526): every available driver without a
//! vehicle gets a free one that their licences allow.
//!
//! A pure function, so it is tested without a database. The API reads the
//! free drivers and vehicles of the day and stores the pairs it returns.

use std::collections::HashSet;

/// A driver without a vehicle today, with the licences they hold (`A`, `B`, `C`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeDriver {
    pub driver_id: i32,
    pub licenses: Vec<String>,
}

/// A vehicle in service without a driver today, and the licence it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeVehicle {
    pub vehicle_id: i32,
    pub required_license: String,
}

impl FreeDriver {
    fn can_drive(&self, vehicle: &FreeVehicle) -> bool {
        self.licenses.contains(&vehicle.required_license)
    }
}

/// The `(vehicle_id, driver_id)` pairs for the day.
///
/// Greedy, but in the order that keeps scarce drivers for the vehicles that
/// need them: the vehicle that the fewest free drivers can drive goes first,
/// and it takes the driver with the fewest licences, so a driver who also holds
/// a C stays free for a truck. Ties go to the lowest id, so the same input
/// always gives the same pairs.
pub fn pair(drivers: &[FreeDriver], vehicles: &[FreeVehicle]) -> Vec<(i32, i32)> {
    let mut order: Vec<&FreeVehicle> = vehicles.iter().collect();
    order.sort_by_key(|vehicle| {
        let able = drivers.iter().filter(|d| d.can_drive(vehicle)).count();
        (able, vehicle.vehicle_id)
    });

    let mut taken = HashSet::new();
    let mut pairs = Vec::new();
    for vehicle in order {
        let driver = drivers
            .iter()
            .filter(|d| !taken.contains(&d.driver_id) && d.can_drive(vehicle))
            .min_by_key(|d| (d.licenses.len(), d.driver_id));
        if let Some(driver) = driver {
            taken.insert(driver.driver_id);
            pairs.push((vehicle.vehicle_id, driver.driver_id));
        }
    }
    pairs.sort_unstable();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver(driver_id: i32, licenses: &[&str]) -> FreeDriver {
        FreeDriver {
            driver_id,
            licenses: licenses.iter().map(|l| l.to_string()).collect(),
        }
    }

    fn vehicle(vehicle_id: i32, required_license: &str) -> FreeVehicle {
        FreeVehicle {
            vehicle_id,
            required_license: required_license.to_string(),
        }
    }

    #[test]
    fn each_driver_gets_one_vehicle_they_can_drive() {
        let pairs = pair(
            &[driver(1, &["B"]), driver(2, &["A"])],
            &[vehicle(10, "B"), vehicle(11, "B"), vehicle(12, "A")],
        );
        assert_eq!(pairs, vec![(10, 1), (12, 2)]);
    }

    #[test]
    fn the_only_c_driver_is_kept_for_the_truck() {
        // The van has the lower id, but driver 1 is the only one for the truck.
        let pairs = pair(
            &[driver(1, &["B", "C"]), driver(2, &["B"])],
            &[vehicle(10, "B"), vehicle(20, "C")],
        );
        assert_eq!(pairs, vec![(10, 2), (20, 1)]);
    }

    #[test]
    fn a_driver_without_the_licence_gets_nothing() {
        assert!(pair(&[driver(1, &["A"])], &[vehicle(10, "C")]).is_empty());
        assert!(pair(&[driver(1, &[])], &[vehicle(10, "B")]).is_empty());
    }

    #[test]
    fn more_drivers_than_vehicles_leaves_the_highest_ids_free() {
        let pairs = pair(&[driver(3, &["B"]), driver(1, &["B"])], &[vehicle(10, "B")]);
        assert_eq!(pairs, vec![(10, 1)]);
    }

    #[test]
    fn nothing_free_means_no_pairs() {
        assert!(pair(&[], &[vehicle(10, "B")]).is_empty());
        assert!(pair(&[driver(1, &["B"])], &[]).is_empty());
    }
}
