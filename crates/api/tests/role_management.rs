use api::{
    AppState, app,
    auth::{RequirePermission, RoutePermission},
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
    routing::get,
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

struct Tracking;
impl RoutePermission for Tracking {
    const CODE: &'static str = "tracking.view";
}

struct Billing;
impl RoutePermission for Billing {
    const CODE: &'static str = "billing.issue";
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_roles_test"]
async fn only_admin_can_manage_roles_and_permission_changes_apply_to_requests() {
    let url = std::env::var("ROLES_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_roles_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(50));
         INSERT INTO dev_department VALUES (10,'Logistics'),(20,'Administration');
         CREATE TABLE dev_app_user (
           id INT PRIMARY KEY, email VARCHAR(150), name VARCHAR(80), last_name VARCHAR(120), phone VARCHAR(20),
           type VARCHAR(20), department_id INT, active BOOLEAN, is_department_head BOOLEAN);
         INSERT INTO dev_app_user VALUES
           (1,'admin@test','Admin',NULL,NULL,'admin',NULL,1,0),
           (2,'head@test','Head',NULL,NULL,'employee',10,1,1),
           (3,'worker@test','Worker',NULL,NULL,'employee',10,1,0),
           (4,'other@test','Other',NULL,NULL,'employee',20,1,0);
         CREATE TABLE dev_role (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(60) NOT NULL,
           department_id INT, description VARCHAR(255), created_by INT NOT NULL,
           department_key INT GENERATED ALWAYS AS (IFNULL(department_id,0)), UNIQUE(department_key,name),
           FOREIGN KEY (department_id) REFERENCES dev_department(id));
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), description VARCHAR(255), department_id INT);
         INSERT INTO dev_permission VALUES (1,'tracking.view','Read tracking',NULL),(2,'billing.issue','Bill',20),(3,'shipments.manage','Manage shipments',10);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY(role_id,permission_id),
           FOREIGN KEY (role_id) REFERENCES dev_role(id) ON DELETE CASCADE,
           FOREIGN KEY (permission_id) REFERENCES dev_permission(id) ON DELETE CASCADE);
         CREATE TABLE dev_user_role (user_id INT, role_id INT, assigned_by INT NOT NULL, assigned_at DATETIME NOT NULL, PRIMARY KEY(user_id,role_id),
           FOREIGN KEY (role_id) REFERENCES dev_role(id) ON DELETE CASCADE);
         CREATE TABLE dev_document_permission (document_id INT, role_id INT, PRIMARY KEY(document_id,role_id),
           FOREIGN KEY (role_id) REFERENCES dev_role(id));
         CREATE TABLE dev_audit_log (id BIGINT AUTO_INCREMENT PRIMARY KEY, user_id INT, action VARCHAR(20), entity VARCHAR(50), entity_id BIGINT,
           data_before LONGTEXT, data_after LONGTEXT, occurred_at DATETIME(3));
         CREATE TABLE dev_event (id BIGINT AUTO_INCREMENT PRIMARY KEY, type VARCHAR(64) NOT NULL,
           data JSON NOT NULL, actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40));",
    ).execute(&pool).await.unwrap();
    let mut state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    state.events = state.events.with_outbox();
    let mut events = state.events.subscribe();
    let client = app(state.clone());
    let guarded = Router::new()
        .route(
            "/tracking",
            get(|_: RequirePermission<Tracking>| async { StatusCode::NO_CONTENT }),
        )
        .route(
            "/billing",
            get(|_: RequirePermission<Billing>| async { StatusCode::NO_CONTENT }),
        )
        .with_state(state.clone());
    let admin = state.jwt.issue(1, Purpose::Access).unwrap();
    let head = state.jwt.issue(2, Purpose::Access).unwrap();
    let worker = state.jwt.issue(3, Purpose::Access).unwrap();
    let new_role = json!({"name":"Demo role", "department_id":10, "description":"A custom role"});
    for token in [&head, &worker] {
        assert_eq!(
            call(
                &client,
                token,
                Method::POST,
                "/api/v1/roles",
                Some(new_role.clone())
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }
    let created = call(
        &client,
        &admin,
        Method::POST,
        "/api/v1/roles",
        Some(new_role.clone()),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let initial = body(created).await;
    let id = initial["id"].as_i64().unwrap();
    assert_eq!(initial["permission_ids"], json!([]));
    assert_eq!(
        call(
            &client,
            &admin,
            Method::POST,
            "/api/v1/roles",
            Some(new_role)
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    let path = format!("/api/v1/roles/{id}");
    let permissions = format!("{path}/permissions");
    for token in [&head, &worker] {
        for (method, path, input) in [
            (
                Method::PATCH,
                path.as_str(),
                Some(json!({"name":"Unauthorized"})),
            ),
            (Method::DELETE, path.as_str(), None),
            (
                Method::PUT,
                permissions.as_str(),
                Some(json!({"permission_ids":[1]})),
            ),
        ] {
            assert_eq!(
                call(&client, token, method, path, input).await.status(),
                StatusCode::FORBIDDEN
            );
        }
    }
    let catalogue =
        body(call(&client, &admin, Method::GET, "/api/v1/permissions", None).await).await;
    assert_eq!(catalogue.as_array().unwrap().len(), 3);
    assert_eq!(
        call(&client, &head, Method::GET, "/api/v1/permissions", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let edited = call(
        &client,
        &admin,
        Method::PATCH,
        &path,
        Some(json!({"name":"Dispatch viewer","description":null})),
    )
    .await;
    assert_eq!(edited.status(), StatusCode::OK);
    let details = body(edited).await;
    assert_eq!(details["name"], "Dispatch viewer");
    assert!(details["description"].is_null());
    let selected = call(
        &client,
        &admin,
        Method::PUT,
        &permissions,
        Some(json!({"permission_ids":[1,1]})),
    )
    .await;
    assert_eq!(selected.status(), StatusCode::OK);
    assert_eq!(body(selected).await["permission_ids"], json!([1]));
    for disallowed in [2, 99] {
        assert_eq!(
            call(
                &client,
                &admin,
                Method::PUT,
                &permissions,
                Some(json!({"permission_ids":[1,disallowed]}))
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        body(call(&client, &admin, Method::GET, &path, None).await).await["permission_ids"],
        json!([1])
    );
    assert_eq!(
        call(&guarded, &worker, Method::GET, "/tracking", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let assign = format!("/api/v1/users/3/roles/{id}");
    let wrong = format!("/api/v1/users/4/roles/{id}");
    assert_eq!(
        call(&client, &head, Method::PUT, &wrong, None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&client, &admin, Method::PUT, &wrong, None)
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(&client, &head, Method::PUT, &assign, None)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert!(matches!(
        events.recv().await.unwrap().event,
        domain::events::DomainEvent::PermissionsChanged { user_id: 3 }
    ));
    let conflict = call(&client, &admin, Method::DELETE, &path, None).await;
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    assert_eq!(body(conflict).await["code"], "ROLE_IN_USE");
    assert_eq!(
        call(
            &client,
            &admin,
            Method::PATCH,
            &path,
            Some(json!({"department_id":null}))
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(&guarded, &worker, Method::GET, "/tracking", None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let refreshed = refresh(&state, &client).await;
    assert_eq!(
        state
            .jwt
            .verify(&refreshed)
            .unwrap()
            .access_grant
            .unwrap()
            .permissions,
        ["tracking.view"]
    );
    assert_eq!(
        call(&guarded, &refreshed, Method::GET, "/tracking", None)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&guarded, &refreshed, Method::GET, "/billing", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &client,
            &admin,
            Method::PUT,
            &permissions,
            Some(json!({"permission_ids":[]}))
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert!(matches!(
        events.recv().await.unwrap().event,
        domain::events::DomainEvent::PermissionsChanged { user_id: 3 }
    ));
    assert_eq!(
        call(&guarded, &refreshed, Method::GET, "/tracking", None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let refreshed = refresh(&state, &client).await;
    assert!(
        state
            .jwt
            .verify(&refreshed)
            .unwrap()
            .access_grant
            .unwrap()
            .permissions
            .is_empty()
    );
    assert_eq!(
        call(&guarded, &refreshed, Method::GET, "/tracking", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&client, &admin, Method::DELETE, &assign, None)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    sqlx::query("INSERT INTO dev_document_permission VALUES (1,?)")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&client, &admin, Method::DELETE, &path, None)
            .await
            .status(),
        StatusCode::CONFLICT
    );
    sqlx::query("DELETE FROM dev_document_permission WHERE role_id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&client, &admin, Method::DELETE, &path, None)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&client, &admin, Method::GET, &path, None)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM dev_audit_log WHERE entity='role' ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(actions, ["create", "update", "update", "update", "delete"]);
    let invalidations: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dev_event WHERE type='permissions.changed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(invalidations, 3);
}

async fn refresh(state: &AppState, client: &Router) -> String {
    let token = state.jwt.issue(3, Purpose::Refresh).unwrap();
    let result = call(
        client,
        &token,
        Method::POST,
        "/api/v1/auth/refresh",
        Some(json!({"refresh_token":token})),
    )
    .await;
    assert_eq!(result.status(), StatusCode::OK);
    body(result).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn call(
    client: &Router,
    token: &str,
    method: Method,
    path: &str,
    value: Option<Value>,
) -> axum::response::Response {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    let body = if let Some(value) = value {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(value.to_string())
    } else {
        Body::empty()
    };
    client
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap()
}

async fn body(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
}
