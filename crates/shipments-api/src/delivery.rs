//! Proof of delivery (APP-03): the handover is recorded in `delivery`, and
//! management writes the signed delivery note from `delivery.signed`.

use chrono::Utc;
use domain::{
    events::DomainEvent,
    receipt::{CheckedReceipt, ReceiptError, signature_data},
    tables::sql,
};
use serde_json::json;
use sqlx::MySqlConnection;
use uuid::Uuid;

use super::{access::AccessError, service_events};

/// Who hands the parcel over.
pub(super) enum HandedBy {
    /// The driver of this route.
    Driver { route_id: i32 },
    /// The pickup point the parcel waits at.
    PickupPoint,
}

pub(super) fn receipt_error(error: ReceiptError) -> AccessError {
    match error {
        ReceiptError::InvalidIdNumber => AccessError::Unprocessable {
            code: "INVALID_ID_NUMBER",
            message: "The DNI or NIE is not valid",
        },
        ReceiptError::InvalidSignature => AccessError::InvalidRequest("Invalid signature"),
    }
}

type ShipmentRow = (
    String,
    String,
    String,
    String,
    String,
    Option<i32>,
    Option<i32>,
    Option<String>,
);

/// Records the handover in the caller's transaction and stages the events
/// that audit it and ask for its signed delivery note. Nothing happens when
/// the shipment already has its delivery: a retry after a lost answer.
pub(super) async fn record(
    connection: &mut MySqlConnection,
    user: i32,
    email: &str,
    shipment_id: i32,
    by: HandedBy,
    receipt: CheckedReceipt,
) -> Result<(), AccessError> {
    let recorded: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}delivery WHERE shipment_id=?)",
    ))
    .bind(shipment_id)
    .fetch_one(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    if recorded {
        return Ok(());
    }
    let (tracking_code, recipient, address, postal_code, city, order_id, point_id, point): ShipmentRow =
        sqlx::query_as(&sql(
            "SELECT s.tracking_code,s.recipient_name,s.recipient_address,
                    s.recipient_postal_code,s.recipient_city,s.order_id,p.id,p.name
             FROM {prefix}shipment s
             LEFT JOIN {prefix}pickup_point p ON p.id=s.pickup_point_id
             WHERE s.id=?",
        ))
        .bind(shipment_id)
        .fetch_one(&mut *connection)
        .await
        .map_err(|_| AccessError::Internal)?;
    let (driver_id, pickup_point_id) = match by {
        HandedBy::Driver { route_id } => {
            let driver: i32 =
                sqlx::query_scalar(&sql("SELECT assignment.driver_id FROM {prefix}route route
                 JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
                 WHERE route.id=?"))
                .bind(route_id)
                .fetch_one(&mut *connection)
                .await
                .map_err(|_| AccessError::Internal)?;
            (Some(driver), None)
        }
        HandedBy::PickupPoint => (None, Some(point_id.ok_or(AccessError::Internal)?)),
    };
    // The receiver is not asked for a name (PO, December 21): the column,
    // which is required, keeps the recipient's.
    let signature_key = Uuid::new_v4().to_string();
    let result = sqlx::query(&sql("INSERT INTO {prefix}delivery
         (shipment_id,driver_id,pickup_point_id,receiver_name,receiver_id_number,signature_path)
         VALUES (?,?,?,?,?,?)"))
    .bind(shipment_id)
    .bind(driver_id)
    .bind(pickup_point_id)
    .bind(&recipient)
    .bind(&receipt.id_number)
    .bind(&signature_key)
    .execute(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    let delivery_id = i32::try_from(result.last_insert_id()).map_err(|_| AccessError::Internal)?;
    let audit = DomainEvent::UserAuditRecorded {
        user_id: user,
        action: "create".into(),
        entity: "delivery".into(),
        entity_id: delivery_id,
        before: None,
        after: Some(
            json!({
                "shipment_id": shipment_id,
                "driver_id": driver_id,
                "pickup_point_id": pickup_point_id,
                "receiver_id_number": receipt.id_number,
            })
            .to_string(),
        ),
    };
    let signed = DomainEvent::DeliverySigned {
        delivery_id,
        shipment_id,
        user_id: user,
        tracking_code,
        recipient_name: recipient,
        address: format!("{address}, {postal_code} {city}"),
        order_id,
        pickup_point: pickup_point_id.and(point),
        signature: signature_data(&receipt.signature),
        id_number: receipt.id_number,
        signed_at: domain::time::to_madrid_string(&Utc::now()),
        signature_key,
    };
    for (actor, event) in [(None, audit), (Some(email), signed)] {
        service_events::stage(&mut *connection, actor, event)
            .await
            .map_err(|_| AccessError::Internal)?;
    }
    Ok(())
}
