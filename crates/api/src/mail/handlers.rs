use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use domain::mail::{Folder, Message, MessageSummary, MessageUpdate, NewMessage};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::AppError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    #[serde(default)]
    folder: Folder,
}

/// `GET /api/v1/messages?folder=inbox|sent`
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<Vec<MessageSummary>>, AppError> {
    let Query(query) = query?;
    Ok(Json(state.mail.list(&user, query.folder).await?))
}

/// `POST /api/v1/messages`
pub async fn send(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<Json<NewMessage>, JsonRejection>,
) -> Result<(StatusCode, Json<Message>), AppError> {
    let Json(body) = body?;
    let message = state.mail.send(&user, body).await?;
    Ok((StatusCode::CREATED, Json(message)))
}

/// `GET /api/v1/messages/{id}`
pub async fn get_one(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<u64>, PathRejection>,
) -> Result<Json<Message>, AppError> {
    let Path(id) = id?;
    Ok(Json(state.mail.get(&user, id).await?))
}

/// `PATCH /api/v1/messages/{id}` with `{"read": true}` or `{"read": false}`
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<u64>, PathRejection>,
    body: Result<Json<MessageUpdate>, JsonRejection>,
) -> Result<Json<Message>, AppError> {
    let Path(id) = id?;
    let Json(body) = body?;
    Ok(Json(state.mail.set_read(&user, id, body.read).await?))
}
