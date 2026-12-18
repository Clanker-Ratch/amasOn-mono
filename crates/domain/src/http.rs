//! Error response shared by the HTTP services (ADR 0004).

#[derive(serde::Serialize)]
pub struct ApiErrorBody {
    pub code: &'static str,
    pub message: String,
}
