//! Every route the API serves, found in the sources of the API and the auth service, must ask for a session
//! unless it is on the public list below. The tests need no database: a
//! request that is refused for its token never reaches it, so the pool points
//! at a closed port and any query would show up as a server error.

use std::{collections::BTreeSet, fs, path::Path, time::Duration};

use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

/// Routes that answer without a session on purpose. Anything else that does
/// is a mistake: a new public route must be added here, in a PR, on purpose.
const PUBLIC: &[&str] = &[
    // Login and registration (a refresh token is checked inside the handler).
    "/api/v1/auth/login",
    "/api/v1/auth/register",
    "/api/v1/auth/refresh",
    // Logging out only clears the refresh cookie, also when it has expired.
    "/api/v1/auth/logout",
    // Public tracking, pickup point map and store catalogue (PUB-01 to PUB-05).
    "/api/v1/public/tracking/{code}",
    "/api/v1/public/pickup-points",
    "/api/v1/store/products",
    "/api/v1/store/products/{id}",
    "/api/v1/store/featured",
    "/api/v1/store/categories",
    // Redsys calls these itself; each one checks a signature instead.
    "/api/v1/payments/redsys/notification",
    "/api/v1/payments/redsys/checkout/{reference}",
    // The first message on the socket carries the token.
    "/ws/positions",
    "/ws/tracking",
    "/ws/driver",
    "/ws/notifications",
];

/// Routes the simulator calls with its own token, which is why that token is
/// the one thing they accept besides an access token.
const SIMULATOR: &[&str] = &["/api/v1/simulator/routes"];

const METHODS: [Method; 4] = [Method::GET, Method::POST, Method::PATCH, Method::DELETE];

/// Every `"/api/v1/..."` and `"/ws/..."` literal in the sources of the API.
fn routes() -> BTreeSet<String> {
    fn walk(dir: &Path, found: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                // Every literal that opens with a route prefix, wherever the
                // quotes are: counting quotes would break on a `'"'`.
                for prefix in ["\"/api/v1/", "\"/ws/"] {
                    for (start, _) in text.match_indices(prefix) {
                        let rest = &text[start + 1..];
                        let piece = &rest[..rest.find('"').unwrap_or(rest.len())];
                        if !piece.contains(char::is_whitespace) {
                            found.insert(piece.to_owned());
                        }
                    }
                }
            }
        }
    }
    let mut found = BTreeSet::new();
    // Login, logout and the other session routes live in the auth service.
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for krate in ["api", "auth-service"] {
        walk(&crates.join(krate).join("src"), &mut found);
    }
    found
}

fn state() -> AppState {
    // A short wait: the public routes do try the database, which is not there.
    let pool = MySqlPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    AppState::new(Jwt::new(&[7; 32]).unwrap(), pool)
}

fn concrete(route: &str) -> String {
    let mut path = String::new();
    let mut rest = route;
    while let Some(start) = rest.find('{') {
        path.push_str(&rest[..start]);
        path.push('1');
        rest = &rest[rest.find('}').unwrap() + 1..];
    }
    path.push_str(rest);
    path
}

async fn statuses(
    app: &axum::Router,
    route: &str,
    token: Option<&str>,
) -> Vec<(Method, StatusCode)> {
    let mut out = Vec::new();
    for method in METHODS {
        let mut request = Request::builder()
            .method(method.clone())
            .uri(concrete(route))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::from("{}")).unwrap())
            .await
            .unwrap();
        out.push((method, response.status()));
    }
    out
}

fn is_served(statuses: &[(Method, StatusCode)]) -> bool {
    statuses.iter().any(|(_, status)| {
        *status != StatusCode::NOT_FOUND && *status != StatusCode::METHOD_NOT_ALLOWED
    })
}

#[test]
fn the_route_list_is_found_in_the_source() {
    let routes = routes();
    assert!(routes.len() > 60, "only {} routes found", routes.len());
    for public in PUBLIC {
        assert!(
            routes.contains(*public),
            "{public} is on the public list but not in the code"
        );
    }
}

#[tokio::test]
async fn every_route_that_is_not_public_refuses_a_request_without_a_session() {
    let app = app(state());
    let mut checked = 0;
    for route in routes() {
        let results = statuses(&app, &route, None).await;
        if !is_served(&results) {
            continue;
        }
        checked += 1;
        if PUBLIC.contains(&route.as_str()) {
            continue;
        }
        for (method, status) in &results {
            assert!(
                matches!(
                    *status,
                    StatusCode::UNAUTHORIZED | StatusCode::METHOD_NOT_ALLOWED
                ),
                "{method} {route} answered {status} without a session; if it is public on purpose, add it to PUBLIC"
            );
        }
        assert!(
            results
                .iter()
                .any(|(_, status)| *status == StatusCode::UNAUTHORIZED),
            "{route} never asks for a session"
        );
    }
    assert!(checked > 60, "only {checked} routes were reached");
}

#[tokio::test]
async fn the_public_routes_really_are_served_without_a_session() {
    let app = app(state());
    for route in PUBLIC {
        let results = statuses(&app, route, None).await;
        assert!(is_served(&results), "{route} is not served");
        // A method that is not allowed answers 405 before any session check, so
        // only a real answer proves that the route is open.
        assert!(
            results.iter().any(|(_, status)| !matches!(
                *status,
                StatusCode::UNAUTHORIZED | StatusCode::METHOD_NOT_ALLOWED
            )),
            "{route} is on the public list but asks for a session"
        );
    }
}

#[tokio::test]
async fn tokens_that_are_not_for_the_api_are_refused_on_every_protected_route() {
    let app = app(state());
    let state = state();
    let other_key = Jwt::new(&[8; 32]).unwrap();
    let tokens = [
        // Right key, wrong purpose.
        (
            "a refresh token",
            state.jwt.issue(1, Purpose::Refresh).unwrap(),
        ),
        (
            "a simulator token",
            state.jwt.issue(1, Purpose::Simulator).unwrap(),
        ),
        // Right purpose, signed with another key.
        (
            "a token of another key",
            other_key.issue(1, Purpose::Access).unwrap(),
        ),
        ("garbage", "not.a.token".to_owned()),
        ("an empty token", String::new()),
    ];
    for route in routes() {
        let results = statuses(&app, &route, None).await;
        if !is_served(&results) || PUBLIC.contains(&route.as_str()) {
            continue;
        }
        for (what, token) in &tokens {
            if *what == "a simulator token" && SIMULATOR.contains(&route.as_str()) {
                continue;
            }
            for (method, status) in statuses(&app, &route, Some(token)).await {
                assert!(
                    matches!(
                        status,
                        StatusCode::UNAUTHORIZED | StatusCode::METHOD_NOT_ALLOWED
                    ),
                    "{method} {route} answered {status} to {what}"
                );
            }
        }
    }
}

#[tokio::test]
async fn every_refusal_follows_the_error_format_of_adr_0004() {
    let app = app(state());
    let mut refusals = 0;
    for route in routes() {
        if PUBLIC.contains(&route.as_str()) {
            continue;
        }
        for method in METHODS {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method.clone())
                        .uri(concrete(&route))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            if response.status() != StatusCode::UNAUTHORIZED {
                continue;
            }
            refusals += 1;
            let kind = response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            assert!(
                kind.starts_with("application/json"),
                "{method} {route} answered {kind:?}"
            );
            let bytes = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| panic!("{method} {route} did not answer JSON"));
            assert_eq!(body["code"], "UNAUTHENTICATED", "{method} {route}");
            assert!(
                body["message"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "{method} {route} has no message"
            );
            // Only the two documented fields: nothing about the account or the server.
            assert_eq!(body.as_object().unwrap().len(), 2, "{method} {route}");
        }
    }
    assert!(refusals > 60, "only {refusals} refusals were checked");
}
