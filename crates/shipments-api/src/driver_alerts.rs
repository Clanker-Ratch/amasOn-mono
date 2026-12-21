//! Urgent alerts to the driver app (APP-04): a parcel on the driver's route
//! for today was cancelled while out for delivery.

use domain::events::{DomainEvent, EventEnvelope};
use domain::time::madrid_date;
use domain::tracking::{CancelledShipment, DriverAlert};
use sqlx::MySqlPool;

use domain::tables::sql;

/// The alert this driver must get for `envelope`, if any. Only a shipment
/// cancelled during delivery that is on one of the driver's open routes of
/// today concerns them; every other driver ignores it.
pub async fn alert_for(
    database: &MySqlPool,
    driver_user_id: i32,
    envelope: &EventEnvelope,
) -> Result<Option<DriverAlert>, sqlx::Error> {
    let DomainEvent::ShipmentCancelled {
        shipment_id,
        during_delivery: true,
    } = envelope.event
    else {
        return Ok(None);
    };
    // A stop moved to another route belongs to the driver of that route.
    let row: Option<(Option<String>,)> = sqlx::query_as(&sql("SELECT shipment.qr_code
         FROM {prefix}route_stop stop
         JOIN {prefix}route route ON route.id=stop.route_id
         JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
         JOIN {prefix}driver driver ON driver.id=assignment.driver_id
         JOIN {prefix}v_shipment shipment ON shipment.id=stop.shipment_id
         WHERE stop.shipment_id=? AND driver.user_id=? AND assignment.assignment_date=?
           AND assignment.status<>'cancelled' AND route.status IN ('confirmed','in_progress')
           AND stop.status<>'reassigned'
         LIMIT 1"))
    .bind(shipment_id)
    .bind(driver_user_id)
    .bind(madrid_date(&envelope.occurred_at).to_string())
    .fetch_optional(database)
    .await?;
    Ok(row.map(|(qr_code,)| {
        DriverAlert::ShipmentCancelled(CancelledShipment {
            shipment_id,
            qr_code,
        })
    }))
}
