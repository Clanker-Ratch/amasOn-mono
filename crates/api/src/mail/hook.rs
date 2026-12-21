//! The mail server asks the API, for every recipient of every message,
//! whether the allowlist lets it through (#552). This is how the rule of
//! `external` also covers mail clients and mail that comes from outside,
//! which never pass through the web.
//!
//! The server (Stalwart) calls `POST /api/v1/internal/mail-hook` at the
//! `RCPT TO` stage with HTTP Basic `stalwart:<MAIL_HOOK_SECRET>` and waits for
//! `accept` or `reject`. If the API fails it answers a temporary error, so the
//! sending server retries instead of losing the message.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;

use super::external::is_allowed;
use super::service::json_denied;
use crate::AppState;
use crate::tables::sql;

/// What the server sends at the `rcpt` stage; anything else is ignored.
#[derive(Debug, Deserialize)]
pub struct HookRequest {
    #[serde(default)]
    context: Context,
    envelope: Envelope,
}

#[derive(Debug, Default, Deserialize)]
struct Context {
    /// Present when the sender logged in, that is, sent from a mail client
    /// or from the API itself.
    sasl: Option<Sasl>,
}

#[derive(Debug, Deserialize)]
struct Sasl {
    login: String,
}

#[derive(Debug, Deserialize)]
struct Envelope {
    from: Address,
    /// Every recipient accepted so far; the one being checked is the last.
    to: Vec<Address>,
}

#[derive(Debug, Deserialize)]
struct Address {
    #[serde(default)]
    address: String,
}

/// What the hook decides for one recipient.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Accept,
    /// Refused, and written to the audit log as `denied` for this user.
    Reject {
        user_id: Option<i32>,
    },
}

/// `POST /api/v1/internal/mail-hook`
pub async fn check(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<HookRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    // Without a secret or a mail server the endpoint does not exist.
    let (Some(secret), Some(_)) = (state.mail.hook_secret(), state.mail.addresses()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !authorized(&headers, secret) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(Json(request)) = body else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match decide(&state, &request).await {
        Ok(Decision::Accept) => Json(json!({"action": "accept"})).into_response(),
        Ok(Decision::Reject { user_id }) => {
            let from = request.envelope.from.address.as_str();
            let to = recipient(&request);
            if let Some(user_id) = user_id {
                state
                    .mail
                    .audit_denied(user_id, json_denied(channel(&request), from, to))
                    .await;
            }
            Json(json!({
                "action": "reject",
                "response": {
                    "status": 550,
                    "enhanced_status": "5.7.1",
                    "message": "Address not on the amasOn mail allowlist"
                }
            }))
            .into_response()
        }
        Err(error) => {
            // The server answers 4xx (tempFailOnError) and the sender retries.
            eprintln!("mail hook failed: {error}");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

fn recipient(request: &HookRequest) -> &str {
    request
        .envelope
        .to
        .last()
        .map_or("", |address| address.address.as_str())
}

fn channel(request: &HookRequest) -> &'static str {
    if request.context.sasl.is_some() {
        "client"
    } else {
        "incoming"
    }
}

/// Basic `stalwart:<secret>`, compared without stopping at the first
/// different byte so the answer time does not leak the secret.
fn authorized(headers: &HeaderMap, secret: &str) -> bool {
    let Some(encoded) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Basic "))
    else {
        return false;
    };
    let Ok(decoded) = STANDARD.decode(encoded.trim()) else {
        return false;
    };
    let expected = format!("stalwart:{secret}");
    decoded.len() == expected.len()
        && decoded
            .iter()
            .zip(expected.as_bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// The id of the active employee or administrator that owns this address of
/// ours, given as a mailbox (`ana@amas0n.me`) or as in the database.
async fn employee_id(state: &AppState, address: &str) -> Result<Option<i32>, sqlx::Error> {
    let Some(addresses) = state.mail.addresses() else {
        return Ok(None);
    };
    sqlx::query_scalar(&sql("SELECT id FROM {prefix}app_user
         WHERE LOWER(email) = ? AND active = 1 AND type IN ('employee', 'admin')"))
    .bind(addresses.corporate(address))
    .fetch_optional(state.mail.database())
    .await
}

/// The rule, for the last recipient of the envelope:
///
/// - Logged-in senders: an employee writing outside needs an allowed
///   recipient. The application's own account (system mail such as invoices)
///   and mail inside the company are not limited.
/// - Mail from the Internet to an employee needs an allowed sender. Bounces
///   (empty sender) always pass, so failures still reach the employee, and a
///   sender that claims one of our domains without logging in is refused.
/// - Anything else is left to the server's own rules.
pub(crate) async fn decide(state: &AppState, request: &HookRequest) -> Result<Decision, String> {
    let Some(addresses) = state.mail.addresses() else {
        return Ok(Decision::Accept);
    };
    let to = recipient(request).trim().to_lowercase();
    let from = request.envelope.from.address.trim().to_lowercase();
    let database = state.mail.database();
    let lookup = |error: sqlx::Error| format!("employee lookup: {error}");
    let allowed = |error: crate::error::AppError| format!("allowlist lookup: {error:?}");

    if let Some(sasl) = &request.context.sasl {
        if to.is_empty() || addresses.is_own(&to) {
            return Ok(Decision::Accept);
        }
        let Some(sender) = employee_id(state, &sasl.login).await.map_err(lookup)? else {
            return Ok(Decision::Accept);
        };
        return if is_allowed(database, &to).await.map_err(allowed)? {
            Ok(Decision::Accept)
        } else {
            Ok(Decision::Reject {
                user_id: Some(sender),
            })
        };
    }

    if !addresses.is_own(&to) || from.is_empty() {
        return Ok(Decision::Accept);
    }
    let Some(owner) = employee_id(state, &to).await.map_err(lookup)? else {
        // postmaster, departments or a missing mailbox: the server decides.
        return Ok(Decision::Accept);
    };
    if addresses.is_own(&from) {
        return Ok(Decision::Reject {
            user_id: Some(owner),
        });
    }
    if is_allowed(database, &from).await.map_err(allowed)? {
        Ok(Decision::Accept)
    } else {
        Ok(Decision::Reject {
            user_id: Some(owner),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, value.parse().unwrap());
        headers
    }

    #[test]
    fn only_the_shared_secret_opens_the_hook() {
        let good = format!("Basic {}", STANDARD.encode("stalwart:s3cret"));
        assert!(authorized(&headers(&good), "s3cret"));
        let wrong = format!("Basic {}", STANDARD.encode("stalwart:s3cres"));
        assert!(!authorized(&headers(&wrong), "s3cret"));
        let user = format!("Basic {}", STANDARD.encode("admin:s3cret"));
        assert!(!authorized(&headers(&user), "s3cret"));
        assert!(!authorized(&headers("Bearer s3cret"), "s3cret"));
        assert!(!authorized(&HeaderMap::new(), "s3cret"));
    }

    #[test]
    fn the_request_of_the_server_is_read() {
        // As Stalwart 1.3.1 sends it, trimmed.
        let request: HookRequest = serde_json::from_value(json!({
            "context": {"stage": "rcpt", "sasl": {"login": "ana@amas0n.me"},
                        "protocol": {"version": 1}},
            "envelope": {"from": {"address": "ana@amas0n.me"},
                         "to": [{"address": "a@x.com"}, {"address": "b@y.com"}]}
        }))
        .unwrap();
        assert_eq!(recipient(&request), "b@y.com");
        assert_eq!(channel(&request), "client");
        let incoming: HookRequest = serde_json::from_value(json!({
            "context": {"stage": "rcpt"},
            "envelope": {"from": {"address": ""}, "to": [{"address": "ana@amas0n.me"}]}
        }))
        .unwrap();
        assert_eq!(channel(&incoming), "incoming");
    }
}
