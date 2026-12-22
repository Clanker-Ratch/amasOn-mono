//! Collaborator applications (MKT-01), against MariaDB with the generated key
//! and checks of the real `logistics_application` table.

use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use base64::Engine;
use domain::events::DomainEvent;
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const MANAGER: i32 = 2;
const CLERK: i32 = 3;
const CUSTOMER: i32 = 7;
const OTHER_CUSTOMER: i32 = 8;

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_applications_test"]
async fn customers_apply_and_logistics_decides() {
    let url = std::env::var("APPLICATIONS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_applications_test");
    // `collaborator` and `logistics_application` are copied from
    // docs/database/0000_baseline.sql; the rest is the minimum around them.
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150) NOT NULL, active TINYINT(1) NOT NULL,
           type VARCHAR(20) NOT NULL, department_id INT);
         INSERT INTO dev_app_user VALUES (2,'manager@amason.com',1,'employee',10),(3,'clerk@amason.com',1,'employee',10),
           (7,'shop@example.com',1,'customer',NULL),(8,'other@example.com',1,'customer',NULL);
         CREATE TABLE dev_customer (id INT PRIMARY KEY, user_id INT, active TINYINT(1) NOT NULL);
         INSERT INTO dev_customer VALUES (70,7,1),(80,8,1);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,10);
         CREATE TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (2,1);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'logistics.collaborators.approve',10);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT, action VARCHAR(20), entity VARCHAR(50),
           entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT, occurred_at DATETIME(3));
         CREATE TABLE dev_collaborator (
           id int(11) NOT NULL AUTO_INCREMENT,
           type enum('individual','company') NOT NULL,
           tax_id varchar(15) NOT NULL,
           legal_name varchar(150) NOT NULL,
           trade_name varchar(150) DEFAULT NULL,
           email varchar(150) DEFAULT NULL,
           phone varchar(20) DEFAULT NULL,
           address varchar(200) DEFAULT NULL,
           postal_code char(5) DEFAULT NULL,
           city varchar(80) DEFAULT NULL,
           iban varchar(34) DEFAULT NULL,
           user_id int(11) DEFAULT NULL,
           active tinyint(1) NOT NULL DEFAULT 1,
           created_at datetime NOT NULL DEFAULT current_timestamp(),
           updated_at datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
           row_version int(11) NOT NULL DEFAULT 0,
           PRIMARY KEY (id),
           UNIQUE KEY dev_uq_collaborator_tax_id (tax_id),
           UNIQUE KEY dev_uq_collaborator_user_id (user_id),
           CONSTRAINT dev_fk_collaborator_user_id FOREIGN KEY (user_id) REFERENCES dev_app_user (id) ON DELETE SET NULL,
           CONSTRAINT dev_collaborator_chk1 CHECK (iban is null or char_length(iban) between 15 and 34));
         CREATE TABLE dev_logistics_application (
           id int(11) NOT NULL AUTO_INCREMENT,
           collaborator_id int(11) NOT NULL,
           service enum('driver','pickup_point') NOT NULL,
           status enum('pending','approved','rejected','revoked') NOT NULL DEFAULT 'pending',
           requested_at datetime NOT NULL DEFAULT current_timestamp(),
           reviewed_by int(11) DEFAULT NULL,
           reviewed_at datetime DEFAULT NULL,
           reason varchar(255) DEFAULT NULL,
           open_key tinyint(4) GENERATED ALWAYS AS (if(status in ('pending','approved'),1,NULL)) VIRTUAL,
           row_version int(11) NOT NULL DEFAULT 0,
           PRIMARY KEY (id),
           UNIQUE KEY dev_uq_logistics_application_open (collaborator_id,service,open_key),
           CONSTRAINT dev_fk_logistics_application_collaborator_id FOREIGN KEY (collaborator_id) REFERENCES dev_collaborator (id),
           CONSTRAINT dev_fk_logistics_application_reviewed_by FOREIGN KEY (reviewed_by) REFERENCES dev_app_user (id),
           CONSTRAINT dev_logistics_application_chk1 CHECK (status = 'pending' = (reviewed_by is null) and status = 'pending' = (reviewed_at is null)),
           CONSTRAINT dev_logistics_application_chk2 CHECK (status not in ('rejected','revoked') or reason is not null));
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY AUTO_INCREMENT, code VARCHAR(32) UNIQUE, name VARCHAR(150) NOT NULL,
           type ENUM('own','external') NOT NULL, tax_id VARCHAR(15), address VARCHAR(200) NOT NULL,
           postal_code CHAR(5) NOT NULL, city VARCHAR(80) NOT NULL, latitude DECIMAL(9,6) NOT NULL,
           longitude DECIMAL(9,6) NOT NULL, commission_pct DECIMAL(5,2) NOT NULL DEFAULT 0.00,
           collaborator_id INT REFERENCES dev_collaborator (id), active TINYINT(1) NOT NULL DEFAULT 1,
           created_by INT, row_version INT NOT NULL DEFAULT 0,
           CONSTRAINT dev_pickup_point_chk2 CHECK (collaborator_id is null or type = 'external' and tax_id is null));
         CREATE TABLE dev_pickup_point_hours (pickup_point_id INT NOT NULL, weekday TINYINT NOT NULL,
           opens_at TIME NOT NULL, closes_at TIME NOT NULL, PRIMARY KEY (pickup_point_id, weekday, opens_at),
           FOREIGN KEY (pickup_point_id) REFERENCES dev_pickup_point (id) ON DELETE CASCADE);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let document_root =
        std::env::temp_dir().join(format!("amason-id-images-{}", uuid::Uuid::new_v4()));
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone())
        .with_document_root(document_root.clone());
    let client = app(state.clone());
    let mut events = state.events.subscribe();
    let shop = json!({"type":"company","tax_id":"b-12345678","legal_name":"Bar Pepe SL",
                      "trade_name":"Bar Pepe","postal_code":"28001","city":"Madrid"});
    let place = json!({"address":"Calle de Goya 5","postal_code":"28001","city":"Madrid",
                       "latitude":40.4247,"longitude":-3.6835,"opening_hours":"Mon-Fri 9:00-14:00"});

    // A customer who never applied has no applications, and the first
    // application needs the collaborator's details.
    let (status, body) = customer(
        &client,
        &state,
        CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/mine",
        &Value::Null,
    )
    .await;
    assert_eq!((status, body), (StatusCode::OK, json!([])));
    let (status, _) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"driver"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"seller","collaborator":shop}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "the seller API waits for the additive schema script"
    );
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"driver","collaborator":shop}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "only customers apply");

    // A pickup point is not reviewed without knowing where it will be, and
    // only a pickup point has a location.
    for request in [
        json!({"service":"pickup_point","collaborator":shop}),
        json!({"service":"driver","collaborator":shop,"pickup_point":place}),
    ] {
        let (status, _) = customer(
            &client,
            &state,
            CUSTOMER,
            "POST",
            "/api/v1/collaborator-applications",
            &request,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{request}");
    }

    // Apply: the customer becomes a collaborator and logistics is told.
    let first = json!({"service":"pickup_point","collaborator":shop,"pickup_point":place});
    let (status, _) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &first,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "the image is optional");
    // Start over so the upload checks below still apply to a first application.
    for table in ["collaborator_application", "collaborator"] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM dev_{table}")))
            .execute(&pool)
            .await
            .unwrap();
    }
    let (status, _) = upload(
        &client,
        &state,
        CUSTOMER,
        &first,
        b"<html>not an image</html>",
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "declared PNG is checked by content"
    );
    let oversized = vec![0; files_service::MAX_FILE_BYTES + 1];
    let (status, _) = upload(&client, &state, CUSTOMER, &first, &oversized).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, body) = upload(&client, &state, CUSTOMER, &first, &test_image()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["pickup_point"]["address"], "Calle de Goya 5");
    assert_eq!(body["pickup_point"]["latitude"], 40.4247);
    assert_eq!(body["status"], "pending");
    assert_eq!(body["collaborator_name"], "Bar Pepe");
    let pickup = body["id"].as_i64().unwrap();
    let collaborator = body["collaborator_id"].as_i64().unwrap();
    let (tax_id, user): (String, i32) =
        sqlx::query_as("SELECT tax_id, user_id FROM dev_collaborator WHERE id = ?")
            .bind(collaborator)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((tax_id.as_str(), user), ("B12345678", CUSTOMER));
    // The point waits, out of service, for the decision.
    let point: (String, String, Option<String>, i32, bool) = sqlx::query_as(
        "SELECT name, CAST(type AS CHAR), tax_id, collaborator_id, active = 1 FROM dev_pickup_point",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        point,
        (
            "Bar Pepe".into(),
            "external".into(),
            None,
            collaborator as i32,
            false
        )
    );
    let point_code: String = sqlx::query_scalar("SELECT code FROM dev_pickup_point")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(point_code.starts_with("P-"));
    let hours: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_pickup_point_hours")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(hours, 5);
    let envelope = events.try_recv().unwrap();
    assert_eq!(envelope.actor.as_deref(), Some("shop@example.com"));
    assert_eq!(
        envelope.event,
        DomainEvent::LogisticsApplicationSubmitted {
            application_id: pickup as u64,
            collaborator_id: collaborator as u64,
            service: "pickup_point".into(),
        }
    );

    // One open application per service; the details are only sent once; a
    // tax ID belongs to one collaborator.
    let (status, body) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"pickup_point","pickup_point":place}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "APPLICATION_ALREADY_OPEN");
    let (status, _) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"driver","collaborator":shop}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = upload(
        &client,
        &state,
        OTHER_CUSTOMER,
        &json!({"service":"driver","collaborator":shop}),
        &test_image(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "TAX_ID_TAKEN");
    let (status, body) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"driver"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let driver = body["id"].as_i64().unwrap();
    let (status, _) = upload(
        &client,
        &state,
        CUSTOMER,
        &json!({"service":"driver"}),
        &test_image(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the first image cannot be replaced"
    );

    // Only logistics with the permission reviews; the queue shows pending first.
    let (status, _) = employee(
        &client,
        &state,
        CLERK,
        "GET",
        "/api/v1/collaborator-applications",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        &format!("/api/v1/collaborator-applications/{pickup}/approve"),
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = employee(
        &client,
        &state,
        MANAGER,
        "GET",
        "/api/v1/collaborator-applications?status=pending&service=driver",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 1);
    assert_eq!(body[0]["id"], driver);
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "GET",
        "/api/v1/collaborator-applications?status=open",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // pending -> approved
    let (status, body) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{pickup}/approve"),
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "approved");
    assert_eq!(body["reviewed_by"], MANAGER);
    let active: Vec<bool> =
        sqlx::query_scalar("SELECT active = 1 FROM dev_pickup_point ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(active, [true], "approving puts the point in service");
    let (status, body) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{pickup}/approve"),
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "APPLICATION_STATUS");

    // pending -> rejected, with a reason
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{driver}/reject"),
        &json!({"reason":"  "}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{driver}/revoke"),
        &json!({"reason":"x"}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "only an approved application is revoked"
    );
    let (status, body) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{driver}/reject"),
        &json!({"reason":"No driving licence"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (body["status"].clone(), body["reason"].clone()),
        (json!("rejected"), json!("No driving licence"))
    );
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{driver}/approve"),
        &Value::Null,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a rejected application is closed"
    );

    // approved -> revoked; the service can then be applied for again.
    let (status, body) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/collaborator-applications/{pickup}/revoke"),
        &json!({"reason":"Lost parcels"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "revoked");
    let (status, _) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"pickup_point","pickup_point":place}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let active: Vec<bool> =
        sqlx::query_scalar("SELECT active = 1 FROM dev_pickup_point ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        active,
        [false, false],
        "revoking takes the point out of service; the new application has its own"
    );
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "POST",
        "/api/v1/collaborator-applications/999/approve",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The applicant sees only their own, newest first.
    let (status, body) = customer(
        &client,
        &state,
        CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/mine",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let statuses: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["pending", "rejected", "revoked"]);
    let (_, body) = customer(
        &client,
        &state,
        OTHER_CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/mine",
        &Value::Null,
    )
    .await;
    assert_eq!(body, json!([]));

    // Every decision is in the audit log, and of the changes only the
    // decisions; refused requests are there as `denied` (#556).
    let audit: Vec<(i32, String, i64, String)> = sqlx::query_as(
        "SELECT user_id, entity, entity_id, JSON_VALUE(data_after, '$.status') FROM dev_audit_log
         WHERE action <> 'denied' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit,
        [
            (
                MANAGER,
                "logistics_application".into(),
                pickup,
                "approved".into()
            ),
            (
                MANAGER,
                "logistics_application".into(),
                driver,
                "rejected".into()
            ),
            (
                MANAGER,
                "logistics_application".into(),
                pickup,
                "revoked".into()
            ),
        ]
    );

    // Reviewers only, independent of application status, with one audit entry per view.
    let path = format!("/api/v1/collaborator-applications/{pickup}/id-image");
    for (user, account, expected) in [
        (CUSTOMER, AccountKind::Customer, StatusCode::FORBIDDEN),
        (CLERK, AccountKind::Employee, StatusCode::FORBIDDEN),
        (MANAGER, AccountKind::Employee, StatusCode::OK),
    ] {
        let token = state.jwt.issue_for(user, Purpose::Access, account).unwrap();
        let response = client
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&path)
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        if expected == StatusCode::OK {
            assert_eq!(response.headers()["content-type"], "image/png");
            assert_eq!(response.headers()["cache-control"], "private, no-store");
            assert_eq!(
                to_bytes(response.into_body(), 1024).await.unwrap().as_ref(),
                test_image()
            );
        }
    }
    let reads: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_audit_log WHERE user_id = 2 AND action = 'read' AND entity = 'collaborator_id_image' AND entity_id = ?")
        .bind(pickup).fetch_one(&pool).await.unwrap();
    assert_eq!(reads, 1);

    // Logistics still worked above on the pre-migration schema. The same
    // running API can also accept seller applications once 0013 is applied.
    sqlx::raw_sql(include_str!(
        "../../../docs/database/0013_create_seller_application.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let (status, seller) = upload(
        &client, &state, OTHER_CUSTOMER,
        &json!({"service":"seller","collaborator":{"type":"individual","tax_id":"12345678R","legal_name":"Demo Seller"}}),
        &test_image(),
    ).await;
    assert_eq!(status, StatusCode::CREATED, "{seller}");
    assert_eq!(seller["service"], "seller");
    assert_eq!(seller["status"], "pending");
    let (status, duplicate) = customer(
        &client,
        &state,
        OTHER_CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"seller"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(duplicate["code"], "APPLICATION_ALREADY_OPEN");
    let (status, mine) = customer(
        &client,
        &state,
        OTHER_CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/mine",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine, json!([seller]));
    let (status, mine) = customer(
        &client,
        &state,
        CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/mine",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        mine.as_array()
            .unwrap()
            .iter()
            .all(|row| row["service"] != "seller")
    );
    let (status, queue) = employee(
        &client,
        &state,
        MANAGER,
        "GET",
        "/api/v1/collaborator-applications",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        queue
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["service"] != "seller")
    );

    let (status, also_sells) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"seller"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{also_sells}");
    let (status, mine) = customer(
        &client,
        &state,
        CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/mine",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let list = mine.as_array().unwrap();
    assert_eq!(list.len(), 4);
    assert!(list.contains(&also_sells));

    // A collaborator reads their saved details to confirm them in a later
    // application; a customer who is not one gets 404 and an employee 403.
    let (status, saved) = customer(
        &client,
        &state,
        CUSTOMER,
        "GET",
        "/api/v1/collaborator-applications/details",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["tax_id"], "B12345678");
    assert_eq!(saved["legal_name"], "Bar Pepe SL");
    assert_eq!(saved["type"], "company");
    sqlx::raw_sql(
        "INSERT INTO dev_app_user VALUES (9,'new@example.com',1,'customer',NULL);
         INSERT INTO dev_customer VALUES (90,9,1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, _) = customer(
        &client,
        &state,
        9,
        "GET",
        "/api/v1/collaborator-applications/details",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = employee(
        &client,
        &state,
        MANAGER,
        "GET",
        "/api/v1/collaborator-applications/details",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A deactivated collaborator cannot apply.
    sqlx::query("UPDATE dev_collaborator SET active = 0")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = customer(
        &client,
        &state,
        CUSTOMER,
        "POST",
        "/api/v1/collaborator-applications",
        &json!({"service":"driver"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "COLLABORATOR_INACTIVE");
    std::fs::remove_dir_all(document_root).unwrap();
}

fn test_image() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jmZkAAAAASUVORK5CYII=").unwrap()
}

async fn upload(
    client: &Router,
    state: &AppState,
    user: i32,
    application: &Value,
    image: &[u8],
) -> (StatusCode, Value) {
    let token = state
        .jwt
        .issue_for(user, Purpose::Access, AccountKind::Customer)
        .unwrap();
    let mut body = format!("--fixture\r\nContent-Disposition: form-data; name=\"application\"\r\n\r\n{application}\r\n--fixture\r\nContent-Disposition: form-data; name=\"id_image\"; filename=\"synthetic.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend_from_slice(image);
    body.extend_from_slice(b"\r\n--fixture--\r\n");
    let response = client
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/collaborator-applications")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "multipart/form-data; boundary=fixture")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn customer(
    client: &Router,
    state: &AppState,
    user: i32,
    method: &str,
    path: &str,
    body: &Value,
) -> (StatusCode, Value) {
    let token = state
        .jwt
        .issue_for(user, Purpose::Access, AccountKind::Customer)
        .unwrap();
    call(client, &token, method, path, body).await
}

async fn employee(
    client: &Router,
    state: &AppState,
    user: i32,
    method: &str,
    path: &str,
    body: &Value,
) -> (StatusCode, Value) {
    let token = state.jwt.issue(user, Purpose::Access).unwrap();
    call(client, &token, method, path, body).await
}

async fn call(
    client: &Router,
    token: &str,
    method: &str,
    path: &str,
    body: &Value,
) -> (StatusCode, Value) {
    let body = if body.is_null() {
        Body::empty()
    } else {
        Body::from(body.to_string())
    };
    let response = client
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}
