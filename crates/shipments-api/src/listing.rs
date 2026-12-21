//! Shipment listing from the service's own tables and customer read model.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::HeaderMap,
};
use domain::{shipment::ShipmentStatus, tables::sql, time::database_to_madrid};
use serde::Deserialize;
use serde_json::{Value, json};

use super::access::{AccessError, AccessState};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    status: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

type ShipmentRow = (
    i32,
    String,
    i32,
    Option<String>,
    String,
    String,
    String,
    String,
);

pub(super) async fn list(
    State(state): State<AccessState>,
    headers: HeaderMap,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<Vec<Value>>, AccessError> {
    state.require_employee(&headers, "shipments.manage")?;
    let Query(query) = query.map_err(|_| AccessError::InvalidRequest("Invalid shipment query"))?;
    let limit = query.limit.unwrap_or(50);
    if limit == 0 || limit > 100 {
        return Err(AccessError::InvalidRequest("Invalid shipment limit"));
    }
    let (status, awaiting_drop_off) = match query.status.as_deref() {
        None => (None, false),
        Some("awaiting_drop_off") => (Some(ShipmentStatus::Paid), true),
        Some(value) => (
            Some(
                value
                    .parse()
                    .map_err(|_| AccessError::InvalidRequest("Invalid shipment status"))?,
            ),
            false,
        ),
    };
    let status = status.map(ShipmentStatus::value);
    let rows: Vec<ShipmentRow> = sqlx::query_as(&sql(
        "SELECT s.id,s.tracking_code,s.customer_id,c.name,s.recipient_name,s.recipient_city,
                CAST(s.status AS CHAR),CAST(s.created_at AS CHAR)
         FROM {prefix}v_shipment s LEFT JOIN {prefix}shipment_customer c ON c.customer_id=s.customer_id
         WHERE s.status IS NOT NULL AND (? IS NULL OR s.status=?)
         AND (?=0 OR s.pickup_point_id IS NOT NULL)
         ORDER BY s.created_at DESC,s.id DESC LIMIT ? OFFSET ?",
    ))
    .bind(status).bind(status).bind(awaiting_drop_off).bind(u32::from(limit))
    .bind(query.offset.unwrap_or_default()).fetch_all(&state.database).await.map_err(|_| AccessError::Internal)?;
    let records = rows.into_iter().map(|(id,tracking_code,customer_id,name,recipient_name,recipient_city,status,created_at)| {
        let name = name.ok_or(AccessError::DirectoryUnavailable)?;
        let created_at = database_to_madrid(&created_at).map_err(|_|AccessError::Internal)?;
        Ok(json!({
            "id":id,"tracking_code":tracking_code,"customer":{"id":customer_id,"name":name},
            "recipient_name":recipient_name,"recipient_city":recipient_city,"status":status,"created_at":created_at
        }))
    }).collect::<Result<Vec<_>,AccessError>>()?;
    Ok(Json(records))
}
