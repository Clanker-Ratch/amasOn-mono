//! One shipment's detail, from the service's own tables and read models.

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::HeaderMap,
};
use domain::{tables::sql, time::database_to_madrid};
use serde_json::{Value, json};
use sqlx::MySqlConnection;

use super::access::{AccessError, AccessState};

const MANAGE: &str = "shipments.manage";
/// Accounting only learns whether a shipment was delivered, to bill it.
const VIEW_DELIVERY: &str = "shipments.view_delivery";

/// The same fields as the monolith's detail. The customer name comes from
/// the directory read model, so a missing snapshot is reported, not hidden.
const FIELDS: &str = "'id',s.id,'tracking_code',s.tracking_code,
    'customer',JSON_OBJECT('id',s.customer_id,'name',c.name),'recipient_name',s.recipient_name,
    'recipient_city',s.recipient_city,'status',s.status,'created_at',s.created_at,
    'qr_code',s.qr_code,'type',r.type,'amount_cents',s.amount_cents,
    'original_shipment_id',s.original_shipment_id,
    'sender_name',s.sender_name,'sender_address',s.sender_address,'recipient_email',s.recipient_email,
    'recipient_phone',s.recipient_phone,'recipient_address',s.recipient_address,
    'recipient_postal_code',s.recipient_postal_code,'weight_grams',s.weight_g,'length_cm',s.length_cm,
    'width_cm',s.width_cm,'height_cm',s.height_cm,'rate',JSON_OBJECT('id',r.id,'type',r.type,'name',r.name,
    'max_weight_grams',r.max_weight_g,'max_length_cm',COALESCE(r.max_length_cm,32767),
    'max_width_cm',COALESCE(r.max_width_cm,32767),'max_height_cm',COALESCE(r.max_height_cm,32767),
    'price_cents',r.price_cents)";

type HistoryRow = (
    String,
    String,
    Option<i32>,
    Option<String>,
    Option<String>,
    Option<f64>,
    Option<f64>,
);
type PickupPointRow = (i32, String, String, String, String);
type PaymentRow = (String, String, Option<String>);

pub(super) async fn get_one(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Value>, AccessError> {
    let (_, permissions) = state.employee(&headers)?;
    let Path(id) = path.map_err(|_| AccessError::InvalidRequest("Invalid shipment ID"))?;
    let allows = |permission| permissions.iter().any(|code| code == permission);
    let mut connection = state
        .database
        .acquire()
        .await
        .map_err(|_| AccessError::Internal)?;
    if allows(MANAGE) {
        details(&mut connection, id).await.map(Json)
    } else if allows(VIEW_DELIVERY) {
        let delivered: bool = sqlx::query_scalar(&sql(
            "SELECT COALESCE(status='delivered',0) FROM {prefix}v_shipment WHERE id=?",
        ))
        .bind(id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|_| AccessError::Internal)?
        .ok_or(AccessError::NotFound("Shipment"))?;
        Ok(Json(json!({"id":id,"delivered":delivered})))
    } else {
        Err(AccessError::Forbidden)
    }
}

pub(super) async fn details(
    connection: &mut MySqlConnection,
    id: i32,
) -> Result<Value, AccessError> {
    let (row, customer_known): (String, bool) = sqlx::query_as(&sql(&format!(
        "SELECT CAST(JSON_OBJECT({FIELDS}) AS CHAR),c.customer_id IS NOT NULL FROM {{prefix}}v_shipment s
         LEFT JOIN {{prefix}}shipment_customer c ON c.customer_id=s.customer_id
         JOIN {{prefix}}rate r ON r.id=s.rate_id WHERE s.id=? AND s.status IS NOT NULL"
    )))
    .bind(id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    if !customer_known {
        return Err(AccessError::DirectoryUnavailable);
    }
    let mut detail: Value = serde_json::from_str(&row).map_err(|_| AccessError::Internal)?;
    let created_at = detail["created_at"].as_str().ok_or(AccessError::Internal)?;
    detail["created_at"] = json!(wire_time(created_at)?);

    let rows: Vec<HistoryRow> = sqlx::query_as(&sql(
        "SELECT CAST(h.status AS CHAR),CAST(h.changed_at AS CHAR),h.user_id,u.email,h.comment,
                CAST(h.latitude AS DOUBLE),CAST(h.longitude AS DOUBLE)
         FROM {prefix}shipment_status_history h LEFT JOIN {prefix}shipment_user u ON u.user_id=h.user_id
         WHERE h.shipment_id=? ORDER BY h.sequence",
    ))
    .bind(id)
    .fetch_all(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    let history = rows
        .into_iter()
        .map(|(status, at, user_id, email, comment, lat, lon)| {
            if user_id.is_some() && email.is_none() {
                return Err(AccessError::DirectoryUnavailable);
            }
            let location = lat
                .zip(lon)
                .map(|(latitude, longitude)| format!("{latitude:.6}, {longitude:.6}"));
            Ok(json!({
                "status":status,"changed_at":wire_time(&at)?,"changed_by":email,
                "comment":comment,"location":location
            }))
        })
        .collect::<Result<Vec<_>, _>>()?;
    detail["history"] = Value::Array(history);

    let point: Option<PickupPointRow> = sqlx::query_as(&sql(
        "SELECT p.id,p.name,p.address,p.postal_code,p.city FROM {prefix}shipment s
         JOIN {prefix}pickup_point p ON p.id=s.pickup_point_id WHERE s.id=?",
    ))
    .bind(id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    detail["pickup_point"] = match point {
        Some((point_id, name, address, postal_code, city)) => {
            json!({"id":point_id,"name":name,"address":address,"postal_code":postal_code,"city":city})
        }
        None => Value::Null,
    };

    let payment: Option<PaymentRow> = sqlx::query_as(&sql(
        "SELECT status,method,CAST(paid_at AS CHAR) FROM {prefix}shipment_payment WHERE shipment_id=?",
    ))
    .bind(id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    detail["payment"] = match payment {
        Some((status, method, paid_at)) => {
            let paid_at = paid_at.as_deref().map(wire_time).transpose()?;
            json!({"status":status,"method":method,"paid_at":paid_at})
        }
        None => Value::Null,
    };
    Ok(detail)
}

fn wire_time(value: &str) -> Result<String, AccessError> {
    database_to_madrid(value).map_err(|_| AccessError::Internal)
}
