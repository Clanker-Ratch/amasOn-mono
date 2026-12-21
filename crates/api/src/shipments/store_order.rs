//! The shipment of a store order (PUB-07): "each order creates a shipment
//! through the API" (specification, *How the blocks connect*). The order is
//! sent from the warehouse to the customer's address, and it waits in
//! `registered` until its payment arrives, like a prepaid shipment.
//!
//! Products have a weight but no size, so the rate is the cheapest parcel
//! rate whose weight limit takes the whole order, and the size stays empty.

use domain::events::{DomainEvent, OrderFulfilment};
use serde::Serialize;
use serde_json::json;

use super::{
    NewShipment, RATE_COLUMNS, Rate, RateRow, ShipmentType, Tx, current_user, database_error,
    insert,
};
use crate::{audit, error::AppError, tables::sql};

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
    let (input, rate) = quote(tx, customer_id, order_id).await?;
    let user = current_user(tx, user_id).await?;
    let (id, tracking_code) = insert(tx, user.id, &input, &rate, None).await?;
    sqlx::query(&sql("UPDATE {prefix}shipment SET order_id=? WHERE id=?"))
        .bind(order_id)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
         VALUES (?,1,'registered',?,UTC_TIMESTAMP())",
    ))
    .bind(id)
    .bind(user.id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    audit::record(
        tx,
        user.id,
        "create",
        "shipment",
        id,
        None,
        Some(
            json!({"tracking_code":tracking_code,"customer_id":customer_id,"order_id":order_id,
               "rate_id":rate.id,"status":"registered","amount_cents":rate.price_cents}),
        ),
    )
    .await?;
    Ok(OrderShipment {
        id,
        tracking_code,
        amount_cents: rate.price_cents,
    })
}

pub(crate) async fn fulfilment_quote(
    tx: &mut Tx<'_>,
    customer_id: i32,
    order_id: i32,
    order_total: i64,
) -> Result<OrderFulfilment, AppError> {
    let (input, rate) = quote(tx, customer_id, order_id).await?;
    let total_cents = i32::try_from(order_total + with_vat(rate.price_cents))
        .ok()
        .filter(|total| *total > 0)
        .ok_or(AppError::Conflict {
            code: "ORDER_NOT_PAYABLE",
            message: "The order has no payable total",
        })?;
    Ok(OrderFulfilment {
        customer_id,
        sender_name: input.sender_name.trim().to_owned(),
        sender_address: input.sender_address.trim().to_owned(),
        recipient_name: input.recipient_name.trim().to_owned(),
        recipient_email: input.recipient_email,
        recipient_phone: input.recipient_phone,
        recipient_address: input.recipient_address.trim().to_owned(),
        recipient_postal_code: input.recipient_postal_code,
        recipient_city: input.recipient_city.trim().to_owned(),
        weight_grams: input.weight_grams,
        rate_id: rate.id,
        shipping_cents: rate.price_cents,
        total_cents,
    })
}

async fn quote(
    tx: &mut Tx<'_>,
    customer_id: i32,
    order_id: i32,
) -> Result<(NewShipment, Rate), AppError> {
    let (name, email, phone, address, postal_code, city): CustomerRow = sqlx::query_as(&sql(
        "SELECT name,email,phone,address,postal_code,city FROM {prefix}customer WHERE id=?",
    ))
    .bind(customer_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Customer"))?;
    let (sender_name, sender_address) = warehouse(tx).await?;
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
        recipient_address: address.unwrap_or_default(),
        recipient_postal_code: postal_code.unwrap_or_default(),
        recipient_city: city.unwrap_or_default(),
    };
    input
        .validate_addresses()
        .map_err(|_| AppError::Unprocessable {
            code: "ADDRESS_REQUIRED",
            message: "Complete your address, postal code and city in your account first".into(),
        })?;
    let rate = parcel_rate(tx, weight_grams).await?;
    Ok((input, rate))
}

pub(crate) fn registered_event(shipment: &OrderShipment) -> DomainEvent {
    DomainEvent::ShipmentRegistered {
        order_id: None,
        shipment_id: shipment.id as u64,
        tracking_code: shipment.tracking_code.clone(),
    }
}

/// The store ships from the first active warehouse.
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
    sqlx::query_as::<_, RateRow>(&sql(&format!(
        "SELECT {RATE_COLUMNS} FROM {{prefix}}rate WHERE active=1 AND type='parcel'
         ORDER BY price_cents,id"
    )))
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?
    .into_iter()
    .map(Rate::from)
    .find(|rate| rate.fits(weight_grams, [0; 3]))
    .ok_or(AppError::Unprocessable {
        code: "NO_APPLICABLE_RATE",
        message: "No active rate takes an order of this weight".into(),
    })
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
