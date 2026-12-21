//! A shipment's printable HTML label is produced from its own shipment record.

use axum::{
    extract::{Path, State, rejection::PathRejection},
    http::{HeaderMap, header},
    response::Html,
};
use domain::tables::sql;
use qrcode::{QrCode, render::svg};
use sqlx::MySqlPool;

use super::access::{AccessError, AccessState};

pub enum LabelError {
    Database,
    QrCode,
}

type LabelRow = (String, String, String, String, String, String);

pub async fn render(database: &MySqlPool, id: i32) -> Result<Option<String>, LabelError> {
    let row: Option<LabelRow> = sqlx::query_as(&sql(
        "SELECT tracking_code,qr_code,recipient_name,recipient_address,recipient_postal_code,recipient_city
         FROM {prefix}shipment WHERE id=?",
    ))
    .bind(id).fetch_optional(database).await.map_err(|_| LabelError::Database)?;
    let Some((code, payload, recipient, address, postal, city)) = row else {
        return Ok(None);
    };
    let graphic = QrCode::new(payload.as_bytes())
        .map_err(|_| LabelError::QrCode)?
        .render::<svg::Color>()
        .min_dimensions(180, 180)
        .build();
    // Drop the XML declaration before embedding the graphic in HTML.
    let svg = graphic
        .find("<svg")
        .map_or(graphic.as_str(), |index| &graphic[index..]);
    Ok(Some(format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Shipment label</title>\
        <main><h1>{}</h1>{svg}<p>{}<br>{}<br>{} {}</p></main></html>",
        escape(&code),
        escape(&recipient),
        escape(&address),
        escape(&postal),
        escape(&city)
    )))
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) async fn handler(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
) -> Result<([(header::HeaderName, &'static str); 1], Html<String>), AccessError> {
    state.require_employee(&headers, "shipments.manage")?;
    let Path(id) = path.map_err(|_| AccessError::InvalidRequest("Invalid shipment ID"))?;
    let body = render(&state.database, id)
        .await
        .map_err(|_| AccessError::Internal)?
        .ok_or(AccessError::NotFound("Shipment"))?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Html(body)))
}
