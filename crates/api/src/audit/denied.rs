//! Every request the API refuses with 403 goes to the audit log as `denied`
//! (#556), so the administrator sees attempts to reach what a person may not
//! touch right after they happen. Customers are never recorded (AUD-03).
//!
//! The entry carries the person, the block of the path as the entity and the
//! method and path in `data_after.process`, which the list and the exports
//! already show. Writing it never changes the answer: if it fails, the 403 goes
//! out anyway and the failure is logged.

use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use serde_json::json;

use super::process::block_of;
use crate::{AppState, auth::access_session, login::audited};

/// The longest path kept. A longer one is cut, so a crafted URL cannot fill
/// the log.
const MAX_PATH: usize = 255;

pub(crate) async fn audit_denials(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    // A request without a valid token gets 401, not 403: it has nobody to
    // attach the entry to.
    let session = access_session(request.headers(), &state).ok();
    let response = next.run(request).await;

    if response.status() == StatusCode::FORBIDDEN
        && let Some(session) = session
    {
        let request: String = format!("{method} {path}").chars().take(MAX_PATH).collect();
        if write(
            &state,
            session.user_id,
            session.account,
            &block_of(&path),
            &request,
        )
        .await
        .is_none()
        {
            eprintln!("audit log: could not record a denied request");
        }
    }
    response
}

async fn write(
    state: &AppState,
    user_id: i32,
    account: crate::jwt::AccountKind,
    entity: &str,
    request: &str,
) -> Option<()> {
    if !audited(state, user_id, account).await.ok()? {
        // A plain customer: nothing to write, and nothing failed.
        return Some(());
    }
    let mut tx = state.database.begin().await.ok()?;
    super::record_auth(
        state,
        &mut tx,
        user_id,
        "denied",
        entity,
        None,
        (None, Some(json!({ "process": request }))),
    )
    .await
    .ok()?;
    tx.commit().await.ok()
}
