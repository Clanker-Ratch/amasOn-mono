use api::{
    AppState, app,
    auth::CustomerAccess,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
    routing::get,
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const PASSWORD: &str = "a long customer password";

async fn send(
    state: &AppState,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> Response {
    send_to(app(state.clone()), method, path, token, body).await
}

async fn send_to(
    router: axum::Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> axum::response::Response {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    router.oneshot(request.body(body).unwrap()).await.unwrap()
}

async fn json_body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
}

fn registration(email: &str, tax_id: &str) -> Value {
    json!({"email": email, "password": PASSWORD, "name": "Ana", "last_name": "Lopez",
        "tax_id": tax_id, "phone": "600173123"})
}

/// A route of the customer area, as the store and the shipments will use it.
fn customer_area(state: &AppState) -> Router {
    Router::new()
        .route(
            "/area",
            get(|customer: CustomerAccess| async move { customer.customer_id.to_string() }),
        )
        .with_state(state.clone())
}

async fn area_status(state: &AppState, token: &str) -> StatusCode {
    customer_area(state)
        .oneshot(
            Request::get("/area")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn registration_rejects_bad_input_before_reaching_the_database() {
    let pool = MySqlPoolOptions::new()
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool);
    let post = |body: Value| send(&state, "POST", "/api/v1/auth/register", None, Some(body));

    let mut weak = registration("weak@amason.test", "11111111A");
    weak["password"] = json!("short");
    let weak = post(weak).await;
    assert_eq!(weak.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(weak).await["code"], "WEAK_PASSWORD");

    let mut extra = registration("extra@amason.test", "11111111A");
    extra["type"] = json!("admin");
    for body in [
        extra,
        registration("not-an-email", "11111111A"),
        registration("blank@amason.test", "  "),
        json!({"email": "missing@amason.test", "password": PASSWORD}),
    ] {
        assert_eq!(post(body).await.status(), StatusCode::BAD_REQUEST);
    }

    // Employee-only routes refuse a customer token before any lookup.
    let customer = state
        .jwt
        .issue_for(7, Purpose::Access, AccountKind::Customer)
        .unwrap();
    for path in ["/api/v1/customers", "/api/v1/users", "/api/v1/shipments"] {
        let response = send(&state, "GET", path, Some(&customer), None).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
    }
    // Collaborator tokens are refused there too.
    let collaborator = state
        .jwt
        .issue_for(8, Purpose::Access, AccountKind::Collaborator)
        .unwrap();
    for path in ["/api/v1/customers", "/api/v1/users", "/api/v1/shipments"] {
        let response = send(&state, "GET", path, Some(&collaborator), None).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
    }
    // And the customer area refuses an employee or a collaborator token.
    let employee = state.jwt.issue(1, Purpose::Access).unwrap();
    assert_eq!(area_status(&state, &employee).await, StatusCode::FORBIDDEN);
    assert_eq!(
        area_status(&state, &collaborator).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_customers_test"]
async fn customers_register_log_in_and_stay_out_of_employee_routes() {
    let pool = customer_database("CUSTOMERS_TEST_DATABASE_URL", "amason_customers_test").await;
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let register = |body: Value| send(&state, "POST", "/api/v1/auth/register", None, Some(body));

    // Registration creates the account and its linked customer record.
    let created = register(registration("Ana@Amason.test", "11111111a")).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json_body(created).await;
    assert_eq!(created["email"], "ana@amason.test");
    let (user_id, customer_id) = (
        created["user_id"].as_i64().unwrap() as i32,
        created["customer_id"].as_i64().unwrap() as i32,
    );
    let row: (String, String, String, i32) = sqlx::query_as(
        "SELECT CAST(u.type AS CHAR), c.tax_id, c.name, c.user_id
         FROM dev_customer c JOIN dev_app_user u ON u.id = c.user_id WHERE c.id = ?",
    )
    .bind(customer_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "customer".into(),
            "11111111A".into(),
            "Ana Lopez".into(),
            user_id
        )
    );
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM dev_app_user WHERE id = ?")
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));

    // A repeated email or tax ID gets the same answer and creates nothing.
    for body in [
        registration("ana@amason.test", "22222222B"),
        registration("other@amason.test", "11111111A"),
    ] {
        let response = register(body).await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(json_body(response).await["code"], "ACCOUNT_ALREADY_EXISTS");
    }
    let accounts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_app_user")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(accounts, 1, "a failed registration leaves no half account");

    // Login with the existing endpoint; the token says it is a customer's.
    let login = |email: &str, password: &str, client: &str| {
        send(
            &state,
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({"email": email, "password": password, "client": client})),
        )
    };
    assert_eq!(
        login("ana@amason.test", "wrong password", "mobile")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let tokens = json_body(login("ana@amason.test", PASSWORD, "mobile").await).await;
    let access = tokens["access_token"].as_str().unwrap();
    let refresh = tokens["refresh_token"].as_str().unwrap();
    assert_eq!(
        state.jwt.verify(access).unwrap().account,
        AccountKind::Customer
    );
    assert_eq!(
        state.jwt.verify(refresh).unwrap().account,
        AccountKind::Customer
    );

    // /auth/me shows the customer without permissions.
    let me = send(&state, "GET", "/api/v1/auth/me", Some(access), None).await;
    assert_eq!(me.status(), StatusCode::OK);
    assert_eq!(
        json_body(me).await,
        json!({"id": user_id, "email": "ana@amason.test", "name": "Ana", "department": null,
            "is_department_head": false, "type": "customer", "permissions": [],
            "services": []})
    );

    // Employee routes reject the customer; the customer area accepts them.
    for path in [
        "/api/v1/customers",
        "/api/v1/users",
        "/api/v1/auth/me/../shipments",
    ] {
        let response = send(&state, "GET", path, Some(access), None).await;
        assert_ne!(response.status(), StatusCode::OK, "{path}");
    }
    assert_eq!(
        send(&state, "GET", "/api/v1/customers", Some(access), None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(area_status(&state, access).await, StatusCode::OK);

    // The refresh token renews a customer access token that is still a customer one.
    let renewed = send(
        &state,
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token": refresh})),
    )
    .await;
    assert_eq!(renewed.status(), StatusCode::OK);
    let renewed = json_body(renewed).await;
    assert_eq!(
        state
            .jwt
            .verify(renewed["access_token"].as_str().unwrap())
            .unwrap()
            .account,
        AccountKind::Customer
    );

    // Changing the password is allowed, needs the current one and is not audited.
    let change = |current: &str, new: &str| {
        send(
            &state,
            "POST",
            "/api/v1/auth/password",
            Some(access),
            Some(json!({"current_password": current, "new_password": new})),
        )
    };
    assert_eq!(
        change("wrong password", "another long password")
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        change(PASSWORD, "another long password").await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        login("ana@amason.test", PASSWORD, "mobile").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login("ana@amason.test", "another long password", "mobile")
            .await
            .status(),
        StatusCode::OK
    );
    let audited: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_audit_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audited, 0);

    // An employee still logs in through the same endpoint and cannot use the customer area.
    let employee_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM dev_app_user WHERE id = ?")
            .bind(user_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO dev_app_user (email, password_hash, name, type, created_at, updated_at)
         VALUES ('staff@amason.test', ?, 'Staff', 'employee', UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    )
    .bind(&employee_hash)
    .execute(&pool)
    .await
    .unwrap();
    let staff =
        json_body(login("staff@amason.test", "another long password", "mobile").await).await;
    let staff_token = staff["access_token"].as_str().unwrap();
    assert_eq!(
        state.jwt.verify(staff_token).unwrap().account,
        AccountKind::Employee
    );
    assert_eq!(
        area_status(&state, staff_token).await,
        StatusCode::FORBIDDEN
    );

    // A customer whose collaborator record sells in the marketplace also
    // opens the seller panel; an inactive collaborator opens nothing more.
    sqlx::query("INSERT INTO dev_v_collaborator VALUES (20, ?, 0, 0, 0, 0)")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    let services = |token: String| {
        let state = state.clone();
        async move {
            let me = send(&state, "GET", "/api/v1/auth/me", Some(&token), None).await;
            assert_eq!(me.status(), StatusCode::OK);
            json_body(me).await["services"].clone()
        }
    };
    assert_eq!(services(access.to_owned()).await, json!([]));
    sqlx::query("UPDATE dev_v_collaborator SET active = 1, is_seller = 1 WHERE id = 20")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(services(access.to_owned()).await, json!(["seller"]));

    // A collaborator account logs in through the same endpoint, sees its
    // services, and stays out of both the employee routes and the customer area.
    sqlx::query(
        "INSERT INTO dev_app_user (email, password_hash, name, type, created_at, updated_at)
         VALUES ('point@amason.test', ?, 'Point', 'collaborator', UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    )
    .bind(&employee_hash)
    .execute(&pool)
    .await
    .unwrap();
    let partner_id: i32 =
        sqlx::query_scalar("SELECT id FROM dev_app_user WHERE email = 'point@amason.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO dev_v_collaborator VALUES (21, ?, 1, 1, 1, 0)")
        .bind(partner_id)
        .execute(&pool)
        .await
        .unwrap();
    let partner =
        json_body(login("point@amason.test", "another long password", "mobile").await).await;
    let partner_token = partner["access_token"].as_str().unwrap().to_owned();
    let partner_refresh = partner["refresh_token"].as_str().unwrap().to_owned();
    assert_eq!(
        state.jwt.verify(&partner_token).unwrap().account,
        AccountKind::Collaborator
    );
    let me = send(&state, "GET", "/api/v1/auth/me", Some(&partner_token), None).await;
    assert_eq!(
        json_body(me).await,
        json!({"id": partner_id, "email": "point@amason.test", "name": "Point",
            "department": null, "is_department_head": false, "type": "collaborator",
            "permissions": [], "services": ["driver", "pickup_point"]})
    );
    assert_eq!(
        send(
            &state,
            "GET",
            "/api/v1/customers",
            Some(&partner_token),
            None
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        area_status(&state, &partner_token).await,
        StatusCode::FORBIDDEN
    );
    let renewed = send(
        &state,
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token": partner_refresh})),
    )
    .await;
    assert_eq!(renewed.status(), StatusCode::OK);
    // Unlike a customer, a collaborator's password change is audited.
    let changed = send(
        &state,
        "POST",
        "/api/v1/auth/password",
        Some(&partner_token),
        Some(json!({"current_password": "another long password",
            "new_password": "a third long password"})),
    )
    .await;
    assert_eq!(changed.status(), StatusCode::NO_CONTENT);
    let audited: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_audit_log WHERE user_id = ? AND entity = 'user' AND action = 'update'")
        .bind(partner_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audited, 1);
    // A deactivated collaborator account loses its access and its refresh.
    sqlx::query("UPDATE dev_app_user SET active = 0 WHERE id = ?")
        .bind(partner_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        send(&state, "GET", "/api/v1/auth/me", Some(&partner_token), None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let refused = send(
        &state,
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token": partner_refresh})),
    )
    .await;
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);

    // Deactivating the customer ends their access and their refresh.
    sqlx::query("UPDATE dev_customer SET active = 0 WHERE id = ?")
        .bind(customer_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(area_status(&state, access).await, StatusCode::UNAUTHORIZED);
    let refused = send(
        &state,
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token": refresh})),
    )
    .await;
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
}

async fn customer_database(variable: &str, expected_database: &str) -> sqlx::MySqlPool {
    let url = std::env::var(variable).unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, expected_database);
    sqlx::raw_sql(
        "CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(60) NOT NULL);
         CREATE TABLE dev_app_user (
            id INT PRIMARY KEY AUTO_INCREMENT, email VARCHAR(150) UNIQUE NOT NULL,
            password_hash VARCHAR(255) NOT NULL, name VARCHAR(80) NOT NULL, last_name VARCHAR(120),
            phone VARCHAR(20),
            type ENUM('admin','employee','collaborator','customer','service') NOT NULL,
            department_id INT NULL, is_department_head TINYINT(1) NOT NULL DEFAULT 0,
            active TINYINT(1) NOT NULL DEFAULT 1, failed_attempts TINYINT NOT NULL DEFAULT 0,
            locked_until DATETIME NULL, created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL);
         CREATE TABLE dev_role (id INT PRIMARY KEY, name VARCHAR(60), department_id INT NULL);
         CREATE TABLE dev_user_role (user_id INT, role_id INT);
         CREATE TABLE dev_permission (id INT, code VARCHAR(80), department_id INT NULL);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT);
         CREATE TABLE dev_customer (
            id INT PRIMARY KEY AUTO_INCREMENT, type ENUM('individual','company') NOT NULL,
            tax_id VARCHAR(15) UNIQUE NOT NULL, name VARCHAR(150) NOT NULL, email VARCHAR(150),
            phone VARCHAR(20), user_id INT UNIQUE NULL, active TINYINT(1) NOT NULL DEFAULT 1,
            created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL,
            FOREIGN KEY (user_id) REFERENCES dev_app_user(id));
         CREATE TABLE dev_audit_log (
            id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT NOT NULL, action VARCHAR(20) NOT NULL,
            entity VARCHAR(50) NOT NULL, entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT,
            occurred_at DATETIME(3) NOT NULL);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY, user_id INT NULL, active TINYINT(1) NOT NULL);
         CREATE TABLE dev_v_collaborator (
            id INT PRIMARY KEY, user_id INT NULL, active TINYINT(1) NOT NULL,
            is_driver INT NOT NULL, is_pickup_point INT NOT NULL, is_seller INT NOT NULL);",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

#[tokio::test]
#[ignore = "requires amason_registration_test and a disposable JetStream server"]
async fn jetstream_registration_confirms_and_retries_without_duplicates() {
    let pool =
        customer_database("REGISTRATION_TEST_DATABASE_URL", "amason_registration_test").await;
    sqlx::raw_sql(
        "CREATE TABLE dev_event (id BIGINT AUTO_INCREMENT PRIMARY KEY, type VARCHAR(64) NOT NULL,
         data JSON NOT NULL, actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40), published_at DATETIME(3));",
    ).execute(&pool).await.unwrap();
    for script in [
        include_str!("../../../docs/database/0010_create_event_receipts.sql"),
        include_str!("../../../docs/database/0016_create_auth_registration.sql"),
        include_str!("../../../docs/database/0017_create_auth_customer_access.sql"),
    ] {
        sqlx::raw_sql(script).execute(&pool).await.unwrap();
    }

    sqlx::raw_sql(
        "CREATE USER 'auth_fixture'@'%' IDENTIFIED BY 'disposable-fixture-only';
         GRANT SELECT, INSERT, UPDATE, DELETE ON amason_registration_test.dev_app_user TO 'auth_fixture'@'%';
         GRANT SELECT ON amason_registration_test.dev_department TO 'auth_fixture'@'%';
         GRANT SELECT ON amason_registration_test.dev_user_role TO 'auth_fixture'@'%';
         GRANT SELECT ON amason_registration_test.dev_role TO 'auth_fixture'@'%';
         GRANT SELECT ON amason_registration_test.dev_permission TO 'auth_fixture'@'%';
         GRANT SELECT ON amason_registration_test.dev_role_permission TO 'auth_fixture'@'%';
         GRANT SELECT, INSERT, UPDATE ON amason_registration_test.dev_auth_registration TO 'auth_fixture'@'%';
         GRANT SELECT, INSERT, UPDATE ON amason_registration_test.dev_auth_customer_access TO 'auth_fixture'@'%';
         GRANT SELECT, INSERT, UPDATE ON amason_registration_test.dev_event TO 'auth_fixture'@'%';
         GRANT SELECT, INSERT ON amason_registration_test.dev_event_receipt TO 'auth_fixture'@'%';",
    ).execute(&pool).await.unwrap();
    let options = std::env::var("REGISTRATION_TEST_DATABASE_URL")
        .unwrap()
        .parse::<sqlx::mysql::MySqlConnectOptions>()
        .unwrap()
        .username("auth_fixture")
        .password("disposable-fixture-only");
    let auth_pool = MySqlPoolOptions::new().connect_with(options).await.unwrap();
    assert!(
        sqlx::query("SELECT id FROM dev_customer")
            .fetch_optional(&auth_pool)
            .await
            .is_err()
    );

    let admin_hash = api::credentials::hash_password(PASSWORD.into())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO dev_app_user (email,password_hash,name,type,created_at,updated_at)
                 VALUES ('admin@amason.test',?,'Admin','admin',UTC_TIMESTAMP(),UTC_TIMESTAMP())",
    )
    .bind(admin_hash)
    .execute(&pool)
    .await
    .unwrap();

    use api::events::{JetStreamConfig, ServiceMode};
    let auth_mode = ServiceMode::Authentication;
    let bridge_mode = ServiceMode::ManagementBridge;
    let jwt = Jwt::new(&[1; 32]).unwrap();
    let mut state = AppState::new(jwt, auth_pool.clone());
    state.events = state
        .events
        .with_durable_registration()
        .for_service(auth_mode);
    let bridge_events = api::events::EventBus::new()
        .with_durable_registration()
        .for_service(bridge_mode);
    for (mode, database, events) in [
        (auth_mode, auth_pool.clone(), state.events.clone()),
        (bridge_mode, pool.clone(), bridge_events),
    ] {
        let config = JetStreamConfig::from_env("dev_").unwrap().unwrap();
        assert!(config.registration_enabled());
        config.start_for(database, events, mode).await.unwrap();
    }
    api::await_auth_projection(&auth_pool).await.unwrap();

    let register = |body: Value| {
        send_to(
            api::auth_app(state.clone()),
            "POST",
            "/api/v1/auth/register",
            None,
            Some(body),
        )
    };

    let input = registration("durable@amason.test", "12345678Z");
    let created = register(input.clone()).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json_body(created).await;
    let retry = register(input.clone()).await;
    assert_eq!(retry.status(), StatusCode::CREATED);
    assert_eq!(json_body(retry).await, created);
    let mut wrong_password = input;
    wrong_password["password"] = json!("a completely different password");
    assert_eq!(
        register(wrong_password).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        register(registration("second@amason.test", "12345678Z"))
            .await
            .status(),
        StatusCode::CONFLICT
    );

    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM dev_app_user), (SELECT COUNT(*) FROM dev_customer)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 1));
    let login = send_to(
        api::auth_app(state.clone()),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email":"durable@amason.test", "password":PASSWORD, "client":"mobile"
        })),
    )
    .await;
    assert_eq!(login.status(), StatusCode::OK);
    let tokens = json_body(login).await;
    let token = tokens["access_token"].as_str().unwrap();
    assert_eq!(
        send_to(
            api::auth_app(state.clone()),
            "GET",
            "/api/v1/auth/me",
            Some(token),
            None
        )
        .await
        .status(),
        StatusCode::OK
    );
    let split = api::auth_app(state.clone());
    let admin_login = send_to(
        split.clone(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email":"admin@amason.test", "password":PASSWORD, "client":"mobile"
        })),
    )
    .await;
    assert_eq!(admin_login.status(), StatusCode::OK);
    let admin = json_body(admin_login).await;
    let admin_token = admin["access_token"].as_str().unwrap();
    for path in ["/api/v1/users", "/api/v1/roles", "/api/v1/departments"] {
        assert_eq!(
            send_to(split.clone(), "GET", path, Some(admin_token), None)
                .await
                .status(),
            StatusCode::OK
        );
    }
    assert_eq!(
        send_to(
            split.clone(),
            "GET",
            "/api/v1/shipments",
            Some(admin_token),
            None
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let created_user = send_to(
        split,
        "POST",
        "/api/v1/users",
        Some(admin_token),
        Some(json!({
            "email":"staff@amason.test", "name":"New employee", "password":PASSWORD
        })),
    )
    .await;
    assert_eq!(created_user.status(), StatusCode::CREATED);
    let employee_id = json_body(created_user).await["id"].as_i64().unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            let count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM dev_audit_log WHERE action='create' AND entity='user' AND entity_id=?",
            )
            .bind(employee_id).fetch_one(&pool).await.unwrap();
            if count == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("management stored the auth event in the audit log");

    let user_id = created["user_id"].as_i64().unwrap() as i32;
    let mut tx = pool.begin().await.unwrap();
    state
        .events
        .stage(
            &mut *tx,
            None,
            domain::events::DomainEvent::UserDisabled { user_id },
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // Do not dispatch on the in-process bus. The API must reject the token
    // because JetStream delivered the committed outbox event.
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            let response = send_to(
                api::auth_app(state.clone()),
                "GET",
                "/api/v1/auth/me",
                Some(token),
                None,
            )
            .await;
            if response.status() == StatusCode::UNAUTHORIZED {
                break;
            }
            assert_eq!(response.status(), StatusCode::OK);
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the API rejected the token after consuming the JetStream event");
}
