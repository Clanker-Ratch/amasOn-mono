//! An employee registers a shipment (ENV-01).

use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
};
use domain::{
    events::DomainEvent,
    shipment::{NewShipment, Rate, known_size},
    tables::sql,
};
use serde_json::{Value, json};
use sqlx::MySqlConnection;
use uuid::Uuid;

use super::{
    access::{AccessError, AccessState},
    detail, rates, service_events,
};

pub(super) async fn create(
    State(state): State<AccessState>,
    headers: HeaderMap,
    body: Result<Json<NewShipment>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AccessError> {
    let actor = state.require_employee(&headers, "shipments.manage")?;
    let Json(mut input) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid shipment request"))?;
    input.normalize_contacts();
    input
        .validate()
        .map_err(|_| AccessError::InvalidRequest("Invalid shipment details"))?;
    let mut tx = state
        .database
        .begin()
        .await
        .map_err(|_| AccessError::Internal)?;
    let email = actor_email(&mut tx, actor).await?;
    // The customer comes from the directory projection, not management's table.
    let active: Option<bool> = sqlx::query_scalar(&sql(
        "SELECT active FROM {prefix}shipment_customer WHERE customer_id=? FOR UPDATE",
    ))
    .bind(input.customer_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| AccessError::Internal)?;
    if active != Some(true) {
        return Err(AccessError::NotFound("Customer"));
    }
    let shipment = register(&mut tx, actor, &email, &input, None).await?;
    tx.commit().await.map_err(|_| AccessError::Internal)?;
    Ok((StatusCode::CREATED, Json(shipment)))
}

/// Registers a shipment, its first status and its events in the caller's
/// transaction, and answers with its detail.
pub(super) async fn register(
    connection: &mut MySqlConnection,
    actor: i32,
    email: &str,
    input: &NewShipment,
    original_id: Option<i32>,
) -> Result<Value, AccessError> {
    let rate = rates::available(&mut *connection, Some(input.kind.value()))
        .await
        .map_err(|_| AccessError::Internal)?
        .into_iter()
        .find(|rate| {
            rate.fits(
                input.weight_grams,
                [input.length_cm, input.width_cm, input.height_cm],
            )
        })
        .ok_or(AccessError::Unprocessable {
            code: "NO_APPLICABLE_RATE",
            message: "No active rate fits this shipment",
        })?;
    let (id, tracking_code) = insert(&mut *connection, actor, input, &rate, original_id).await?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
         VALUES (?,1,'registered',?,UTC_TIMESTAMP())",
    ))
    .bind(id)
    .bind(actor)
    .execute(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    let shipment = detail::details(&mut *connection, id).await?;
    let after = json!({
        "tracking_code":tracking_code,"customer_id":input.customer_id,"rate_id":rate.id,
        "status":"registered","amount_cents":rate.price_cents,"original_shipment_id":original_id
    });
    // Management writes the audit entry; the shipment and both events commit together.
    for event in [
        DomainEvent::UserAuditRecorded {
            user_id: actor,
            action: "create".into(),
            entity: "shipment".into(),
            entity_id: id,
            before: None,
            after: Some(after.to_string()),
        },
        DomainEvent::ShipmentRegistered {
            order_id: None,
            shipment_id: id as u64,
            tracking_code,
        },
    ] {
        let actor = matches!(event, DomainEvent::ShipmentRegistered { .. }).then_some(email);
        service_events::stage(&mut *connection, actor, event)
            .await
            .map_err(|_| AccessError::Internal)?;
    }
    Ok(shipment)
}

pub(super) async fn actor_email(
    connection: &mut MySqlConnection,
    actor: i32,
) -> Result<String, AccessError> {
    let user: Option<(String, bool)> = sqlx::query_as(&sql(
        "SELECT email,active FROM {prefix}shipment_user WHERE user_id=?",
    ))
    .bind(actor)
    .fetch_optional(connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    match user {
        None => Err(AccessError::DirectoryUnavailable),
        Some((_, false)) => Err(AccessError::Unauthenticated),
        Some((email, true)) => Ok(email),
    }
}

async fn insert(
    connection: &mut MySqlConnection,
    actor: i32,
    input: &NewShipment,
    rate: &Rate,
    original_id: Option<i32>,
) -> Result<(i32, String), AccessError> {
    for _ in 0..3 {
        let random = Uuid::new_v4().simple().to_string();
        let code = format!("AMS-{}", random[..16].to_ascii_uppercase());
        let result = sqlx::query(&sql("INSERT INTO {prefix}shipment
          (tracking_code,qr_code,customer_id,rate_id,sender_name,sender_address,recipient_name,recipient_phone,recipient_email,
           recipient_address,recipient_postal_code,recipient_city,weight_g,length_cm,width_cm,height_cm,amount_cents,
           original_shipment_id,created_by,created_at,updated_at)
           VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,UTC_TIMESTAMP(),UTC_TIMESTAMP())"))
            .bind(&code).bind(&code).bind(input.customer_id).bind(rate.id)
            .bind(input.sender_name.trim()).bind(input.sender_address.trim()).bind(input.recipient_name.trim())
            .bind(&input.recipient_phone).bind(&input.recipient_email).bind(input.recipient_address.trim())
            .bind(&input.recipient_postal_code).bind(input.recipient_city.trim()).bind(input.weight_grams)
            .bind(known_size(input.length_cm)).bind(known_size(input.width_cm)).bind(known_size(input.height_cm))
            .bind(rate.price_cents).bind(original_id).bind(actor)
            .execute(&mut *connection).await;
        match result {
            Ok(result) => {
                let id =
                    i32::try_from(result.last_insert_id()).map_err(|_| AccessError::Internal)?;
                return Ok((id, code));
            }
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|error| error.is_unique_violation()) => {}
            Err(_) => return Err(AccessError::Internal),
        }
    }
    Err(AccessError::Internal)
}
