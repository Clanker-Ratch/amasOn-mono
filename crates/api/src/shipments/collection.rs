//! Home collections: which vehicle goes for each paid parcel that waits at its
//! sender's address. It follows the same rules as the warehouse assignment
//! (capacity first, then the closest stops), so route proposal only has to add
//! the stops.

use std::collections::HashMap;

use chrono::NaiveDate;
use domain::{
    assignment::{Parcel, rank},
    geo::Point,
};
use sqlx::MySqlConnection;

use super::{database_error, warehouse::eligible_vehicles};
use crate::{error::AppError, tables::sql};

/// A parcel to collect and where it is.
pub(crate) struct Collection {
    pub(crate) shipment_id: i32,
    /// `None` until the sender's address has been geocoded.
    pub(crate) location: Option<Point>,
}

type Row = (
    i32,
    i32,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    Option<f64>,
    Option<f64>,
);

/// Shares the parcels waiting to be collected among `vehicles`, the ones whose
/// route of the day can still change. A parcel no vehicle can take is left for
/// the next proposal.
pub(crate) async fn share_collections(
    connection: &mut MySqlConnection,
    date: NaiveDate,
    vehicles: &[i32],
) -> Result<HashMap<i32, Vec<Collection>>, AppError> {
    // A done stop means the parcel is already on board or in the warehouse,
    // although it stays `paid` until the warehouse receives it.
    let waiting: Vec<Row> = sqlx::query_as(&sql(
        "SELECT s.id,s.weight_g,s.length_cm,s.width_cm,s.height_cm,
           CAST(s.sender_latitude AS DOUBLE),CAST(s.sender_longitude AS DOUBLE)
         FROM {prefix}v_shipment s
         WHERE s.status='paid' AND s.collect_at_sender=1 AND NOT EXISTS (
           SELECT 1 FROM {prefix}route_stop t
           WHERE t.shipment_id=s.id AND t.type='pickup' AND t.status IN ('pending','done'))
         ORDER BY s.id",
    ))
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;
    let mut shared: HashMap<i32, Vec<Collection>> = HashMap::new();
    if waiting.is_empty() {
        return Ok(shared);
    }
    // No shipment to leave out of the loads: none of these is assigned yet.
    let mut candidates: Vec<_> = eligible_vehicles(connection, date, 0)
        .await?
        .into_iter()
        .map(|eligible| eligible.candidate)
        .filter(|candidate| vehicles.contains(&candidate.vehicle_id))
        .collect();
    for (shipment_id, weight, length, width, height, lat, lon) in waiting {
        let location = lat.zip(lon).map(|(lat, lon)| Point { lat, lon });
        let side = |value: Option<i16>| value.and_then(|value| u64::try_from(value).ok());
        let parcel = Parcel {
            weight_g: weight.max(0) as u64,
            volume_cm3: side(length)
                .zip(side(width))
                .zip(side(height))
                .map(|((length, width), height)| length * width * height),
            destination: location,
        };
        let Some(vehicle_id) = rank(&parcel, &candidates).first().copied() else {
            continue;
        };
        // What it takes now counts for the next parcel.
        if let Some(chosen) = candidates.iter_mut().find(|c| c.vehicle_id == vehicle_id) {
            chosen.loaded_g += parcel.weight_g;
            chosen.loaded_volume_cm3 += parcel.volume_cm3.unwrap_or_default();
            chosen.stops.extend(location);
        }
        shared.entry(vehicle_id).or_default().push(Collection {
            shipment_id,
            location,
        });
    }
    Ok(shared)
}
