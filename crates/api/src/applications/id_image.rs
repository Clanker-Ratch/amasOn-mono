use axum::{
    Json,
    body::Body,
    extract::{FromRequest, Multipart, Path, Request, State, rejection::PathRejection},
    http::header,
    response::Response,
};
use files_service::MAX_FILE_BYTES;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{Application, ApproveCollaborators, database_error, invalid};
use crate::{AppState, audit, auth::RequirePermission, error::AppError, tables::sql};

/// A separate UUID namespace, outside the randomly generated document keys.
/// Include the creation date so restoring a different database doesn't expose a stale image.
pub(super) fn storage_key(collaborator_id: i32, created_at: &str) -> Uuid {
    let mut hash = Sha256::new();
    hash.update(b"amason-collaborator-id-image");
    hash.update(sql("{prefix}collaborator").as_bytes());
    hash.update(collaborator_id.to_be_bytes());
    hash.update(created_at.as_bytes());
    let mut bytes: [u8; 16] = hash.finalize()[..16]
        .try_into()
        .expect("SHA256 is 32 bytes");
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

pub(super) async fn read_request(
    request: Request,
    state: &AppState,
) -> Result<(Application, Option<Vec<u8>>), AppError> {
    let multipart = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|type_| type_.to_str().ok())
        .is_some_and(|type_| {
            type_
                .to_ascii_lowercase()
                .starts_with("multipart/form-data")
        });
    if !multipart {
        let Json(application) = Json::<Application>::from_request(request, state).await?;
        return Ok((application, None));
    }
    let mut form = Multipart::from_request(request, state)
        .await
        .map_err(|_| invalid("Expected a multipart application"))?;
    let mut application = None;
    let mut image = None;
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|_| invalid("Invalid multipart application"))?
    {
        match field.name() {
            Some("application") if application.is_none() => {
                let json = field
                    .text()
                    .await
                    .map_err(|_| invalid("Invalid application field"))?;
                application = Some(
                    serde_json::from_str(&json)
                        .map_err(|_| invalid("Invalid application field"))?,
                );
            }
            Some("id_image") if image.is_none() => {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| invalid("Invalid ID image field"))?;
                if bytes.len() > MAX_FILE_BYTES {
                    return Err(AppError::TooLarge {
                        code: "ID_IMAGE_TOO_LARGE",
                        message: "The ID image must be at most 10 MiB",
                    });
                }
                image_type(&bytes)
                    .ok_or_else(|| invalid("The ID image must be JPEG, PNG or WebP"))?;
                image = Some(bytes.to_vec());
            }
            _ => {
                return Err(invalid(
                    "Expected one application field and at most one id_image field",
                ));
            }
        }
    }
    Ok((
        application.ok_or_else(|| invalid("The application field is required"))?,
        image,
    ))
}

/// Derive the safe response type from the bytes, never the submitted filename or MIME type.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) && bytes.ends_with(&[0xff, 0xd9]) && bytes.len() > 5 {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        && bytes.ends_with(b"IEND\xaeB`\x82")
        && bytes.len() >= 45
    {
        Some("image/png")
    } else if bytes.len() >= 20
        && bytes.starts_with(b"RIFF")
        && &bytes[8..12] == b"WEBP"
        && matches!(&bytes[12..16], b"VP8 " | b"VP8L" | b"VP8X")
        && u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize == bytes.len() - 8
    {
        Some("image/webp")
    } else {
        None
    }
}

pub(super) async fn view(
    State(state): State<AppState>,
    reviewer: RequirePermission<ApproveCollaborators>,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Response, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (collaborator_id, created_at): (i32, String) = sqlx::query_as(&sql(
        "SELECT c.id, CAST(c.created_at AS CHAR) FROM {prefix}logistics_application a JOIN {prefix}collaborator c ON c.id = a.collaborator_id WHERE a.id = ?",
    )).bind(id).fetch_optional(&mut *tx).await.map_err(database_error)?
        .ok_or(AppError::NotFound("Application"))?;
    let image = state
        .document_storage
        .read_private(storage_key(collaborator_id, &created_at))
        .await?;
    let mime =
        image_type(&image).ok_or_else(|| AppError::Internal("Invalid stored ID image".into()))?;
    audit::record(
        &mut tx,
        reviewer.employee.user_id,
        "read",
        "collaborator_id_image",
        id,
        None,
        None,
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::CONTENT_DISPOSITION, "inline")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "sandbox")
        .body(Body::from(image))
        .map_err(|_| AppError::Internal("Could not open the ID image".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_image_content_without_using_the_filename_or_declared_type() {
        assert_eq!(
            image_type(b"\xff\xd8\xff\xe0\0\x04\xff\xd9"),
            Some("image/jpeg")
        );
        assert_eq!(
            image_type(b"RIFF\x0c\0\0\0WEBPVP8L\0\0\0\0"),
            Some("image/webp")
        );
        assert_eq!(image_type(b"\xff\xd8\xff\xe0"), None);
        assert_eq!(image_type(b"RIFF\x0d\0\0\0WEBPVP8L\0\0\0\0"), None);
        assert_eq!(image_type(b"<svg onload='alert(1)'/>"), None);
    }
}
