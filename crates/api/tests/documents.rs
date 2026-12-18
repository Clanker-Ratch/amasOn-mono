use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_documents_test"]
async fn documents_are_private_to_folder_roles_and_downloads_are_audited() {
    let url = std::env::var("DOCUMENTS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_documents_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150), active TINYINT(1), type VARCHAR(20), department_id INT, is_department_head TINYINT(1) NOT NULL DEFAULT 0);
         INSERT INTO dev_app_user VALUES (1,'admin@amason.test',1,'admin',NULL,0),(2,'accounting@amason.test',1,'employee',20,1),
           (3,'sales@amason.test',1,'employee',10,0),(4,'viewer@amason.test',1,'employee',20,0),(5,'outsider@amason.test',1,'employee',20,0);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (10,20),(11,NULL),(12,10),(13,NULL);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY (user_id,role_id));
         INSERT INTO dev_user_role VALUES (2,10),(3,11),(4,11),(5,13);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'billing.issue',20),(2,'folders.manage',NULL);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (10,1),(11,1),(10,2);
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,created_at DATETIME,
           UNIQUE(parent_folder_id,name), FOREIGN KEY(parent_folder_id) REFERENCES dev_folder(id) ON DELETE SET NULL);
         CREATE TABLE dev_folder_permission (folder_id INT,role_id INT,access_level ENUM('view','edit'),PRIMARY KEY(folder_id,role_id),
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id) ON DELETE CASCADE);
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME,
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id));
         CREATE TABLE dev_document_permission (document_id INT,role_id INT,access_level ENUM('view','edit') NOT NULL DEFAULT 'view',PRIMARY KEY(document_id,role_id),
           FOREIGN KEY(document_id) REFERENCES dev_document(id) ON DELETE CASCADE, FOREIGN KEY(role_id) REFERENCES dev_role(id));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500) NOT NULL,description VARCHAR(255),updated_by INT,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);",
    ).execute(&pool).await.unwrap();
    let root = std::env::temp_dir().join(format!("amason-documents-{}", Uuid::new_v4()));
    let ftp = std::env::var("DOCUMENTS_TEST_FTP").as_deref() == Ok("1");
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let state = if ftp {
        state.with_configured_document_storage().unwrap()
    } else {
        state.with_document_root(root.clone())
    };
    let client = app(state.clone());

    let request = json!({"name":"Invoices", "department_id":20,"editor_role_id":10});
    let folder = call(
        &client,
        &state,
        1,
        "POST",
        "/api/v1/folders",
        "application/json",
        request.to_string(),
    )
    .await;
    assert_eq!(folder.status(), StatusCode::CREATED);
    let folder_id = json_body(folder).await["id"].as_i64().unwrap();
    let path = format!("/api/v1/folders/{folder_id}");
    assert_eq!(
        call(
            &client,
            &state,
            1,
            "PUT",
            &format!("{path}/permissions/11"),
            "application/json",
            json!({"access_level":"view"}).to_string()
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    let child = json!({"parent_id":folder_id,"name":"Subfolder","editor_role_id":10});
    let child = call(
        &client,
        &state,
        2,
        "POST",
        "/api/v1/folders",
        "application/json",
        child.to_string(),
    )
    .await;
    assert_eq!(child.status(), StatusCode::CREATED);
    let child_id = json_body(child).await["id"].as_i64().unwrap();
    let request = |user, method, uri: String, data: Value| {
        let (client, state) = (client.clone(), state.clone());
        async move {
            call(
                &client,
                &state,
                user,
                method,
                &uri,
                "application/json",
                data.to_string(),
            )
            .await
        }
    };
    assert_eq!(
        request(
            4,
            "POST",
            "/api/v1/folders".into(),
            json!({"parent_id":folder_id,"name":"No access","editor_role_id":10})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(
            2,
            "PUT",
            format!("/api/v1/folders/{child_id}/permissions/11"),
            json!({"access_level":"view"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            4,
            "PUT",
            format!("/api/v1/folders/{child_id}/permissions/11"),
            json!({"access_level":"edit"})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(
            2,
            "PATCH",
            format!("{path}/move"),
            json!({"folder_id":child_id})
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request(2, "DELETE", path.clone(), Value::Null)
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        json_body(
            call(
                &client,
                &state,
                3,
                "GET",
                "/api/v1/folders",
                "",
                String::new()
            )
            .await
        )
        .await,
        json!([])
    );

    let form = format!(
        "--fixture\r\nContent-Disposition: form-data; name=\"folder_id\"\r\n\r\n{folder_id}\r\n--fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"invoice.txt\"\r\nContent-Type: text/plain\r\n\r\nprivate invoice\r\n--fixture--\r\n"
    );
    let content_type = "multipart/form-data; boundary=fixture";
    assert_eq!(
        call(
            &client,
            &state,
            4,
            "POST",
            "/api/v1/documents",
            content_type,
            form.clone()
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    let upload = call(
        &client,
        &state,
        2,
        "POST",
        "/api/v1/documents",
        content_type,
        form,
    )
    .await;
    assert_eq!(upload.status(), StatusCode::CREATED);
    let uploaded = json_body(upload).await;
    assert!(uploaded.get("file_path").is_none());
    assert_eq!(uploaded["name"], "invoice.txt");
    let doc_id = uploaded["id"].as_i64().unwrap();
    let url = format!("/api/v1/documents/{doc_id}/download");
    let move_url = format!("/api/v1/documents/{doc_id}/move");
    for (user, status) in [(4, StatusCode::FORBIDDEN), (2, StatusCode::NO_CONTENT)] {
        assert_eq!(
            request(
                user,
                "PATCH",
                move_url.clone(),
                json!({"folder_id":child_id})
            )
            .await
            .status(),
            status
        );
    }
    assert_eq!(
        call(&client, &state, 3, "GET", &url, "", String::new())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let valid = call(&client, &state, 4, "GET", &url, "", String::new()).await;
    assert_eq!(valid.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(valid.into_body(), 1024).await.unwrap(),
        "private invoice"
    );
    assert_eq!(
        call(
            &client,
            &state,
            2,
            "DELETE",
            &format!("/api/v1/documents/{doc_id}"),
            "",
            String::new()
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&client, &state, 4, "GET", &url, "", String::new())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    let entries: Vec<(i32,String)> = sqlx::query_as("SELECT user_id, action FROM dev_audit_log WHERE entity='document' AND entity_id=? ORDER BY id")
        .bind(doc_id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        entries,
        [
            (2, "create".into()),
            (2, "update".into()),
            (4, "download".into()),
            (2, "delete".into())
        ]
    );
    let key: String = sqlx::query_scalar("SELECT file_path FROM dev_document WHERE id=?")
        .bind(doc_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(Uuid::parse_str(&key).is_ok());
    if !ftp {
        tokio::fs::remove_file(root.join(key)).await.unwrap();
    }

    file_permissions_replace_the_folder_grants(&client, &state, &pool, child_id).await;

    // Delivery notes and invoices: billing.issue, which belongs to department
    // 20, so user 3 (department 10) lacks it although role 11 grants it.
    let invoice = json!({
        "date": "2026-12-16", "tax_rate": 21,
        "customer": {"name": "Ferretería Núñez", "tax_id": "B12345678", "address": "Calle Mayor 1"},
        "lines": [{"description": "Screws", "quantity": 3, "unit_price_cents": 1250}]
    })
    .to_string();
    let post = |id, path: &'static str, body: String| {
        let (client, state) = (client.clone(), state.clone());
        async move { call(&client, &state, id, "POST", path, "application/json", body).await }
    };
    assert_eq!(
        post(3, "/api/v1/invoices", invoice.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    let issued = post(2, "/api/v1/invoices", invoice.clone()).await;
    assert_eq!(issued.status(), StatusCode::CREATED);
    let issued = json_body(issued).await;
    // The API numbers invoices: the 2026 series starts at F26-0000.
    assert_eq!(issued["name"], "Invoice F26-0000.pdf");
    assert_eq!(issued["mime_type"], "application/pdf");
    let typed = invoice.replace(r#""date""#, r#""number":"F-1","date""#);
    assert_eq!(
        post(2, "/api/v1/invoices", typed).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(issued["csv"]["name"], "Invoice F26-0000.csv");
    assert_eq!(issued["csv"]["mime_type"], "text/csv");
    assert_eq!(issued["csv"]["folder_id"], issued["folder_id"]);
    let billing_folder_id = issued["folder_id"].as_i64().unwrap();
    let list_url = format!("/api/v1/folders/{billing_folder_id}/documents");
    let listed = call(&client, &state, 2, "GET", &list_url, "", String::new()).await;
    assert_eq!(listed.status(), StatusCode::OK);
    let listed = json_body(listed).await;
    assert_eq!(listed.as_array().unwrap().len(), 2);
    let next = json_body(post(2, "/api/v1/invoices", invoice.clone()).await).await;
    assert_eq!(next["name"], "Invoice F26-0001.pdf");
    assert!(listed.as_array().unwrap().contains(&issued["csv"]));

    let csv_id = issued["csv"]["id"].as_i64().unwrap();
    let csv_url = format!("/api/v1/documents/{csv_id}/download");
    let csv = call(&client, &state, 2, "GET", &csv_url, "", String::new()).await;
    assert_eq!(csv.status(), StatusCode::OK);
    let csv = to_bytes(csv.into_body(), 1 << 20).await.unwrap();
    assert!(csv.starts_with(b"\xef\xbb\xbfnumber;type;date;"));
    assert!(csv.ends_with(b";;Total;;;45,38\r\n"));
    assert_eq!(
        call(&client, &state, 3, "GET", &csv_url, "", String::new())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let pdf_id = issued["id"].as_i64().unwrap();
    let issued_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_document WHERE name IN ('Invoice F26-0000.pdf','Invoice F26-0000.csv') AND active=1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(issued_count, 2);

    // A surviving CSV on its own still reserves the document number, even if
    // the counter were set back by hand.
    sqlx::query("UPDATE dev_document SET active=0 WHERE id=?")
        .bind(pdf_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM dev_setting WHERE setting_key='invoice_number_2026'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        post(2, "/api/v1/invoices", invoice.clone()).await.status(),
        StatusCode::CONFLICT
    );
    sqlx::query(
        "INSERT INTO dev_setting (setting_key,setting_value) VALUES ('invoice_number_2026','1')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE dev_document SET active=1 WHERE id=?")
        .bind(pdf_id)
        .execute(&pool)
        .await
        .unwrap();

    // A failure inserting the CSV rolls back the PDF record too.
    sqlx::raw_sql(
        "CREATE TRIGGER fixture_fail_csv BEFORE INSERT ON dev_document FOR EACH ROW
         BEGIN
           IF NEW.name = 'Invoice F26-0002.csv' THEN
             SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'fixture rejects CSV';
           END IF;
         END",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        post(2, "/api/v1/invoices", invoice.clone()).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    sqlx::query("DROP TRIGGER fixture_fail_csv")
        .execute(&pool)
        .await
        .unwrap();
    let failed_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_document WHERE name IN ('Invoice F26-0002.pdf','Invoice F26-0002.csv')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(failed_count, 0);
    // The failed invoice gave its number back.
    let after = json_body(post(2, "/api/v1/invoices", invoice.clone()).await).await;
    assert_eq!(after["name"], "Invoice F26-0002.pdf");
    let pdf_url = format!("/api/v1/documents/{pdf_id}/download");
    let pdf = call(&client, &state, 2, "GET", &pdf_url, "", String::new()).await;
    assert_eq!(pdf.status(), StatusCode::OK);
    assert!(
        to_bytes(pdf.into_body(), 1 << 20)
            .await
            .unwrap()
            .starts_with(b"%PDF-")
    );
    // The shared folder is read-only for billing.issue and hidden from the rest.
    let folders = |id| {
        let (client, state) = (client.clone(), state.clone());
        async move {
            json_body(
                call(
                    &client,
                    &state,
                    id,
                    "GET",
                    "/api/v1/folders",
                    "",
                    String::new(),
                )
                .await,
            )
            .await
        }
    };
    let shared = issued["folder_id"].clone();
    assert_eq!(
        request(
            2,
            "PUT",
            format!("/api/v1/folders/{shared}/permissions/11"),
            json!({"access_level":"edit"})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    let head_folders = folders(2).await;
    let billing = head_folders
        .as_array()
        .unwrap()
        .iter()
        .find(|folder| folder["id"] == shared)
        .unwrap();
    assert_eq!(billing["name"], "Invoices");
    assert_eq!(billing["can_edit"], false);
    assert!(
        folders(3)
            .await
            .as_array()
            .unwrap()
            .iter()
            .all(|folder| folder["id"] != shared)
    );
    // The administrator edits every folder of every department.
    let admin_folders = folders(1).await;
    let admin_folders = admin_folders.as_array().unwrap();
    assert_eq!(admin_folders.len(), 3);
    assert!(
        admin_folders
            .iter()
            .all(|folder| folder["can_edit"] == true)
    );

    let note = json!({
        "number": "A-1", "date": "2026-12-16",
        "customer": {"name": "Bodegas Jerez", "tax_id": "B87654321", "address": "Calle Larga 2"},
        "lines": [{"description": "Wine boxes", "quantity": 10}]
    })
    .to_string();
    let note = post(1, "/api/v1/delivery-notes", note).await;
    assert_eq!(note.status(), StatusCode::CREATED);
    let note = json_body(note).await;
    assert_eq!(note["name"], "Delivery note A-1.pdf");
    assert_eq!(note["csv"]["name"], "Delivery note A-1.csv");
    assert_eq!(note["csv"]["folder_id"], note["folder_id"]);

    let issued_entries: Vec<(i32, String)> = sqlx::query_as(
        "SELECT user_id, entity FROM dev_audit_log WHERE entity IN ('invoice','delivery_note') ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        issued_entries,
        [
            (2, "invoice".into()),
            (2, "invoice".into()),
            (2, "invoice".into()),
            (1, "delivery_note".into())
        ]
    );
    let empty = request(
        2,
        "POST",
        "/api/v1/folders".into(),
        json!({"parent_id":folder_id,"name":"Empty folder","editor_role_id":10}),
    )
    .await;
    assert_eq!(empty.status(), StatusCode::CREATED);
    let empty_id = json_body(empty).await["id"].as_i64().unwrap();
    let empty_path = format!("/api/v1/folders/{empty_id}");
    assert_eq!(
        request(
            2,
            "PATCH",
            format!("{empty_path}/move"),
            json!({"folder_id":child_id})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(2, "DELETE", empty_path, Value::Null).await.status(),
        StatusCode::NO_CONTENT
    );
    let folder_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM dev_audit_log WHERE entity='folder' AND entity_id=? ORDER BY id",
    )
    .bind(empty_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(folder_actions, ["create", "update", "delete"]);
    assert_eq!(
        request(
            2,
            "DELETE",
            format!("/api/v1/folders/{child_id}"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    if !ftp {
        tokio::fs::remove_dir_all(root).await.unwrap();
    }
}

/// The folder belongs to department 20: role 10 edits it and role 11 views it.
/// User 2 (role 10) is the head of the department, user 4 has role 11, user 3
/// has role 11 in another department and user 5 only has role 13.
async fn file_permissions_replace_the_folder_grants(
    client: &Router,
    state: &AppState,
    pool: &MySqlPool,
    folder_id: i64,
) {
    let form = format!(
        "--fixture\r\nContent-Disposition: form-data; name=\"folder_id\"\r\n\r\n{folder_id}\r\n--fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"payroll.txt\"\r\nContent-Type: text/plain\r\n\r\npayroll\r\n--fixture--\r\n"
    );
    let upload = call(
        client,
        state,
        2,
        "POST",
        "/api/v1/documents",
        "multipart/form-data; boundary=fixture",
        form,
    )
    .await;
    assert_eq!(upload.status(), StatusCode::CREATED);
    let id = json_body(upload).await["id"].as_i64().unwrap();
    let path = format!("/api/v1/documents/{id}");
    let permissions = format!("{path}/permissions");
    let set = async |user, grants: Value| {
        let body = json!({ "permissions": grants }).to_string();
        call(
            client,
            state,
            user,
            "PUT",
            &permissions,
            "application/json",
            body,
        )
        .await
        .status()
    };
    let get =
        async |user, uri: &str| call(client, state, user, "GET", uri, "", String::new()).await;
    let download = async |user| get(user, &format!("{path}/download")).await.status();
    let listed = async |user| {
        let response = get(user, &format!("/api/v1/folders/{folder_id}/documents")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let documents = json_body(response).await;
        documents
            .as_array()
            .unwrap()
            .iter()
            .any(|document| document["id"] == id)
    };

    // Without its own permissions, the document uses the folder's.
    assert_eq!(json_body(get(2, &permissions).await).await, json!([]));
    assert_eq!(download(4).await, StatusCode::OK);

    // Only the administrator and the head of the department manage them.
    for user in [3, 4] {
        assert_eq!(
            get(user, &permissions).await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(set(user, json!([])).await, StatusCode::FORBIDDEN);
    }
    for (grants, status) in [
        (
            json!([{"role_id":12,"access_level":"view"}]),
            StatusCode::FORBIDDEN,
        ),
        (
            json!([{"role_id":99,"access_level":"view"}]),
            StatusCode::NOT_FOUND,
        ),
        (
            json!([{"role_id":10,"access_level":"view"},{"role_id":10,"access_level":"edit"}]),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!([{"role_id":10,"access_level":"none"}]),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        assert_eq!(set(2, grants).await, status);
    }
    assert_eq!(json_body(get(1, &permissions).await).await, json!([]));

    // Its own permissions replace the folder's, except for the administrator.
    let only_head = json!([{"role_id":10,"access_level":"view"}]);
    assert_eq!(set(2, only_head.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(set(2, only_head.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(json_body(get(2, &permissions).await).await, only_head);
    for (user, visible) in [(1, true), (2, true), (4, false)] {
        assert_eq!(listed(user).await, visible);
        let status = if visible {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(download(user).await, status);
    }

    // They never open a document whose folder the employee cannot view.
    let shared = json!([
        {"role_id":10,"access_level":"view"},
        {"role_id":11,"access_level":"edit"},
        {"role_id":13,"access_level":"edit"}
    ]);
    assert_eq!(set(1, shared.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(json_body(get(1, &permissions).await).await, shared);
    assert_eq!(download(4).await, StatusCode::OK);
    for user in [3, 5] {
        assert_eq!(download(user).await, StatusCode::NOT_FOUND);
    }

    // Deleting depends on the folder: role 11 only views it, although it may
    // edit the document, and role 10 edits it, although it only views this one.
    let delete = async |user| {
        call(client, state, user, "DELETE", &path, "", String::new())
            .await
            .status()
    };
    assert_eq!(delete(4).await, StatusCode::FORBIDDEN);

    // An empty list returns the document to the permissions of the folder.
    assert_eq!(set(2, only_head).await, StatusCode::NO_CONTENT);
    assert_eq!(download(4).await, StatusCode::NOT_FOUND);
    assert_eq!(set(2, json!([])).await, StatusCode::NO_CONTENT);
    assert_eq!(download(4).await, StatusCode::OK);

    assert_eq!(set(2, shared).await, StatusCode::NO_CONTENT);
    assert_eq!(delete(2).await, StatusCode::NO_CONTENT);
    assert_eq!(get(2, &permissions).await.status(), StatusCode::NOT_FOUND);

    let entries: Vec<(i32, String, bool, bool)> = sqlx::query_as(
        "SELECT user_id, action, data_before IS NULL, data_after IS NULL FROM dev_audit_log
         WHERE entity='document_permission' AND entity_id=? ORDER BY id",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        [
            (2, "create".into(), true, false),
            (1, "update".into(), false, false),
            (2, "update".into(), false, false),
            (2, "delete".into(), false, true),
            (2, "create".into(), true, false),
        ]
    );
}

async fn call(
    client: &Router,
    state: &AppState,
    id: i32,
    method: &str,
    path: &str,
    mime: &str,
    body: String,
) -> axum::response::Response {
    client
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(
                    "authorization",
                    format!("Bearer {}", state.jwt.issue(id, Purpose::Access).unwrap()),
                )
                .header("content-type", mime)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn json_body(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
}
