use axum::Json;
use axum::body::Body;
use axum::extract::multipart::MultipartError;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, Multipart, Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use domain::mail::{Folder, Message, MessageSummary, MessageUpdate, NewMessage};
use mail_service::MailFile;
use serde::Deserialize;

use super::service::{check_attachment, check_attachments};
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

/// `POST /api/v1/messages` with the JSON message, or with `multipart/form-data`:
/// the same JSON in a `message` field and each file in a `file` field.
pub async fn send(
    State(state): State<AppState>,
    user: CurrentUser,
    request: Request,
) -> Result<(StatusCode, Json<Message>), AppError> {
    let multipart = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("multipart/")
        });
    let (body, files) = if multipart {
        let form = Multipart::from_request(request, &state)
            .await
            .map_err(|_| AppError::InvalidRequest("Expected a multipart message".into()))?;
        read_form(form).await?
    } else {
        let Json(body) = Json::<NewMessage>::from_request(request, &state).await?;
        (body, Vec::new())
    };
    let message = state.mail.send(&user, body, files).await?;
    Ok((StatusCode::CREATED, Json(message)))
}

async fn read_form(mut form: Multipart) -> Result<(NewMessage, Vec<MailFile>), AppError> {
    let mut message = None;
    let mut files = Vec::new();
    while let Some(field) = form.next_field().await.map_err(form_error)? {
        match field.name() {
            Some("message") if message.is_none() => {
                let text = field.text().await.map_err(form_error)?;
                message = Some(
                    serde_json::from_str::<NewMessage>(&text)
                        .map_err(|_| AppError::InvalidRequest("Invalid message field".into()))?,
                );
            }
            Some("file") => {
                let name = field.file_name().unwrap_or_default().to_owned();
                let declared = field.content_type().unwrap_or_default().to_owned();
                let bytes = field.bytes().await.map_err(form_error)?;
                files.push(check_attachment(&name, &declared, bytes.to_vec())?);
                check_attachments(&files)?;
            }
            _ => {
                return Err(AppError::InvalidRequest(
                    "Expected one message field and file fields".into(),
                ));
            }
        }
    }
    let message =
        message.ok_or_else(|| AppError::InvalidRequest("Expected a message field".into()))?;
    Ok((message, files))
}

/// A body over the route's limit can only be too many or too large files.
fn form_error(error: MultipartError) -> AppError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::TooLarge {
            code: "ATTACHMENTS_TOO_LARGE",
            message: "the attachments of a message must add up to at most 15 MiB",
        }
    } else {
        AppError::InvalidRequest("Invalid multipart message".into())
    }
}

/// `GET /api/v1/messages/{id}/attachments/{attachment_id}`, where the
/// attachment id is its position in the message, from 1.
pub async fn download(
    State(state): State<AppState>,
    user: CurrentUser,
    path: Result<Path<(u64, u64)>, PathRejection>,
) -> Result<Response, AppError> {
    let Path((id, attachment_id)) = path?;
    let file = state.mail.download(&user, id, attachment_id).await?;
    // Same headers as a document: the browser saves it and never renders it.
    Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, "attachment")
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(file.bytes))
        .map_err(|_| AppError::Internal("Attachment response could not be built".into()))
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

/// `DELETE /api/v1/messages/{id}`
pub async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<u64>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = id?;
    state.mail.delete(&user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
