//! Proof of delivery (APP-03): the receiver shows a DNI or NIE and signs on
//! the screen, whether a driver hands the parcel over or a pickup point does
//! (PO, December 21, 2026). The handover is recorded in `delivery` and the
//! API draws a delivery note with the signature, kept in Documents.

use chrono::Utc;
use domain::events::{DomainEvent, StoredEvent};
use domain::jetstream::Broker;
pub(super) use domain::receipt::{CheckedReceipt, Receipt, ReceiptError};
use serde_json::json;
use uuid::Uuid;

use super::{Tx, database_error};
use crate::{
    AppState, audit,
    documents::billing::{self, PendingDeliveryNote, Received, SignedDelivery},
    error::AppError,
    tables::sql,
};

impl From<ReceiptError> for AppError {
    fn from(error: ReceiptError) -> Self {
        match error {
            ReceiptError::InvalidIdNumber => AppError::Unprocessable {
                code: "INVALID_ID_NUMBER",
                message: "The DNI or NIE is not valid".into(),
            },
            ReceiptError::InvalidSignature => AppError::InvalidRequest("Invalid signature".into()),
        }
    }
}

/// Who hands the parcel over.
pub(super) enum HandedBy {
    /// The driver of this route.
    Driver { route_id: i32 },
    /// The pickup point the parcel waits at.
    PickupPoint,
}

/// Records the handover and writes its signed delivery note in the caller's
/// transaction. `None` when the shipment already has its delivery, which is
/// a retry after a lost answer. The note still has to be stored with
/// [`store`], which commits.
pub(super) async fn record(
    tx: &mut Tx<'_>,
    user: i32,
    shipment_id: i32,
    by: HandedBy,
    receipt: CheckedReceipt,
) -> Result<Option<PendingDeliveryNote>, AppError> {
    let recorded: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}delivery WHERE shipment_id=?)",
    ))
    .bind(shipment_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if recorded {
        return Ok(None);
    }
    type ShipmentRow = (
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<i32>,
        Option<String>,
    );
    let (tracking_code, recipient, address, postal_code, city, order, point_id, point): ShipmentRow =
        sqlx::query_as(&sql(
            "SELECT s.tracking_code,s.recipient_name,s.recipient_address,
                    s.recipient_postal_code,s.recipient_city,o.number,p.id,p.name
             FROM {prefix}shipment s
             LEFT JOIN {prefix}customer_order o ON o.id=s.order_id
             LEFT JOIN {prefix}pickup_point p ON p.id=s.pickup_point_id
             WHERE s.id=?",
        ))
        .bind(shipment_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
    let (driver_id, pickup_point_id) = match by {
        HandedBy::Driver { route_id } => {
            let driver: i32 =
                sqlx::query_scalar(&sql("SELECT assignment.driver_id FROM {prefix}route route
                 JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
                 WHERE route.id=?"))
                .bind(route_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(database_error)?;
            (Some(driver), None)
        }
        HandedBy::PickupPoint => (
            None,
            Some(point_id.ok_or_else(|| {
                AppError::Internal("A handed-over parcel has no pickup point".into())
            })?),
        ),
    };

    // The receiver is not asked for a name (PO, December 21): the column,
    // which is required, keeps the recipient's.
    let signature_key = Uuid::new_v4();
    let result = sqlx::query(&sql("INSERT INTO {prefix}delivery
         (shipment_id,driver_id,pickup_point_id,receiver_name,receiver_id_number,signature_path)
         VALUES (?,?,?,?,?,?)"))
    .bind(shipment_id)
    .bind(driver_id)
    .bind(pickup_point_id)
    .bind(&recipient)
    .bind(&receipt.id_number)
    .bind(signature_key.to_string())
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    let delivery_id = i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Delivery id out of range".into()))?;
    audit::record(
        tx,
        user,
        "create",
        "delivery",
        delivery_id,
        None,
        Some(json!({
            "shipment_id": shipment_id,
            "driver_id": driver_id,
            "pickup_point_id": pickup_point_id,
            "receiver_id_number": receipt.id_number,
        })),
    )
    .await?;

    let now = domain::time::to_madrid_string(&Utc::now());
    let delivery = SignedDelivery {
        tracking_code,
        date: domain::time::madrid_date(&Utc::now()),
        recipient_name: recipient,
        address: format!("{address}, {postal_code} {city}"),
        order_number: order,
        pickup_point: pickup_point_id.and(point),
        received: Received {
            id_number: receipt.id_number,
            signature: receipt.signature,
            at: note_time(&now),
        },
    };
    billing::write_signed_delivery_note(tx, user, delivery, signature_key)
        .await
        .map(Some)
}

/// `2026-12-21T07:51:00+01:00` → `21/12/2026 07:51`, as the note shows it.
fn note_time(madrid: &str) -> String {
    format!(
        "{}/{}/{} {}",
        &madrid[8..10],
        &madrid[5..7],
        &madrid[0..4],
        &madrid[11..16]
    )
}

/// Writes the signed delivery note of a parcel that shipments-api handed
/// over (`delivery.signed`). A redelivered event finds the note written and
/// does nothing.
pub async fn handle_signed(state: &AppState, event: StoredEvent) -> Result<(), AppError> {
    let DomainEvent::DeliverySigned {
        user_id,
        tracking_code,
        recipient_name,
        address,
        order_id,
        pickup_point,
        id_number,
        signature,
        signed_at,
        signature_key,
        ..
    } = event.envelope.event
    else {
        return Ok(());
    };
    let checked = Receipt {
        id_number,
        signature,
    }
    .check()?;
    let key = Uuid::parse_str(&signature_key)
        .map_err(|_| AppError::InvalidRequest("Invalid signature key".into()))?;
    let date = chrono::DateTime::parse_from_rfc3339(&signed_at)
        .map_err(|_| AppError::InvalidRequest("Invalid signing time".into()))?
        .date_naive();
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let order_number: Option<String> = match order_id {
        Some(order) => {
            sqlx::query_scalar(&sql("SELECT number FROM {prefix}customer_order WHERE id=?"))
                .bind(order)
                .fetch_optional(&mut *tx)
                .await
                .map_err(database_error)?
        }
        None => None,
    };
    let delivery = SignedDelivery {
        tracking_code,
        date,
        recipient_name,
        address,
        order_number,
        pickup_point,
        received: Received {
            id_number: checked.id_number,
            signature: checked.signature,
            at: note_time(&signed_at),
        },
    };
    match billing::write_signed_delivery_note(&mut tx, user_id, delivery, key).await {
        Ok(note) => billing::store_signed_delivery_note(state, tx, note)
            .await
            .map(|_| ()),
        Err(AppError::Conflict {
            code: "DUPLICATE_NUMBER",
            ..
        }) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Consumes `delivery.signed` while management still lives in the monolith.
pub(crate) async fn consume_signed(state: AppState, broker: Broker) {
    loop {
        let outcome = broker
            .consume("management-delivery-notes", "delivery.signed", |event| {
                let state = state.clone();
                async move { handle_signed(&state, event).await.map_err(Into::into) }
            })
            .await;
        if outcome.is_err() {
            eprintln!("The signed delivery note consumer will reconnect");
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}

/// Commits, storing the files of the delivery note first when there is one.
pub(super) async fn store(
    state: &AppState,
    tx: Tx<'_>,
    note: Option<PendingDeliveryNote>,
) -> Result<(), AppError> {
    match note {
        Some(note) => billing::store_signed_delivery_note(state, tx, note)
            .await
            .map(|_| ()),
        None => tx.commit().await.map_err(database_error),
    }
}
