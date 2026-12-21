use api::{
    AppState, app,
    credentials::authenticate_employee,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

type AuditEntry = (i32, String, String, Option<String>, Option<String>);

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_users_test"]
async fn managers_can_change_and_audit_users_only_within_their_department() {
    let url = std::env::var("USERS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_users_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(50) NOT NULL UNIQUE);
         INSERT INTO dev_department VALUES (10, 'Ventas'), (20, 'Contabilidad');
         CREATE TABLE dev_app_user (
           id INT PRIMARY KEY AUTO_INCREMENT, email VARCHAR(150) UNIQUE NOT NULL, password_hash VARCHAR(255) NOT NULL,
           name VARCHAR(80) NOT NULL, last_name VARCHAR(120), phone VARCHAR(20), type ENUM('admin','employee','collaborator','customer','service') NOT NULL,
           department_id INT, is_department_head TINYINT(1) NOT NULL DEFAULT 0, active TINYINT(1) NOT NULL DEFAULT 1,
           failed_attempts TINYINT NOT NULL DEFAULT 0, locked_until DATETIME, created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL,
           FOREIGN KEY (department_id) REFERENCES dev_department(id));
         INSERT INTO dev_app_user (id, email, password_hash, name, type, department_id, is_department_head, created_at, updated_at)
           VALUES (1,'manager@amason.test','unused','Manager','employee',10,1,UTC_TIMESTAMP(),UTC_TIMESTAMP()),
                  (2,'worker@amason.test','unused','Worker','employee',10,0,UTC_TIMESTAMP(),UTC_TIMESTAMP()),
                  (3,'other@amason.test','unused','Other','employee',20,0,UTC_TIMESTAMP(),UTC_TIMESTAMP());
         CREATE TABLE dev_role (id INT PRIMARY KEY, name VARCHAR(60), department_id INT);
         INSERT INTO dev_role VALUES (10,'Sales',10),(20,'Accounting',20),(30,'Shared',NULL);
         CREATE TABLE dev_user_role (
           user_id INT, role_id INT, assigned_by INT NOT NULL, assigned_at DATETIME NOT NULL, PRIMARY KEY (user_id,role_id));
         CREATE TABLE dev_event (id BIGINT AUTO_INCREMENT PRIMARY KEY, type VARCHAR(64) NOT NULL,
           data JSON NOT NULL, actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40));
         CREATE TABLE dev_audit_log (
           id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT NOT NULL, action VARCHAR(20) NOT NULL,
           entity VARCHAR(50) NOT NULL, entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT, occurred_at DATETIME(3) NOT NULL);
         CREATE TABLE dev_collaborator (
           id INT PRIMARY KEY AUTO_INCREMENT, type ENUM('individual','company') NOT NULL,
           tax_id VARCHAR(15) NOT NULL UNIQUE, legal_name VARCHAR(150) NOT NULL, trade_name VARCHAR(150),
           email VARCHAR(150), phone VARCHAR(20), address VARCHAR(200), postal_code CHAR(5), city VARCHAR(80),
           iban VARCHAR(34), user_id INT UNIQUE, active TINYINT(1) NOT NULL DEFAULT 1,
           created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
           row_version INT NOT NULL DEFAULT 0, FOREIGN KEY (user_id) REFERENCES dev_app_user(id));
         -- Only the columns the user list reads, with the real view's rules.
         CREATE TABLE dev_logistics_application (
           id INT PRIMARY KEY AUTO_INCREMENT, collaborator_id INT NOT NULL,
           service ENUM('driver','pickup_point') NOT NULL,
           status ENUM('pending','approved','rejected','revoked') NOT NULL);
         CREATE TABLE dev_v_sales_agreement (collaborator_id INT NOT NULL, in_force TINYINT(1) NOT NULL);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY, user_id INT, active TINYINT(1) NOT NULL);
         CREATE VIEW dev_v_collaborator AS SELECT c.id, c.user_id, c.active,
           c.active = 1 AND EXISTS(SELECT 1 FROM dev_logistics_application a WHERE a.collaborator_id = c.id
             AND a.service = 'driver' AND a.status = 'approved') AS is_driver,
           c.active = 1 AND EXISTS(SELECT 1 FROM dev_logistics_application a WHERE a.collaborator_id = c.id
             AND a.service = 'pickup_point' AND a.status = 'approved') AS is_pickup_point,
           c.active = 1 AND EXISTS(SELECT 1 FROM dev_v_sales_agreement s WHERE s.collaborator_id = c.id
             AND s.in_force = 1) AS is_seller
           FROM dev_collaborator c;
         CREATE TABLE dev_folder (
           id INT PRIMARY KEY AUTO_INCREMENT, name VARCHAR(150) NOT NULL, parent_folder_id INT, department_id INT,
           owner_id INT NOT NULL, drive_owner_id INT, created_at DATETIME NOT NULL, UNIQUE (parent_folder_id, name));",
    ).execute(&pool).await.unwrap();
    let mut state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    state.events = state.events.with_outbox();
    let mut delivered = state.events.subscribe();

    let create = json!({"email":"NEW@amason.test", "name":"New User", "phone":"5551234",
        "password":"test fixture password", "department_id":10});
    assert_eq!(
        call(
            &state,
            2,
            Method::POST,
            "/api/v1/users",
            Some(create.clone())
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&state, 1, Method::GET, "/api/v1/users/3", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let roles = call(&state, 1, Method::GET, "/api/v1/roles", None).await;
    assert_eq!(roles.status(), StatusCode::OK);
    assert_eq!(
        body(roles).await,
        json!([{"id":10,"name":"Sales","department_id":10}])
    );
    assert_eq!(
        call(&state, 2, Method::GET, "/api/v1/roles", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    // A head of department only sees their own department to pick from.
    let departments = call(&state, 1, Method::GET, "/api/v1/departments", None).await;
    assert_eq!(departments.status(), StatusCode::OK);
    assert_eq!(body(departments).await, json!([{"id":10,"name":"Ventas"}]));
    assert_eq!(
        call(&state, 2, Method::GET, "/api/v1/departments", None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let created = call(
        &state,
        1,
        Method::POST,
        "/api/v1/users",
        Some(create.clone()),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = body(created).await;
    let id = created["id"].as_i64().unwrap() as i32;
    assert_eq!(created["email"], "new@amason.test");
    assert!(created.get("password_hash").is_none());
    assert_eq!(
        authenticate_employee(&pool, "new@amason.test", "test fixture password".into(), 15)
            .await
            .unwrap(),
        Some(id)
    );
    assert_eq!(
        call(&state, 1, Method::POST, "/api/v1/users", Some(create))
            .await
            .status(),
        StatusCode::CONFLICT
    );

    let path = format!("/api/v1/users/{id}");
    let initial = body(call(&state, 1, Method::GET, &path, None).await).await;
    assert_eq!(initial["role_ids"], json!([]));
    let edit = call(
        &state,
        1,
        Method::PATCH,
        &path,
        Some(json!({"name":"Edited", "phone":null})),
    )
    .await;
    assert_eq!(edit.status(), StatusCode::OK);
    assert!(body(edit).await["phone"].is_null());
    assert_eq!(
        call(
            &state,
            1,
            Method::PATCH,
            &path,
            Some(json!({"department_id":20}))
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    for role in [20, 30] {
        assert_eq!(
            call(
                &state,
                1,
                Method::PUT,
                &format!("{path}/roles/{role}"),
                None
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }
    let role = format!("{path}/roles/10");
    for _ in 0..2 {
        assert_eq!(
            call(&state, 1, Method::PUT, &role, None).await.status(),
            StatusCode::NO_CONTENT
        );
    }
    let with_role = body(call(&state, 1, Method::GET, &path, None).await).await;
    assert_eq!(with_role["role_ids"], json!([10]));
    assert_eq!(
        call(&state, 1, Method::DELETE, &role, None).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        body(call(&state, 1, Method::GET, &path, None).await).await["role_ids"],
        json!([])
    );
    // Their private drive, with a folder inside, goes to the head (#427).
    sqlx::query(
        "INSERT INTO dev_folder (id, name, parent_folder_id, owner_id, drive_owner_id, created_at)
         VALUES (100, 'new@amason.test', NULL, ?, ?, UTC_TIMESTAMP()),
                (101, 'Notes', 100, ?, ?, UTC_TIMESTAMP())",
    )
    .bind(id)
    .bind(id)
    .bind(id)
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        call(&state, 1, Method::DELETE, &path, None).await.status(),
        StatusCode::NO_CONTENT
    );
    let handed: Vec<(i32, Option<i32>, String, Option<i32>)> = sqlx::query_as(
        "SELECT id, parent_folder_id, name, drive_owner_id FROM dev_folder ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let head_root = handed
        .iter()
        .find(|folder| folder.2 == "manager@amason.test")
        .unwrap()
        .0;
    assert!(
        handed.contains(&(100, Some(head_root), "Edited".into(), Some(1))),
        "{handed:?}"
    );
    assert!(handed.contains(&(101, Some(100), "Notes".into(), Some(1))));
    assert_eq!(
        call(&state, id, Method::GET, &path, None).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        authenticate_employee(&pool, "new@amason.test", "test fixture password".into(), 15)
            .await
            .unwrap(),
        None
    );
    let filtered = call(
        &state,
        1,
        Method::GET,
        "/api/v1/users?type=employee&department_id=10&active=false",
        None,
    )
    .await;
    assert_eq!(filtered.status(), StatusCode::OK);
    let filtered = body(filtered).await;
    assert_eq!(filtered.as_array().unwrap().len(), 1);
    assert_eq!(filtered[0]["id"], id);
    let outside = call(
        &state,
        1,
        Method::GET,
        "/api/v1/users?department_id=20",
        None,
    )
    .await;
    assert_eq!(outside.status(), StatusCode::OK);
    assert_eq!(body(outside).await, json!([]));
    let invalid = call(&state, 1, Method::GET, "/api/v1/users?type=unknown", None).await;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    for (actor, expected) in [(2, StatusCode::FORBIDDEN), (1, StatusCode::OK)] {
        let response = call(
            &state,
            actor,
            Method::PATCH,
            &path,
            Some(json!({"active":true})),
        )
        .await;
        assert_eq!(response.status(), expected);
    }
    assert_eq!(
        authenticate_employee(&pool, "new@amason.test", "test fixture password".into(), 15)
            .await
            .unwrap(),
        Some(id)
    );

    // Mutations stage events in the same transaction. Repeating an assignment,
    // a forbidden change and editing contact data must not stage revocations.
    let events: Vec<(String, String, String)> =
        sqlx::query_as("SELECT type, CAST(data AS CHAR), actor FROM dev_event ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let subjects = [
        "permissions.changed",
        "permissions.changed",
        "user.disabled",
        "permissions.changed",
    ];
    assert_eq!(events.len(), subjects.len());
    for ((subject, data, actor), expected) in events.iter().zip(subjects) {
        assert_eq!(subject, expected);
        assert_eq!(
            serde_json::from_str::<Value>(data).unwrap(),
            json!({"user_id": id})
        );
        assert_eq!(actor, "manager@amason.test");
        let dispatched = delivered.try_recv().unwrap();
        assert_eq!(
            serde_json::to_value(&dispatched.event).unwrap()["type"],
            expected
        );
    }
    assert!(matches!(
        delivered.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    ));

    let entries: Vec<AuditEntry> = sqlx::query_as(
        "SELECT user_id, action, entity, data_before, data_after FROM dev_audit_log WHERE entity_id = ? ORDER BY id",
    ).bind(id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|(actor, action, entity, _, _)| (*actor, action.as_str(), entity.as_str()))
            .collect::<Vec<_>>(),
        [
            (1, "create", "user"),
            (1, "update", "user"),
            (1, "create", "user_role"),
            (1, "delete", "user_role"),
            (1, "delete", "user"),
            (1, "update", "user")
        ]
    );
    assert!(
        entries
            .iter()
            .flat_map(|(_, _, _, before, after)| before.iter().chain(after))
            .all(|value| !value.contains("password"))
    );

    sqlx::query(
        "INSERT INTO dev_audit_log (user_id, action, entity, entity_id, occurred_at)
                 VALUES (3,'update','user',3,UTC_TIMESTAMP())",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Only the administrator reads the log, and sees every department.
    sqlx::query(
        "INSERT INTO dev_app_user (id, email, password_hash, name, type, created_at, updated_at)
         VALUES (99,'admin@amason.test','unused','Admin','admin',UTC_TIMESTAMP(),UTC_TIMESTAMP())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let departments = call(&state, 99, Method::GET, "/api/v1/departments", None).await;
    assert_eq!(
        body(departments).await,
        json!([{"id":20,"name":"Contabilidad"},{"id":10,"name":"Ventas"}])
    );
    let response = call(
        &state,
        99,
        Method::GET,
        "/api/v1/audit-log?user=1&entity=user&from=2000-01-01T00:00:00Z&limit=2",
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let records = body(response).await;
    let records = records.as_array().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["action"], "update");
    assert_eq!(records[1]["action"], "delete");
    assert!(records.iter().all(|record| record["user_id"] == 1
        && record["user_email"] == "manager@amason.test"
        && record.get("data_after").is_none()));
    let everyone = call(&state, 99, Method::GET, "/api/v1/audit-log?user=3", None).await;
    assert_eq!(body(everyone).await.as_array().unwrap().len(), 1);
    // A head of department or an employee no longer reads it.
    for caller in [1, 2] {
        assert_eq!(
            call(&state, caller, Method::GET, "/api/v1/audit-log", None)
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        call(
            &state,
            99,
            Method::GET,
            "/api/v1/audit-log?from=2026-12-14",
            None
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );

    // Processes started and abandoned are reported by employees, and read by
    // the administrator filtered by block and action.
    for (outcome, block) in [
        ("started", "shipments"),
        ("abandoned", "shipments"),
        ("started", "mail"),
    ] {
        let report = json!({"outcome": outcome, "block": block, "process": "Register shipment"});
        assert_eq!(
            call(
                &state,
                2,
                Method::POST,
                "/api/v1/audit-log/processes",
                Some(report)
            )
            .await
            .status(),
            StatusCode::NO_CONTENT
        );
    }
    let bad = json!({"outcome": "started", "block": "Bad Block", "process": "x"});
    assert_eq!(
        call(
            &state,
            2,
            Method::POST,
            "/api/v1/audit-log/processes",
            Some(bad)
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    let abandoned = call(
        &state,
        99,
        Method::GET,
        "/api/v1/audit-log?entity=shipments&action=abandoned",
        None,
    )
    .await;
    let abandoned = body(abandoned).await;
    assert_eq!(abandoned.as_array().unwrap().len(), 1);
    assert_eq!(abandoned[0]["process"], "Register shipment");
    assert_eq!(abandoned[0]["user_id"], 2);

    // The export answers the same rule and filters, and is audited itself.
    let pdf = call(
        &state,
        99,
        Method::GET,
        "/api/v1/audit-log/export?format=pdf&action=abandoned",
        None,
    )
    .await;
    assert_eq!(pdf.status(), StatusCode::OK);
    assert_eq!(pdf.headers()[header::CONTENT_TYPE], "application/pdf");
    assert!(
        to_bytes(pdf.into_body(), 1 << 20)
            .await
            .unwrap()
            .starts_with(b"%PDF-")
    );
    let exports: Vec<(i32, Option<i64>)> = sqlx::query_as(
        "SELECT user_id, entity_id FROM dev_audit_log WHERE action = 'download' AND entity = 'audit_log' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(exports, vec![(99, None)]);
    for (caller, query, status) in [
        (1, "format=pdf", StatusCode::FORBIDDEN),
        (2, "format=pdf", StatusCode::FORBIDDEN),
        (99, "format=xml", StatusCode::BAD_REQUEST),
        (99, "format=pdf&limit=5", StatusCode::BAD_REQUEST),
    ] {
        let path = format!("/api/v1/audit-log/export?{query}");
        assert_eq!(
            call(&state, caller, Method::GET, &path, None)
                .await
                .status(),
            status
        );
    }

    check_denied_requests(&state).await;

    sqlx::query("ALTER TABLE dev_audit_log ADD CONSTRAINT reject_audit_updates CHECK (action <> 'rollback')")
        .execute(&pool).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER reject_update_audit BEFORE INSERT ON dev_audit_log FOR EACH ROW
        SET NEW.action = IF(NEW.action = 'update', 'rollback', NEW.action)",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        call(
            &state,
            1,
            Method::PATCH,
            &path,
            Some(json!({"name":"Rolled back","active":false}))
        )
        .await
        .status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    // The administrator creates a collaborator user together with its
    // collaborator record; the details are required for this type only.
    sqlx::query(
        "INSERT INTO dev_app_user (id, email, password_hash, name, type, created_at, updated_at)
         VALUES (90,'root@amason.test','unused','Root','admin',UTC_TIMESTAMP(),UTC_TIMESTAMP())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let collaborator = json!({"email":"Shop@amason.test","name":"Ana","password":"test fixture password",
        "type":"collaborator","collaborator":{"type":"company","tax_id":"b-1234 5678","legal_name":"Bar Pepe SL"}});
    let created = call(
        &state,
        90,
        Method::POST,
        "/api/v1/users",
        Some(collaborator.clone()),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = body(created).await;
    let row: (String, String, Option<String>, i32) = sqlx::query_as(
        "SELECT tax_id, legal_name, email, user_id FROM dev_collaborator WHERE user_id = ?",
    )
    .bind(created["id"].as_i64().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "B12345678".into(),
            "Bar Pepe SL".into(),
            Some("shop@amason.test".into()),
            created["id"].as_i64().unwrap() as i32
        )
    );
    let mut without_details = collaborator.clone();
    without_details["email"] = json!("second@amason.test");
    without_details
        .as_object_mut()
        .unwrap()
        .remove("collaborator");
    assert_eq!(
        call(
            &state,
            90,
            Method::POST,
            "/api/v1/users",
            Some(without_details)
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    let mut on_employee = collaborator.clone();
    on_employee["email"] = json!("third@amason.test");
    on_employee["type"] = json!("employee");
    assert_eq!(
        call(&state, 90, Method::POST, "/api/v1/users", Some(on_employee))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    // A taken tax ID refuses the whole request: no user is left behind.
    let mut taken = collaborator.clone();
    taken["email"] = json!("fourth@amason.test");
    let response = call(&state, 90, Method::POST, "/api/v1/users", Some(taken)).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dev_app_user WHERE email = 'fourth@amason.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(left, 0);

    // The screen's tabs: staff, collaborators (by account type or by a
    // service the customer was admitted to) and accounts that are only
    // customers. A pending application or an inactive collaborator does not
    // make a customer a collaborator.
    let shop = created["id"].as_i64().unwrap();
    sqlx::raw_sql(
        "INSERT INTO dev_app_user (id, email, password_hash, name, type, created_at, updated_at) VALUES
           (91,'buyer@amason.test','unused','Buyer','customer',UTC_TIMESTAMP(),UTC_TIMESTAMP()),
           (92,'pending@amason.test','unused','Pending','customer',UTC_TIMESTAMP(),UTC_TIMESTAMP()),
           (93,'driver@amason.test','unused','Driver','customer',UTC_TIMESTAMP(),UTC_TIMESTAMP()),
           (94,'seller@amason.test','unused','Seller','customer',UTC_TIMESTAMP(),UTC_TIMESTAMP()),
           (95,'gone@amason.test','unused','Gone','customer',UTC_TIMESTAMP(),UTC_TIMESTAMP()),
           (96,'point@amason.test','unused','Point','customer',UTC_TIMESTAMP(),UTC_TIMESTAMP()),
           (97,'robot@amason.test','unused','Robot','service',UTC_TIMESTAMP(),UTC_TIMESTAMP());
         INSERT INTO dev_collaborator (id, type, tax_id, legal_name, user_id, active) VALUES
           (92,'individual','X92','Pending',92,1), (93,'individual','X93','Driver',93,1),
           (94,'company','X94','Seller SL',94,1), (95,'individual','X95','Gone',95,0);
         INSERT INTO dev_logistics_application (collaborator_id, service, status) VALUES
           (92,'driver','pending'), (93,'driver','approved'), (93,'pickup_point','rejected'),
           (95,'driver','approved');
         INSERT INTO dev_v_sales_agreement VALUES (94, 1);
         INSERT INTO dev_pickup_point VALUES (1, 96, 1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let group = |name: &'static str| {
        let state = state.clone();
        async move {
            let response = call(
                &state,
                90,
                Method::GET,
                &format!("/api/v1/users?group={name}"),
                None,
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            body(response)
                .await
                .as_array()
                .unwrap()
                .iter()
                .map(|user| (user["id"].as_i64().unwrap(), user["services"].clone()))
                .collect::<Vec<_>>()
        }
    };
    let collaborators = group("collaborators").await;
    let mut expected = vec![
        (shop, json!([])),
        (93, json!(["driver"])),
        (94, json!(["seller"])),
        (96, json!(["pickup_point"])),
    ];
    expected.sort_by_key(|(id, _)| *id);
    assert_eq!(collaborators, expected);
    let customers: Vec<i64> = group("customers")
        .await
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(customers, vec![91, 92, 95]);
    let system: Vec<i64> = group("system")
        .await
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert!(system.contains(&1) && system.contains(&90) && system.contains(&97));
    assert!(
        !system
            .iter()
            .any(|id| *id == shop || (91..=96).contains(id))
    );
    let invalid = call(
        &state,
        90,
        Method::GET,
        "/api/v1/users?group=everyone",
        None,
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

    // The failed request is recorded as a failed procedure of its user.
    let failed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'failed' AND user_id = 1 AND entity = 'users'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(failed, 1);
    let current = body(call(&state, 1, Method::GET, &path, None).await).await;
    assert_eq!(current["name"], "Edited");
    assert_eq!(current["active"], true);
}

/// Every 403 is in the log as `denied`, with the block and the request, and
/// the administrator filters the list and the export by result (#556).
async fn check_denied_requests(state: &AppState) {
    // The worker already tried the log and its export above.
    let denied = call(
        state,
        99,
        Method::GET,
        "/api/v1/audit-log?user=2&entity=audit-log&result=error",
        None,
    )
    .await;
    assert_eq!(denied.status(), StatusCode::OK);
    let denied = body(denied).await;
    let denied: Vec<(&str, &str, Option<i64>)> = denied
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["action"].as_str().unwrap(),
                entry["process"].as_str().unwrap(),
                entry["entity_id"].as_i64(),
            )
        })
        .collect();
    assert_eq!(
        denied,
        [
            ("denied", "GET /api/v1/audit-log/export", None),
            ("denied", "GET /api/v1/audit-log", None),
        ]
    );

    // Errors are refused requests, wrong passwords and failed procedures;
    // everything else is a success.
    let errors = body(
        call(
            state,
            99,
            Method::GET,
            "/api/v1/audit-log?user=2&result=error&limit=100",
            None,
        )
        .await,
    )
    .await;
    let errors = errors.as_array().unwrap();
    assert!(errors.len() >= 2);
    assert!(errors.iter().all(|entry| entry["action"] == "denied"));
    let successes = body(
        call(
            state,
            99,
            Method::GET,
            "/api/v1/audit-log?user=2&result=success&limit=100",
            None,
        )
        .await,
    )
    .await;
    let successes = successes.as_array().unwrap();
    assert!(successes.iter().any(|entry| entry["action"] == "started"));
    assert!(successes.iter().all(|entry| {
        !["denied", "login_failed", "failed"].contains(&entry["action"].as_str().unwrap())
    }));

    // The export holds exactly the filtered rows.
    let csv = call(
        state,
        99,
        Method::GET,
        "/api/v1/audit-log/export?format=csv&user=2&entity=audit-log&result=error",
        None,
    )
    .await;
    assert_eq!(csv.status(), StatusCode::OK);
    let csv =
        String::from_utf8(to_bytes(csv.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    let rows: Vec<&str> = csv.lines().skip(1).collect();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row.contains(";denied;audit-log;;GET /api/v1/audit-log"))
    );
    assert_eq!(
        call(
            state,
            99,
            Method::GET,
            "/api/v1/audit-log?result=maybe",
            None
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );

    // A customer's refused request is not recorded (AUD-03).
    let token = state
        .jwt
        .issue_for(77, Purpose::Access, AccountKind::Customer)
        .unwrap();
    let refused = app(state.clone())
        .oneshot(
            Request::get("/api/v1/audit-log")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    let customer: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_audit_log WHERE user_id = 77")
        .fetch_one(&state.database)
        .await
        .unwrap();
    assert_eq!(customer, 0);
}

async fn call(
    state: &AppState,
    caller: i32,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> axum::response::Response {
    let token = state.jwt.issue(caller, Purpose::Access).unwrap();
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    let body = if let Some(body) = body {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    app(state.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap()
}

async fn body(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
}
