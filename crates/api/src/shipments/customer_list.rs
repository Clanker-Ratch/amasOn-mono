//! The logged-in customer's own shipments, for *My account* (issue 584).

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderName, header},
    routing::get,
};
use serde::Serialize;

use super::{ShipmentStatus, database_error, prepaid::AWAITING_DROP_OFF, wire_time};
use crate::{AppState, auth::CustomerAccess, error::AppError, tables::sql};

/// The latest ones only: the page has no pagination.
const LIMIT: i64 = 100;

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/account/shipments", get(list))
}

#[derive(Serialize)]
struct CustomerShipment {
    tracking_code: String,
    status: String,
    created_at: String,
    recipient_name: String,
    recipient_city: String,
    /// Whether it was prepaid in "Send a parcel", so it has a receipt.
    prepaid: bool,
}

type Row = (String, String, String, String, String, bool, bool);

async fn list(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<([(HeaderName, &'static str); 1], Json<Vec<CustomerShipment>>), AppError> {
    // `prepaid` is the condition of the receipt: a way in and a payment.
    let rows: Vec<Row> = sqlx::query_as(&sql(
        "SELECT s.tracking_code,CAST(s.status AS CHAR),CAST(s.created_at AS CHAR),s.recipient_name,s.recipient_city,
                ((s.collect_at_sender=1 OR s.drop_off_pickup_point_id IS NOT NULL) AND EXISTS (
                    SELECT 1 FROM {prefix}payment p WHERE p.shipment_id=s.id AND p.active_key=1)),
                s.drop_off_pickup_point_id IS NOT NULL
         FROM {prefix}v_shipment s
         WHERE s.customer_id=? AND s.status IS NOT NULL
         ORDER BY s.id DESC LIMIT ?",
    ))
    .bind(customer.customer_id)
    .bind(LIMIT)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    let shipments = rows
        .into_iter()
        .map(
            |(
                tracking_code,
                status,
                created_at,
                recipient_name,
                recipient_city,
                prepaid,
                drop_off,
            )| {
                let status = ShipmentStatus::from_database(status)?;
                // The same words as the receipt while the point waits for the parcel.
                let shown = if prepaid && drop_off && status == ShipmentStatus::Paid {
                    AWAITING_DROP_OFF
                } else {
                    status.value()
                };
                Ok(CustomerShipment {
                    tracking_code,
                    status: shown.to_owned(),
                    created_at: wire_time(&created_at)?,
                    recipient_name,
                    recipient_city,
                    prepaid,
                })
            },
        )
        .collect::<Result<_, AppError>>()?;
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(shipments),
    ))
}
