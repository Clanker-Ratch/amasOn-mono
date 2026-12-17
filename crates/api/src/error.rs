//! The API error type and its JSON response, shared by every module.
//!
//! The body is `{"code": "...", "message": "..."}` (ADR 0004). `code` is a
//! stable identifier for clients; `message` is for people and may change.

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The request is malformed: bad JSON, an unknown field, a bad parameter.
    #[error("{0}")]
    InvalidRequest(String),
    /// No user, or one the API does not know.
    #[error("missing or unknown user")]
    Unauthenticated,
    /// The caller is authenticated but lacks permission to perform the action.
    #[error("permission denied")]
    Forbidden,
    /// The resource does not exist or the caller may not see it. Both give
    /// the same answer so a caller cannot probe for other people's data.
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{message}")]
    Conflict {
        code: &'static str,
        message: &'static str,
    },
    /// Well-formed but breaks a business rule.
    #[error("{message}")]
    Unprocessable { code: &'static str, message: String },
    /// The request carries more data than the API accepts.
    #[error("{message}")]
    TooLarge {
        code: &'static str,
        message: &'static str,
    },
    /// An external service the request needs is off or failed.
    #[error("{message}")]
    Unavailable {
        code: &'static str,
        message: &'static str,
    },
    /// Something failed on our side. The detail is logged, never returned.
    #[error("internal error")]
    Internal(String),
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: String,
}

impl AppError {
    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::InvalidRequest(_) => (StatusCode::BAD_REQUEST, "INVALID_REQUEST"),
            Self::Unauthenticated => (StatusCode::UNAUTHORIZED, "UNAUTHENTICATED"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "PERMISSION_DENIED"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            Self::Conflict { code, .. } => (StatusCode::CONFLICT, code),
            Self::Unprocessable { code, .. } => (StatusCode::UNPROCESSABLE_ENTITY, code),
            Self::TooLarge { code, .. } => (StatusCode::PAYLOAD_TOO_LARGE, code),
            Self::Unavailable { code, .. } => (StatusCode::SERVICE_UNAVAILABLE, code),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR"),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Self::Internal(detail) = &self {
            eprintln!("internal error: {detail}");
        }
        let (status, code) = self.status_and_code();
        let body = ErrorBody {
            code,
            message: self.to_string(),
        };
        (status, Json(body)).into_response()
    }
}

impl From<files_service::StorageError> for AppError {
    fn from(error: files_service::StorageError) -> Self {
        match error {
            files_service::StorageError::NotFound => Self::NotFound("Document file"),
            files_service::StorageError::Failed(message) => Self::Internal(message.into()),
        }
    }
}

impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        Self::InvalidRequest(rejection.body_text())
    }
}

impl From<PathRejection> for AppError {
    fn from(rejection: PathRejection) -> Self {
        Self::InvalidRequest(rejection.body_text())
    }
}

impl From<QueryRejection> for AppError {
    fn from(rejection: QueryRejection) -> Self {
        Self::InvalidRequest(rejection.body_text())
    }
}
