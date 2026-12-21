use axum::{
    Json,
    extract::rejection::QueryRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::http::ApiErrorBody;

pub(crate) enum CatalogueError {
    InvalidRequest(String),
    NotFound(&'static str),
    Internal(String),
}

impl IntoResponse for CatalogueError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::InvalidRequest(message) => (StatusCode::BAD_REQUEST, "INVALID_REQUEST", message),
            Self::NotFound(resource) => (
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                format!("{resource} not found"),
            ),
            Self::Internal(detail) => {
                eprintln!("Catalogue database error: {detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "internal error".into(),
                )
            }
        };
        (status, Json(ApiErrorBody { code, message })).into_response()
    }
}

impl From<QueryRejection> for CatalogueError {
    fn from(rejection: QueryRejection) -> Self {
        Self::InvalidRequest(rejection.body_text())
    }
}
