//! Manual orders keep their configured origin. Marketplace orders create one
//! parcel per seller, collected from that seller's address after payment.

use domain::events::{DomainEvent, EventEnvelope};
use serde::Serialize;
use serde_json::json;

use super::{
    NewShipment, RATE_COLUMNS, Rate, RateRow, ShipmentStatus, ShipmentType, Tx, current_user,
    database_error, insert,
    status::{StatusUpdate, move_to},
};
use crate::{audit, error::AppError, events::EventBus, tables::sql};

/// Shipping is charged with the general VAT rate, 21%, in hundredths of a
/// percent (PO, December 18, 2026). The rate's price is without VAT.
pub(crate) const SHIPPING_VAT_HUNDREDTHS: u32 = 2100;

/// The shipping price with its VAT, rounded half up to the cent.
pub(crate) fn with_vat(amount_cents: i32) -> i64 {
    let amount = i64::from(amount_cents);
    amount + (amount * i64::from(SHIPPING_VAT_HUNDREDTHS) + 5_000) / 10_000
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub(crate) struct OrderShipment {
    #[serde(skip)]
    pub id: i32,
    pub tracking_code: String,
    pub point_number: Option<i64>,
    /// The shipping price without VAT: the rate's price.
    pub amount_cents: i32,
}

type CustomerRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Registers the shipment of an order whose lines are already inserted, in
/// the caller's transaction. `user_id` is the customer's account.
pub(crate) async fn register(
    tx: &mut Tx<'_>,
    user_id: i32,
    customer_id: i32,
    order_id: i32,
) -> Result<OrderShipment, AppError> {
    let (name, email, phone, address, postal_code, city): CustomerRow = sqlx::query_as(&sql(
        "SELECT name,email,phone,address,postal_code,city FROM {prefix}customer WHERE id=?",
    ))
    .bind(customer_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Customer"))?;
    let (origin_id, destination_id): (Option<i32>, Option<i32>) = sqlx::query_as(&sql(
        "SELECT origin_pickup_point_id,destination_pickup_point_id FROM {prefix}customer_order WHERE id=?",
    )).bind(order_id).fetch_one(&mut **tx).await.map_err(database_error)?;
    let (sender_name, sender_address) = if let Some(id) = origin_id {
        let (name, address, postal_code, city) = pickup_point(tx, id).await?;
        (name, sender_address(&address, &postal_code, &city))
    } else {
        warehouse(tx).await?
    };
    let (recipient_address, recipient_postal_code, recipient_city) =
        if let Some(id) = destination_id {
            let (_, address, postal_code, city) = pickup_point(tx, id).await?;
            (address, postal_code, city)
        } else {
            (
                address.unwrap_or_default(),
                postal_code.unwrap_or_default(),
                city.unwrap_or_default(),
            )
        };
    let weight_grams = order_weight(tx, order_id).await?;
    let input = NewShipment {
        kind: ShipmentType::Parcel,
        weight_grams,
        // Unknown: `insert` stores 0 as NULL.
        length_cm: 0,
        width_cm: 0,
        height_cm: 0,
        customer_id,
        sender_name,
        sender_address,
        recipient_name: name,
        recipient_phone: phone.filter(|value| !value.trim().is_empty()),
        recipient_email: email.filter(|value| !value.trim().is_empty()),
        recipient_address,
        recipient_postal_code,
        recipient_city,
        collect_at_sender: false,
        drop_off_point_id: None,
        delivery_point_id: None,
        sender_postal_code: None,
        sender_city: None,
    };
    input
        .validate_addresses()
        .map_err(|_| AppError::Unprocessable {
            code: "ADDRESS_REQUIRED",
            message: "Complete your address, postal code and city in your account first".into(),
        })?;
    let rate = parcel_rate(tx, weight_grams).await?;
    let user = current_user(tx, user_id).await?;
    record_order_shipment(tx, user.id, order_id, &input, &rate, destination_id).await
}

/// A seller's products are packed together. Stack products along their
/// height, keeping the largest length and width. Missing legacy dimensions
/// contribute zero, so a side with no known measurement stays unknown.
type SellerParcel = (
    i32,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
    i64,
);

pub(crate) async fn register_sellers(
    tx: &mut Tx<'_>,
    user_id: i32,
    customer_id: i32,
    order_id: i32,
) -> Result<Vec<OrderShipment>, AppError> {
    let (name, email, phone, address, postal_code, city): CustomerRow = sqlx::query_as(&sql(
        "SELECT name,email,phone,address,postal_code,city FROM {prefix}customer WHERE id=?",
    ))
    .bind(customer_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Customer"))?;
    let parcels: Vec<SellerParcel> = sqlx::query_as(&sql(
        "SELECT c.id, COALESCE(NULLIF(TRIM(c.trade_name),''),c.legal_name), c.address,c.postal_code,c.city,
                CAST(SUM(l.quantity*COALESCE(p.weight_g,0)) AS SIGNED),
                CAST(COALESCE(MAX(p.length_cm),0) AS SIGNED),
                CAST(COALESCE(MAX(p.width_cm),0) AS SIGNED),
                CAST(SUM(l.quantity*COALESCE(p.height_cm,0)) AS SIGNED)
         FROM {prefix}order_line l JOIN {prefix}product p ON p.id=l.product_id
         JOIN {prefix}collaborator c ON c.id=p.collaborator_id
         WHERE l.order_id=? GROUP BY c.id,c.trade_name,c.legal_name,c.address,c.postal_code,c.city ORDER BY c.id",
    )).bind(order_id).fetch_all(&mut **tx).await.map_err(database_error)?;
    let user = current_user(tx, user_id).await?;
    let mut shipments = Vec::with_capacity(parcels.len());
    for (seller_id, sender_name, street, postcode, sender_city, grams, length, width, height) in
        parcels
    {
        let (street, postcode, sender_city) = match (street, postcode, sender_city) {
            (Some(street), Some(postcode), Some(city))
                if !street.trim().is_empty()
                    && postcode.len() == 5
                    && postcode.bytes().all(|byte| byte.is_ascii_digit())
                    && !city.trim().is_empty() =>
            {
                (street, postcode, city)
            }
            _ => {
                return Err(AppError::Unprocessable {
                    code: "SELLER_ADDRESS_REQUIRED",
                    message: format!("Seller {seller_id} needs a complete collection address"),
                });
            }
        };
        let weight_grams = i32::try_from(grams.max(1)).map_err(|_| no_rate())?;
        let dimensions = [length, width, height].map(i16::try_from);
        let [Ok(length_cm), Ok(width_cm), Ok(height_cm)] = dimensions else {
            return Err(no_rate());
        };
        let input = NewShipment {
            kind: ShipmentType::Parcel,
            weight_grams,
            length_cm,
            width_cm,
            height_cm,
            customer_id,
            sender_name,
            sender_address: street,
            recipient_name: name.clone(),
            recipient_email: email.clone().filter(|value| !value.trim().is_empty()),
            recipient_phone: phone.clone().filter(|value| !value.trim().is_empty()),
            recipient_address: address.clone().unwrap_or_default(),
            recipient_postal_code: postal_code.clone().unwrap_or_default(),
            recipient_city: city.clone().unwrap_or_default(),
            collect_at_sender: true,
            drop_off_point_id: None,
            delivery_point_id: None,
            sender_postal_code: Some(postcode),
            sender_city: Some(sender_city),
        };
        input
            .validate_addresses()
            .map_err(|_| AppError::Unprocessable {
                code: "ADDRESS_REQUIRED",
                message: "Complete the sender and recipient address before checkout".into(),
            })?;
        let rate = parcel_rate_for_size(tx, weight_grams, [length_cm, width_cm, height_cm]).await?;
        shipments.push(record_order_shipment(tx, user.id, order_id, &input, &rate, None).await?);
    }
    Ok(shipments)
}

async fn record_order_shipment(
    tx: &mut Tx<'_>,
    actor: i32,
    order_id: i32,
    input: &NewShipment,
    rate: &Rate,
    destination_id: Option<i32>,
) -> Result<OrderShipment, AppError> {
    let (id, tracking_code) = insert(tx, actor, input, rate, None).await?;
    sqlx::query(&sql("UPDATE {prefix}shipment SET order_id=? WHERE id=?"))
        .bind(order_id)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    let point_number = match destination_id {
        Some(point) => Some(super::assign_pickup_point(tx, id, point).await?),
        None => None,
    };
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
         VALUES (?,1,'registered',?,UTC_TIMESTAMP())",
    ))
    .bind(id)
    .bind(actor)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    audit::record(
        tx,
        actor,
        "create",
        "shipment",
        id,
        None,
        Some(
            json!({"tracking_code":tracking_code,"customer_id":input.customer_id,"order_id":order_id,
               "rate_id":rate.id,"status":"registered","amount_cents":rate.price_cents,
               "pickup_point_id":destination_id,"point_number":point_number,
               "collect_at_sender":input.collect_at_sender,"sender_postal_code":input.sender_postal_code,
               "sender_city":input.sender_city}),
        ),
    )
    .await?;
    Ok(OrderShipment {
        id,
        tracking_code,
        point_number,
        amount_cents: rate.price_cents,
    })
}

/// A registered order can still be edited, including an already-created cart
/// shipment. Apply changed endpoints before the parcel leaves the warehouse.
pub(crate) async fn change_points(
    tx: &mut Tx<'_>,
    actor: i32,
    order_id: i32,
    customer_id: i32,
    old: (Option<i32>, Option<i32>),
    new: (Option<i32>, Option<i32>),
) -> Result<(), AppError> {
    let rows: Vec<(i32, Option<String>, bool)> = sqlx::query_as(&sql(
        "SELECT id,CAST(status AS CHAR),sender_postal_code IS NOT NULL AND sender_city IS NOT NULL
         FROM {prefix}v_shipment WHERE order_id=? AND original_shipment_id IS NULL ORDER BY id FOR UPDATE",
    )).bind(order_id).fetch_all(&mut **tx).await.map_err(database_error)?;
    if rows
        .iter()
        .any(|(_, status, _)| status.as_deref() != Some("registered"))
    {
        return Err(AppError::Conflict {
            code: "ORDER_SHIPMENT_STARTED",
            message: "Pickup points cannot change after an order's shipment has started",
        });
    }
    let sender = if old.0 != new.0 && rows.iter().any(|(_, _, seller)| !seller) {
        Some(if let Some(id) = new.0 {
            let (name, address, postal, city) = pickup_point(tx, id).await?;
            (name, sender_address(&address, &postal, &city))
        } else {
            warehouse(tx).await?
        })
    } else {
        None
    };
    let recipient = if old.1 != new.1 {
        Some(if let Some(id) = new.1 {
            let (_, address, postal, city) = pickup_point(tx, id).await?;
            (address, postal, city)
        } else {
            let (address, postal, city): (Option<String>, Option<String>, Option<String>) =
                sqlx::query_as(&sql(
                    "SELECT address,postal_code,city FROM {prefix}customer WHERE id=?",
                ))
                .bind(customer_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(database_error)?;
            match (address, postal, city) {
                (Some(address), Some(postal), Some(city))
                    if !address.trim().is_empty()
                        && postal.len() == 5
                        && !city.trim().is_empty() =>
                {
                    (address, postal, city)
                }
                _ => {
                    return Err(AppError::Unprocessable {
                        code: "ADDRESS_REQUIRED",
                        message: "The customer needs a complete address for home delivery".into(),
                    });
                }
            }
        })
    } else {
        None
    };
    for (id, _, seller) in rows {
        if seller && old.0 != new.0 {
            // A store parcel retains its seller's real address. An explicit
            // origin point means it will be dropped off instead of collected;
            // clearing the point restores the original home collection.
            sqlx::query(&sql("UPDATE {prefix}shipment SET collect_at_sender=?,drop_off_pickup_point_id=?,updated_at=UTC_TIMESTAMP() WHERE id=?"))
                .bind(new.0.is_none()).bind(new.0).bind(id).execute(&mut **tx).await.map_err(database_error)?;
        } else if let Some((name, address)) = &sender {
            sqlx::query(&sql("UPDATE {prefix}shipment SET sender_name=?,sender_address=?,updated_at=UTC_TIMESTAMP() WHERE id=?"))
                .bind(name).bind(address).bind(id).execute(&mut **tx).await.map_err(database_error)?;
        }
        if let Some((address, postal, city)) = &recipient {
            sqlx::query(&sql("UPDATE {prefix}shipment SET recipient_address=?,recipient_postal_code=?,recipient_city=?,destination_latitude=NULL,destination_longitude=NULL,pickup_point_id=NULL,point_number=NULL,updated_at=UTC_TIMESTAMP() WHERE id=?"))
                .bind(address).bind(postal).bind(city).bind(id).execute(&mut **tx).await.map_err(database_error)?;
            if let Some(point) = new.1 {
                super::assign_pickup_point(tx, id, point).await?;
            }
        }
        audit::record(
            tx,
            actor,
            "update",
            "shipment",
            id,
            Some(json!({"origin_pickup_point_id":old.0,"destination_pickup_point_id":old.1})),
            Some(json!({"origin_pickup_point_id":new.0,"destination_pickup_point_id":new.1})),
        )
        .await?;
    }
    Ok(())
}

pub(crate) fn registered_event(shipment: &OrderShipment) -> DomainEvent {
    DomainEvent::ShipmentRegistered {
        shipment_id: shipment.id as u64,
        tracking_code: shipment.tracking_code.clone(),
    }
}

/// Moves the shipment of a manual order to `paid`. The customer pays the
/// invoice later, by their billing mode, so no payment will release it.
/// The caller dispatches the events after commit.
pub(crate) async fn release_invoiced(
    tx: &mut Tx<'_>,
    events: &EventBus,
    user_id: i32,
    shipment: &OrderShipment,
) -> Result<Vec<EventEnvelope>, AppError> {
    let user = current_user(tx, user_id).await?;
    move_to(
        tx,
        events,
        &user,
        shipment.id,
        &StatusUpdate::to_with_comment(ShipmentStatus::Paid, "Billed by invoice"),
    )
    .await
}

async fn pickup_point(
    tx: &mut Tx<'_>,
    id: i32,
) -> Result<(String, String, String, String), AppError> {
    sqlx::query_as(&sql("SELECT name,address,postal_code,city FROM {prefix}pickup_point WHERE id=? AND active=1 LOCK IN SHARE MODE"))
        .bind(id).fetch_optional(&mut **tx).await.map_err(database_error)?
        .ok_or(AppError::Unprocessable {code:"ORDER_POINT_UNAVAILABLE",message:"Choose an existing active pickup point".into()})
}

/// The legacy and manual order path defaults to the first active warehouse.
async fn warehouse(tx: &mut Tx<'_>) -> Result<(String, String), AppError> {
    let (name, address, postal_code, city): (String, String, String, String) =
        sqlx::query_as(&sql(
            "SELECT name,address,postal_code,city FROM {prefix}warehouse WHERE active=1
             ORDER BY id LIMIT 1",
        ))
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::Unprocessable {
            code: "STORE_CANNOT_SHIP",
            message: "The store has no active warehouse to ship from".into(),
        })?;
    Ok((name, sender_address(&address, &postal_code, &city)))
}

/// `shipment.sender_address` holds 200 characters: the street alone when the
/// full address does not fit.
fn sender_address(address: &str, postal_code: &str, city: &str) -> String {
    let full = format!("{address}, {postal_code} {city}");
    if full.chars().count() <= 200 {
        full
    } else {
        address.to_owned()
    }
}

/// The weight of every line; a product without a weight counts as nothing,
/// and the parcel weighs at least one gram.
async fn order_weight(tx: &mut Tx<'_>, order_id: i32) -> Result<i32, AppError> {
    let grams: i64 = sqlx::query_scalar(&sql(
        "SELECT CAST(COALESCE(SUM(l.quantity*COALESCE(p.weight_g,0)),0) AS SIGNED)
         FROM {prefix}order_line l JOIN {prefix}product p ON p.id=l.product_id WHERE l.order_id=?",
    ))
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(i32::try_from(grams.max(1)).unwrap_or(i32::MAX))
}

async fn parcel_rate(tx: &mut Tx<'_>, weight_grams: i32) -> Result<Rate, AppError> {
    parcel_rate_for_size(tx, weight_grams, [0; 3]).await
}

async fn parcel_rate_for_size(
    tx: &mut Tx<'_>,
    weight_grams: i32,
    dimensions: [i16; 3],
) -> Result<Rate, AppError> {
    sqlx::query_as::<_, RateRow>(&sql(&format!(
        "SELECT {RATE_COLUMNS} FROM {{prefix}}rate WHERE active=1 AND type='parcel'
         ORDER BY price_cents,id"
    )))
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?
    .into_iter()
    .map(Rate::from)
    .find(|rate| rate.fits(weight_grams, dimensions))
    .ok_or_else(no_rate)
}

fn no_rate() -> AppError {
    AppError::Unprocessable {
        code: "NO_APPLICABLE_RATE",
        message: "No active rate takes a parcel of this weight and size".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipping_carries_vat() {
        assert_eq!(with_vat(290), 351);
        assert_eq!(with_vat(590), 714);
        assert_eq!(with_vat(0), 0);
    }

    #[test]
    fn the_sender_address_fits_the_column() {
        assert_eq!(
            sender_address("Calle Mayor 1", "29001", "Málaga"),
            "Calle Mayor 1, 29001 Málaga"
        );
        let street = "a".repeat(195);
        assert_eq!(sender_address(&street, "29001", "Málaga"), street);
    }

    #[test]
    fn a_rate_takes_an_order_by_its_weight_alone() {
        let rate = Rate {
            id: 1,
            kind: "parcel".into(),
            name: "Small".into(),
            max_weight_grams: 1000,
            max_length_cm: 25,
            max_width_cm: 15,
            max_height_cm: 10,
            price_cents: 290,
        };
        assert!(rate.fits(1000, [0; 3]));
        assert!(!rate.fits(1001, [0; 3]));
    }
}
