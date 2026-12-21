//! Proof of delivery (APP-03): the receiver shows a DNI or NIE and signs on
//! the screen, whether a driver hands the parcel over or a pickup point does
//! (PO, December 21, 2026). The handover is recorded in `delivery` and the
//! API draws a delivery note with the signature, kept in Documents.

use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::{Tx, database_error};
use crate::{
    AppState, audit,
    documents::billing::{self, PendingDeliveryNote, Received, SignedDelivery},
    error::AppError,
    pdf::Jpeg,
    tables::sql,
};

/// What the signature box of the app sends.
const SIGNATURE_PREFIX: &str = "data:image/jpeg;base64,";
/// A signature of 600 x 240 pixels is about 15 KB.
const MAX_SIGNATURE_BYTES: usize = 200 * 1024;
const ID_LETTERS: &[u8; 23] = b"TRWAGMYFPDXBNJZSQVHLCKE";

/// The receiver's ID and signature, as the app sends them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    /// DNI or NIE, such as `12345678Z` or `X1234567L`.
    pub(super) id_number: String,
    /// `data:image/jpeg;base64,...`
    pub(super) signature: String,
}

/// A receipt whose ID and signature passed the checks.
pub(super) struct CheckedReceipt {
    id_number: String,
    signature: Jpeg,
}

impl Receipt {
    pub(super) fn check(&self) -> Result<CheckedReceipt, AppError> {
        let id_number: String = self
            .id_number
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect::<String>()
            .to_uppercase();
        if !valid_id_number(&id_number) {
            return Err(AppError::Unprocessable {
                code: "INVALID_ID_NUMBER",
                message: "The DNI or NIE is not valid".into(),
            });
        }
        let signature = self
            .signature
            .strip_prefix(SIGNATURE_PREFIX)
            .filter(|data| data.len() <= MAX_SIGNATURE_BYTES * 4 / 3 + 4)
            .and_then(|data| STANDARD.decode(data).ok())
            .and_then(Jpeg::parse)
            .ok_or_else(|| AppError::InvalidRequest("Invalid signature".into()))?;
        Ok(CheckedReceipt {
            id_number,
            signature,
        })
    }
}

/// A DNI (eight digits) or NIE (X, Y or Z and seven digits) with the right
/// control letter, the same rule as the `id_number_valid` column.
pub(super) fn valid_id_number(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 9 || !bytes[1..8].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let first = match bytes[0] {
        b'X' => b'0',
        b'Y' => b'1',
        b'Z' => b'2',
        digit if digit.is_ascii_digit() => digit,
        _ => return false,
    };
    let number = std::iter::once(first)
        .chain(bytes[1..8].iter().copied())
        .fold(0_u32, |number, digit| number * 10 + u32::from(digit - b'0'));
    ID_LETTERS[(number % 23) as usize] == bytes[8]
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
            // `2026-12-21T07:51:00+01:00` → `21/12/2026 07:51`.
            at: format!(
                "{}/{}/{} {}",
                &now[8..10],
                &now[5..7],
                &now[0..4],
                &now[11..16]
            ),
        },
    };
    billing::write_signed_delivery_note(tx, user, delivery, signature_key)
        .await
        .map(Some)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::tests::tiny_jpeg;

    fn receipt(id_number: &str, signature: String) -> Receipt {
        Receipt {
            id_number: id_number.into(),
            signature,
        }
    }

    fn signature() -> String {
        format!("{SIGNATURE_PREFIX}{}", STANDARD.encode(tiny_jpeg(600, 240)))
    }

    #[test]
    fn checks_the_letter_of_a_dni_or_nie() {
        for id in [
            "12345678Z",
            "00000000T",
            "X1234567L",
            "Y1234567X",
            "Z1234567R",
        ] {
            assert!(valid_id_number(id), "{id}");
        }
        for id in [
            "12345678A",
            "1234567Z",
            "123456789",
            "W1234567L",
            "X123456AL",
            "",
        ] {
            assert!(!valid_id_number(id), "{id}");
        }
    }

    #[test]
    fn accepts_an_id_typed_with_spaces_or_in_lower_case() {
        let checked = receipt(" 12345678-z ", signature()).check().ok().unwrap();
        assert_eq!(checked.id_number, "12345678Z");
        assert_eq!(checked.signature.width, 600);
    }

    #[test]
    fn rejects_a_wrong_id_or_signature() {
        assert!(matches!(
            receipt("12345678A", signature()).check(),
            Err(AppError::Unprocessable {
                code: "INVALID_ID_NUMBER",
                ..
            })
        ));
        let png = format!("data:image/png;base64,{}", STANDARD.encode(b"\x89PNG"));
        let not_jpeg = format!("{SIGNATURE_PREFIX}{}", STANDARD.encode(b"hello"));
        let huge = format!("{SIGNATURE_PREFIX}{}", "A".repeat(400 * 1024));
        for bad in [
            String::new(),
            png,
            not_jpeg,
            huge,
            format!("{SIGNATURE_PREFIX}!!"),
        ] {
            assert!(matches!(
                receipt("12345678Z", bad).check(),
                Err(AppError::InvalidRequest(_))
            ));
        }
    }
}
