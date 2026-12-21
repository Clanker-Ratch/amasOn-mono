//! Gives every available driver a vehicle for the day (#526). Nothing else
//! creates `vehicle_assignment` rows, and the warehouse only proposes vehicles
//! that have one, so this runs before the warehouse reads them. The pairing
//! rules live in `domain::daily_assignment`. A driver's account must be
//! active in the directory read model.

use chrono::NaiveDate;
use domain::daily_assignment::{FreeDriver, FreeVehicle, pair};
use sqlx::MySqlConnection;

use domain::tables::sql;

use super::access::AccessError;

/// Pairs the drivers and vehicles still free on `date`. Rows that already
/// exist (manual or from the demo) are left as they are.
pub(super) async fn assign_free_drivers(
    connection: &mut MySqlConnection,
    date: NaiveDate,
) -> Result<(), AccessError> {
    let day = date.format("%Y-%m-%d").to_string();
    // An active row is one that is neither cancelled nor a rescue: the same
    // rule as the table's unique keys (`active_key`).
    let drivers: Vec<(i32, Option<String>)> = sqlx::query_as(&sql(
        "SELECT d.id,GROUP_CONCAT(CAST(l.license AS CHAR))
         FROM {prefix}driver d
         JOIN {prefix}shipment_user u ON u.user_id=d.user_id
         LEFT JOIN {prefix}driver_license l ON l.driver_id=d.id
         WHERE d.available=1 AND u.active=1 AND NOT EXISTS (
           SELECT 1 FROM {prefix}vehicle_assignment a
           WHERE a.driver_id=d.id AND a.assignment_date=? AND a.status<>'cancelled' AND a.source<>'rescue')
         GROUP BY d.id",
    ))
    .bind(&day)
    .fetch_all(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    if drivers.is_empty() {
        return Ok(());
    }
    let vehicles: Vec<(i32, String)> = sqlx::query_as(&sql(
        "SELECT v.id,CAST(t.required_license AS CHAR)
         FROM {prefix}vehicle v
         JOIN {prefix}vehicle_type t ON t.type=v.type
         WHERE v.status='active' AND NOT EXISTS (
           SELECT 1 FROM {prefix}vehicle_assignment a
           WHERE a.vehicle_id=v.id AND a.assignment_date=? AND a.status<>'cancelled' AND a.source<>'rescue')",
    ))
    .bind(&day)
    .fetch_all(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;

    let drivers: Vec<FreeDriver> = drivers
        .into_iter()
        .map(|(driver_id, licenses)| FreeDriver {
            driver_id,
            licenses: licenses
                .unwrap_or_default()
                .split(',')
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
        })
        .collect();
    let vehicles: Vec<FreeVehicle> = vehicles
        .into_iter()
        .map(|(vehicle_id, required_license)| FreeVehicle {
            vehicle_id,
            required_license,
        })
        .collect();

    for (vehicle_id, driver_id) in pair(&drivers, &vehicles) {
        // Two scans at the same moment can pick the same pair, or the same
        // vehicle for two drivers: the unique keys keep one row per vehicle and
        // per driver and day, and the loser just adds nothing.
        sqlx::query(&sql(
            "INSERT INTO {prefix}vehicle_assignment (vehicle_id,driver_id,assignment_date,source,status)
             VALUES (?,?,?,'automatic','confirmed')
             ON DUPLICATE KEY UPDATE id=id",
        ))
        .bind(vehicle_id)
        .bind(driver_id)
        .bind(&day)
        .execute(&mut *connection)
        .await
        .map_err(|_| AccessError::Internal)?;
    }
    Ok(())
}
