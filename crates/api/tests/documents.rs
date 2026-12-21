use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use files_service::DocumentStorage;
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
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,drive_owner_id INT,created_at DATETIME,trashed_at DATETIME,trashed_by INT,
           UNIQUE(parent_folder_id,name), FOREIGN KEY(parent_folder_id) REFERENCES dev_folder(id) ON DELETE SET NULL);
         CREATE TABLE dev_folder_permission (folder_id INT,role_id INT,access_level ENUM('view','edit','owner'),PRIMARY KEY(folder_id,role_id),
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id) ON DELETE CASCADE);
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME,trashed_at DATETIME,trashed_by INT,
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id));
         CREATE TABLE dev_document_permission (document_id INT,role_id INT,access_level ENUM('view','edit','owner') NOT NULL DEFAULT 'view',PRIMARY KEY(document_id,role_id),
           FOREIGN KEY(document_id) REFERENCES dev_document(id) ON DELETE CASCADE, FOREIGN KEY(role_id) REFERENCES dev_role(id));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500) NOT NULL,description VARCHAR(255),updated_by INT,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);
         ALTER TABLE dev_app_user ADD name VARCHAR(80) NOT NULL DEFAULT 'Test', ADD last_name VARCHAR(120);
         UPDATE dev_app_user SET name = 'Sara', last_name = 'Sales' WHERE id = 3;
         ALTER TABLE dev_role ADD name VARCHAR(80) NOT NULL DEFAULT 'Role';
         CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(80));
         INSERT INTO dev_department VALUES (10,'Sales'),(20,'Accounting');
         CREATE TABLE dev_folder_grant (id INT PRIMARY KEY AUTO_INCREMENT, folder_id INT NOT NULL, scope ENUM('user','department','company') NOT NULL,
           user_id INT, department_id INT, access_level ENUM('view','edit','owner') NOT NULL DEFAULT 'view',
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id) ON DELETE CASCADE);
         CREATE TABLE dev_document_grant (id INT PRIMARY KEY AUTO_INCREMENT, document_id INT NOT NULL, scope ENUM('user','department','company') NOT NULL,
           user_id INT, department_id INT, access_level ENUM('view','edit','owner') NOT NULL DEFAULT 'view',
           FOREIGN KEY(document_id) REFERENCES dev_document(id) ON DELETE CASCADE);",
    ).execute(&pool).await.unwrap();
    let root = std::env::temp_dir().join(format!("amason-documents-{}", Uuid::new_v4()));
    let ftp = std::env::var("DOCUMENTS_TEST_FTP").as_deref() == Ok("1");
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let state = if ftp {
        state.with_configured_document_storage().unwrap()
    } else {
        state.with_document_root(root.clone())
    };
    // Private objects have no document row. Both disk and FTPS can still determine
    // the actual file size and read it within the usual storage limit.
    let private = Uuid::new_v4();
    state
        .document_storage
        .store(private, b"private fixture")
        .await
        .unwrap();
    assert_eq!(
        state.document_storage.read_private(private).await.unwrap(),
        b"private fixture"
    );
    state.document_storage.remove(private).await.unwrap();
    assert_eq!(
        state.document_storage.read_private(private).await,
        Err(files_service::StorageError::NotFound)
    );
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
    // The edit grant does not let the head rename or trash the administrator's folder.
    assert_eq!(
        request(2, "PATCH", path.clone(), json!({"name":"Forbidden rename"}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(2, "DELETE", path.clone(), Value::Null)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    // Owner grants restore control of the whole subtree.
    assert_eq!(
        request(
            1,
            "PUT",
            format!("{path}/permissions/10"),
            json!({"access_level":"owner"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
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
    // Deleting a folder with content moves it to the trash, where whoever
    // trashed it can restore it (#427).
    assert_eq!(
        request(2, "DELETE", path.clone(), Value::Null)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let trash = json_body(request(2, "GET", "/api/v1/trash".into(), Value::Null).await).await;
    assert_eq!(trash["folders"][0]["id"].as_i64(), Some(folder_id));
    assert_eq!(
        request(2, "GET", format!("{path}/documents"), Value::Null)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            4,
            "POST",
            format!("/api/v1/trash/folders/{folder_id}/restore"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            2,
            "POST",
            format!("/api/v1/trash/folders/{folder_id}/restore"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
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
        .await
        .as_array()
        .unwrap()
        .iter()
        .filter(|folder| folder["drive"] != "mine")
        .count(),
        0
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
    owner_permissions(&client, &state).await;
    people_departments_and_the_company_open_folders_and_files(&client, &state, &pool, child_id)
        .await;
    access_rules_list_every_grant_with_its_source(&client, &state, &pool).await;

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
    // Their own private drive is listed too and is left out here.
    let admin_folders = folders(1).await;
    let admin_folders: Vec<_> = admin_folders
        .as_array()
        .unwrap()
        .iter()
        .filter(|folder| folder["drive"] != "mine")
        .collect();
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
        StatusCode::NO_CONTENT
    );
    if !ftp {
        tokio::fs::remove_dir_all(root).await.unwrap();
    }
}

/// The folder belongs to department 20: role 10 edits it and role 11 views it.
/// User 2 (role 10) is the head of the department, user 4 has role 11, user 3
/// has role 11 in another department and user 5 only has role 13.
/// Verifies all three levels for role grants and for individual file grants.
async fn owner_permissions(client: &Router, state: &AppState) {
    let send = async |user, method: &str, path: String, data: Value| {
        call(
            client,
            state,
            user,
            method,
            &path,
            "application/json",
            data.to_string(),
        )
        .await
    };
    let created = send(
        1,
        "POST",
        "/api/v1/folders".into(),
        json!({"name":"Permission test","department_id":20,"editor_role_id":10}),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let folder = json_body(created).await["id"].as_i64().unwrap();
    let path = format!("/api/v1/folders/{folder}");
    let grants = format!("{path}/grants");
    let initial = json!({"grants":[
        {"type":"role","id":10,"access_level":"edit"},
        {"type":"role","id":11,"access_level":"view"},
        {"type":"user","id":3,"access_level":"edit"}
    ]});
    assert_eq!(
        send(1, "PUT", grants.clone(), initial.clone())
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let escalation = json!({"grants":[{"type":"user","id":3,"access_level":"owner"}]});
    assert_eq!(
        send(3, "PUT", grants.clone(), escalation).await.status(),
        StatusCode::FORBIDDEN
    );
    let upload = async |user, folder, name: &str| {
        let form = format!(
            "--fixture\r\nContent-Disposition: form-data; name=\"folder_id\"\r\n\r\n{folder}\r\n--fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/plain\r\n\r\nfixture\r\n--fixture--\r\n"
        );
        call(
            client,
            state,
            user,
            "POST",
            "/api/v1/documents",
            "multipart/form-data; boundary=fixture",
            form,
        )
        .await
    };
    assert_eq!(
        upload(4, folder, "denied.txt").await.status(),
        StatusCode::FORBIDDEN
    );
    let foreign = upload(1, folder, "administrator.txt").await;
    assert_eq!(foreign.status(), StatusCode::CREATED);
    let foreign_id = json_body(foreign).await["id"].as_i64().unwrap();
    let foreign_path = format!("/api/v1/documents/{foreign_id}");
    assert_eq!(
        send(4, "GET", format!("{foreign_path}/download"), Value::Null)
            .await
            .status(),
        StatusCode::OK
    );
    for user in [2, 3, 4] {
        assert_eq!(
            send(
                user,
                "PATCH",
                foreign_path.clone(),
                json!({"name":"wrong.txt"})
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(user, "DELETE", foreign_path.clone(), Value::Null)
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let denied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM dev_audit_log WHERE action='denied' AND user_id=2 AND JSON_UNQUOTE(JSON_EXTRACT(data_after,'$.process'))=?)")
        .bind(format!("DELETE {foreign_path}")).fetch_one(&state.database).await.unwrap();
    assert!(denied, "the forbidden deletion is in the audit log");
    let own = upload(2, folder, "own.txt").await;
    assert_eq!(own.status(), StatusCode::CREATED);
    let own_id = json_body(own).await["id"].as_i64().unwrap();
    let own_path = format!("/api/v1/documents/{own_id}");
    assert_eq!(
        send(
            2,
            "PATCH",
            own_path.clone(),
            json!({"name":"owned-renamed.txt"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(2, "DELETE", own_path, Value::Null).await.status(),
        StatusCode::NO_CONTENT
    );
    let sub = send(
        3,
        "POST",
        "/api/v1/folders".into(),
        json!({"name":"Owned folder","parent_id":folder}),
    )
    .await;
    assert_eq!(sub.status(), StatusCode::CREATED);
    let sub_id = json_body(sub).await["id"].as_i64().unwrap();
    let sub_path = format!("/api/v1/folders/{sub_id}");
    assert_eq!(
        send(
            3,
            "PATCH",
            sub_path.clone(),
            json!({"name":"Owned folder renamed"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        upload(1, sub_id, "foreign-child.txt").await.status(),
        StatusCode::CREATED
    );
    assert_eq!(
        send(3, "DELETE", sub_path.clone(), Value::Null)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            3,
            "PATCH",
            format!("{sub_path}/move"),
            json!({"folder_id":folder})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // A file-specific owner can rename and delete another person's file, even
    // with only view access on its enclosing folder. Both APIs preserve owner.
    let document_permissions = format!("{foreign_path}/permissions");
    let role_owner = json!({"permissions":[{"role_id":11,"access_level":"owner"}]});
    assert_eq!(
        send(1, "PUT", document_permissions.clone(), role_owner)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let stored = json_body(send(1, "GET", document_permissions, Value::Null).await).await;
    assert_eq!(stored[0]["access_level"], "owner");
    assert_eq!(
        send(
            4,
            "PATCH",
            foreign_path.clone(),
            json!({"name":"role-owner.txt"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    let file_grants = format!("{foreign_path}/grants");
    let scoped_owner = json!({"grants":[{"type":"user","id":4,"access_level":"owner"}]});
    assert_eq!(
        send(1, "PUT", file_grants.clone(), scoped_owner)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let stored = json_body(send(1, "GET", file_grants, Value::Null).await).await;
    assert_eq!(stored[0]["access_level"], "owner");
    assert_eq!(
        send(
            4,
            "PATCH",
            foreign_path.clone(),
            json!({"name":"delegated.txt"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(4, "DELETE", foreign_path, Value::Null).await.status(),
        StatusCode::NO_CONTENT
    );
    let folder_owner = json!({"grants":[{"type":"role","id":10,"access_level":"owner"},{"type":"user","id":3,"access_level":"owner"}]});
    assert_eq!(
        send(1, "PUT", grants.clone(), folder_owner).await.status(),
        StatusCode::NO_CONTENT
    );
    let stored = json_body(send(1, "GET", grants, Value::Null).await).await;
    assert_eq!(stored[0]["access_level"], "owner");
    assert_eq!(stored[1]["access_level"], "owner");
    assert_eq!(
        send(
            3,
            "PATCH",
            path.clone(),
            json!({"name":"Delegated folder owner"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(
            2,
            "PATCH",
            sub_path.clone(),
            json!({"name":"Owner can rename"})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(2, "DELETE", sub_path, Value::Null).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(2, "DELETE", path, Value::Null).await.status(),
        StatusCode::NO_CONTENT
    );
}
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

    // As in Google Drive, a file shared on its own also opens for those who
    // cannot open its folder (#427): users 3 and 5 hold roles 11 and 13.
    let shared = json!([
        {"role_id":10,"access_level":"view"},
        {"role_id":11,"access_level":"edit"},
        {"role_id":13,"access_level":"edit"}
    ]);
    assert_eq!(set(1, shared.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(json_body(get(1, &permissions).await).await, shared);
    assert_eq!(download(4).await, StatusCode::OK);
    for user in [3, 5] {
        assert_eq!(download(user).await, StatusCode::OK);
        let shared_with_me = json_body(get(user, "/api/v1/documents/shared").await).await;
        assert_eq!(shared_with_me[0]["id"].as_i64(), Some(id));
    }

    // The editor role cannot delete a file owned by another user; the inherited owner role can.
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

/// Grants of #406 on the same folder of department 20. User 3 belongs to
/// department 10 and sees nothing there through role 11; user 5 has only
/// role 13, which the folder does not name.
async fn people_departments_and_the_company_open_folders_and_files(
    client: &Router,
    state: &AppState,
    pool: &MySqlPool,
    folder_id: i64,
) {
    let send = async |user, method: &str, path: String, body: Value| {
        call(
            client,
            state,
            user,
            method,
            &path,
            "application/json",
            body.to_string(),
        )
        .await
    };
    let folder_grants = format!("/api/v1/folders/{folder_id}/grants");
    let visible = async |user| -> Option<bool> {
        let folders =
            json_body(send(user, "GET", "/api/v1/folders".into(), Value::Null).await).await;
        folders
            .as_array()
            .unwrap()
            .iter()
            .find(|folder| folder["id"].as_i64() == Some(folder_id))
            .map(|folder| folder["can_edit"].as_bool().unwrap())
    };

    let listed = json_body(send(1, "GET", folder_grants.clone(), Value::Null).await).await;
    let roles: Vec<(String, i64, String)> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|grant| {
            (
                grant["type"].as_str().unwrap().to_owned(),
                grant["id"].as_i64().unwrap(),
                grant["access_level"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        roles,
        [
            ("role".into(), 10, "edit".into()),
            ("role".into(), 11, "view".into())
        ]
    );
    assert_eq!(visible(3).await, None);
    assert_eq!(visible(5).await, None);

    let keep = json!([
        {"type":"role","id":10,"access_level":"edit"},
        {"type":"role","id":11,"access_level":"view"},
    ]);
    let with = |extra: Value| {
        let mut list = keep.as_array().unwrap().clone();
        list.extend(extra.as_array().unwrap().iter().cloned());
        json!({ "grants": list })
    };

    // One person of another department.
    let person = with(json!([{"type":"user","id":3,"access_level":"view"}]));
    assert_eq!(
        send(2, "PUT", folder_grants.clone(), person).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(visible(3).await, Some(false));
    let named = json_body(send(2, "GET", folder_grants.clone(), Value::Null).await).await;
    assert_eq!(named[2]["name"], "Sara Sales");
    assert_eq!(named[2]["email"], "sales@amason.test");

    // Any department, by whoever may share it; not by someone who only views it.
    let sales = with(json!([{"type":"department","id":10,"access_level":"edit"}]));
    assert_eq!(
        send(4, "PUT", folder_grants.clone(), sales.clone())
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(2, "PUT", folder_grants.clone(), sales).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(visible(3).await, Some(true));
    assert_eq!(visible(5).await, None);

    // The whole company.
    let company = with(json!([{"type":"company","id":null,"access_level":"view"}]));
    assert_eq!(
        send(2, "PUT", folder_grants.clone(), company)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(visible(5).await, Some(false));
    assert_eq!(visible(3).await, Some(false));

    // Bad lists are refused with their own status and change nothing.
    let before = json_body(send(2, "GET", folder_grants.clone(), Value::Null).await).await;
    for (body, status) in [
        (
            with(
                json!([{"type":"company","access_level":"view"},{"type":"company","access_level":"edit"}]),
            ),
            StatusCode::BAD_REQUEST,
        ),
        (
            with(json!([{"type":"user","id":999,"access_level":"view"}])),
            StatusCode::NOT_FOUND,
        ),
        (
            with(json!([{"type":"user","access_level":"view"}])),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let response = send(2, "PUT", folder_grants.clone(), body).await;
        assert_eq!(response.status(), status);
    }
    assert_eq!(
        json_body(send(2, "GET", folder_grants.clone(), Value::Null).await).await,
        before
    );
    assert_eq!(
        send(4, "GET", folder_grants.clone(), Value::Null)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );

    // A file of its own: only user 4, although the company sees the folder.
    let form = format!(
        "--fixture\r\nContent-Disposition: form-data; name=\"folder_id\"\r\n\r\n{folder_id}\r\n--fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"bonus.txt\"\r\nContent-Type: text/plain\r\n\r\nbonus\r\n--fixture--\r\n"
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
    let download = async |user| {
        send(
            user,
            "GET",
            format!("/api/v1/documents/{id}/download"),
            Value::Null,
        )
        .await
        .status()
    };
    assert_eq!(download(5).await, StatusCode::OK);
    let only_four = json!({"grants":[{"type":"user","id":4,"access_level":"view"}]});
    assert_eq!(
        send(
            2,
            "PUT",
            format!("/api/v1/documents/{id}/grants"),
            only_four
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(download(5).await, StatusCode::NOT_FOUND);
    assert_eq!(download(4).await, StatusCode::OK);
    assert_eq!(
        send(
            2,
            "PUT",
            format!("/api/v1/documents/{id}/grants"),
            json!({"grants":[]})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(download(5).await, StatusCode::OK);

    // People search, for those who set permissions.
    let found = json_body(
        send(
            2,
            "GET",
            "/api/v1/documents/people?q=Sara".into(),
            Value::Null,
        )
        .await,
    )
    .await;
    assert_eq!(found[0]["email"], "sales@amason.test");
    assert_eq!(found[0]["department"], "Sales");
    assert_eq!(
        send(
            4,
            "GET",
            "/api/v1/documents/people?q=Sara".into(),
            Value::Null
        )
        .await
        .status(),
        StatusCode::OK
    );

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM dev_audit_log WHERE entity='folder_grant' AND entity_id=? ORDER BY id",
    )
    .bind(folder_id)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(actions, ["update", "update", "update"]);

    private_drives_work_like_google_drive(client, state, &send).await;
}

/// #427: user 4's private drive, invisible to the administrator, shared
/// with user 3 folder by folder, and its trash.
async fn private_drives_work_like_google_drive<F, R>(client: &Router, state: &AppState, send: &F)
where
    F: Fn(i32, &'static str, String, Value) -> R,
    R: std::future::Future<Output = axum::response::Response>,
{
    let folders = async |user| -> Vec<Value> {
        json_body(send(user, "GET", "/api/v1/folders".into(), Value::Null).await)
            .await
            .as_array()
            .unwrap()
            .clone()
    };
    let mine = folders(4).await;
    let root = mine
        .iter()
        .find(|folder| folder["drive"] == "mine" && folder["parent_id"].is_null())
        .unwrap();
    assert_eq!(root["can_edit"], true);
    let root = root["id"].as_i64().unwrap();

    // Anyone creates folders in their drive, without folders.manage.
    let created = send(
        4,
        "POST",
        "/api/v1/folders".into(),
        json!({"parent_id":root,"name":"Projects"}),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let projects = json_body(created).await["id"].as_i64().unwrap();
    let twice = send(
        4,
        "POST",
        "/api/v1/folders".into(),
        json!({"parent_id":root,"name":"Projects"}),
    )
    .await;
    assert_eq!(twice.status(), StatusCode::CONFLICT);
    assert_eq!(json_body(twice).await["code"], "FOLDER_NAME_CONFLICT");
    let inner = send(
        4,
        "POST",
        "/api/v1/folders".into(),
        json!({"parent_id":projects,"name":"2027"}),
    )
    .await;
    let inner = json_body(inner).await["id"].as_i64().unwrap();
    let form = format!(
        "--fixture\r\nContent-Disposition: form-data; name=\"folder_id\"\r\n\r\n{inner}\r\n--fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"plan.txt\"\r\nContent-Type: text/plain\r\n\r\nplan\r\n--fixture--\r\n"
    );
    let upload = call(
        client,
        state,
        4,
        "POST",
        "/api/v1/documents",
        "multipart/form-data; boundary=fixture",
        form,
    )
    .await;
    assert_eq!(upload.status(), StatusCode::CREATED);
    let file = json_body(upload).await["id"].as_i64().unwrap();
    let download = async |user| {
        send(
            user,
            "GET",
            format!("/api/v1/documents/{file}/download"),
            Value::Null,
        )
        .await
        .status()
    };

    // Not even the administrator sees it.
    let ids = |list: &[Value]| -> Vec<i64> {
        list.iter()
            .map(|folder| folder["id"].as_i64().unwrap())
            .collect()
    };
    for user in [1, 3] {
        let seen = ids(&folders(user).await);
        assert!(!seen.contains(&root) && !seen.contains(&projects) && !seen.contains(&inner));
        assert_eq!(download(user).await, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        send(
            1,
            "DELETE",
            format!("/api/v1/folders/{projects}"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    // Knowing a private folder ID cannot be used to install an owner role.
    assert_eq!(
        send(
            1,
            "PUT",
            format!("/api/v1/folders/{projects}/permissions/11"),
            json!({"access_level":"owner"})
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(
            1,
            "PUT",
            format!("/api/v1/documents/{file}/permissions"),
            json!({"permissions":[{"role_id":11,"access_level":"owner"}]})
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    // Shared with user 3, the folder and everything inside it open for them.
    let grants = json!({"grants":[{"type":"user","id":3,"access_level":"view"}]});
    assert_eq!(
        send(
            4,
            "PUT",
            format!("/api/v1/folders/{projects}/grants"),
            grants
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    let theirs = folders(3).await;
    let shared = theirs
        .iter()
        .find(|folder| folder["id"].as_i64() == Some(projects))
        .unwrap();
    assert_eq!(shared["drive"], "other");
    assert_eq!(shared["can_edit"], false);
    assert!(ids(&theirs).contains(&inner));
    assert_eq!(download(3).await, StatusCode::OK);
    assert_eq!(download(1).await, StatusCode::NOT_FOUND);
    // The administrator only receives the level that was shared from a private drive.
    let folder_grants = format!("/api/v1/folders/{projects}/grants");
    let shared_with_admin = json!({"grants":[{"type":"user","id":3,"access_level":"view"},{"type":"user","id":1,"access_level":"view"}]});
    assert_eq!(
        send(4, "PUT", folder_grants.clone(), shared_with_admin)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(download(1).await, StatusCode::OK);
    assert_eq!(
        send(
            1,
            "PATCH",
            format!("/api/v1/documents/{file}"),
            json!({"name":"forbidden.txt"})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            1,
            "DELETE",
            format!("/api/v1/folders/{projects}"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            4,
            "PUT",
            folder_grants,
            json!({"grants":[{"type":"user","id":3,"access_level":"view"}]})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );

    // Viewing is not enough to share it further or to trash it.
    assert_eq!(
        send(
            3,
            "GET",
            format!("/api/v1/folders/{projects}/grants"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            3,
            "DELETE",
            format!("/api/v1/documents/{file}"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // The trash: trashed, it disappears for everyone; restored, it is back.
    assert_eq!(
        send(4, "DELETE", format!("/api/v1/folders/{root}"), Value::Null)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            4,
            "DELETE",
            format!("/api/v1/documents/{file}"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(download(3).await, StatusCode::NOT_FOUND);
    let trash = json_body(send(4, "GET", "/api/v1/trash".into(), Value::Null).await).await;
    let trashed = trash["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"].as_i64() == Some(file))
        .unwrap();
    assert_eq!(trashed["name"], "plan.txt");
    assert_eq!(
        send(
            4,
            "POST",
            format!("/api/v1/trash/documents/{file}/restore"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(download(3).await, StatusCode::OK);
    assert_eq!(
        send(
            4,
            "DELETE",
            format!("/api/v1/folders/{projects}"),
            Value::Null
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert!(!ids(&folders(3).await).contains(&inner));
    assert_eq!(download(3).await, StatusCode::NOT_FOUND);
}

/// #558: the administrator reads the file rules of a role or a person, each
/// grant with where it comes from, and the person's mailbox.
async fn access_rules_list_every_grant_with_its_source(
    client: &Router,
    state: &AppState,
    pool: &sqlx::MySqlPool,
) {
    sqlx::raw_sql(
        "UPDATE dev_role SET name = 'Auditors' WHERE id = 13;
         INSERT INTO dev_folder (id, name, parent_folder_id, owner_id, drive_owner_id, created_at) VALUES
           (900, 'Rules', NULL, 1, NULL, NOW()), (901, 'Inner', 900, 1, NULL, NOW()),
           (902, 'Old', 900, 1, NULL, NOW()), (903, 'Drive of 5', NULL, 5, 5, NOW());
         UPDATE dev_folder SET trashed_at = NOW() WHERE id = 902;
         INSERT INTO dev_folder_permission VALUES (900, 13, 'view'), (902, 13, 'edit');
         INSERT INTO dev_folder_grant (folder_id, scope, user_id, department_id, access_level) VALUES
           (901, 'user', 5, NULL, 'edit'), (901, 'department', NULL, 10, 'view');
         INSERT INTO dev_document (id, folder_id, name, file_path, mime_type, size_bytes, owner_id, active, created_at, updated_at)
           VALUES (950, 901, 'plan.pdf', 'x', 'application/pdf', 1, 1, 1, NOW(), NOW());
         INSERT INTO dev_document_permission VALUES (950, 13, 'edit');
         INSERT INTO dev_document_grant (document_id, scope, user_id, department_id, access_level)
           VALUES (950, 'department', NULL, 20, 'view');",
    )
    .execute(pool)
    .await
    .unwrap();
    let get = |user, query: &str| {
        let uri = format!("/api/v1/access-rules?{query}");
        async move {
            let response = call(
                client,
                state,
                user,
                "GET",
                &uri,
                "application/json",
                String::new(),
            )
            .await;
            let status = response.status();
            let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null),
            )
        }
    };
    // Only the fixture's own rows, so earlier checks do not change the result.
    let mine = |rules: &Value, key: &str| -> Vec<Value> {
        rules[key]
            .as_array()
            .unwrap()
            .iter()
            .filter(|rule| rule["id"].as_i64().unwrap() >= 900)
            .map(|rule| {
                json!([
                    rule["path"],
                    rule["name"],
                    rule["access_level"],
                    rule["via"],
                    rule["role_name"]
                ])
            })
            .collect()
    };

    let (status, role) = get(1, "role=13").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(role["holder"]["type"], "role");
    assert_eq!(role["holder"]["name"], "Auditors");
    // No mail server in this test: the member has no mailbox to show.
    assert_eq!(
        role["holder"]["members"],
        json!([{"id": 5, "email": "outsider@amason.test", "mailbox": null}])
    );
    // A folder in the trash is not listed.
    assert_eq!(
        mine(&role, "folders"),
        [json!(["Rules", null, "view", "role", "Auditors"])]
    );
    assert_eq!(
        mine(&role, "documents"),
        [json!([
            "Rules/Inner",
            "plan.pdf",
            "edit",
            "role",
            "Auditors"
        ])]
    );

    let (status, user) = get(1, "user=5").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(user["holder"]["type"], "user");
    assert_eq!(
        user["holder"]["roles"],
        json!([{"id": 13, "name": "Auditors"}])
    );
    assert_eq!(
        user["holder"]["department"],
        json!({"id": 20, "name": "Accounting"})
    );
    assert_eq!(user["holder"]["administrator"], false);
    // Department 10 is not theirs, so its grant is not listed.
    assert_eq!(
        mine(&user, "folders"),
        [
            json!(["Drive of 5", null, "owner", "drive", null]),
            json!(["Rules", null, "view", "role", "Auditors"]),
            json!(["Rules/Inner", null, "edit", "user", null]),
        ]
    );
    assert_eq!(
        mine(&user, "documents"),
        [
            json!(["Rules/Inner", "plan.pdf", "view", "department", null]),
            json!(["Rules/Inner", "plan.pdf", "edit", "role", "Auditors"]),
        ]
    );

    for (caller, query, expected) in [
        (3, "user=5", StatusCode::FORBIDDEN),
        (1, "role=13&user=5", StatusCode::BAD_REQUEST),
        (1, "", StatusCode::BAD_REQUEST),
        (1, "role=9999", StatusCode::NOT_FOUND),
        (1, "user=9999", StatusCode::NOT_FOUND),
    ] {
        assert_eq!(get(caller, query).await.0, expected, "{query}");
    }
    sqlx::raw_sql(
        "DELETE FROM dev_document_grant WHERE document_id = 950;
         DELETE FROM dev_document_permission WHERE document_id = 950;
         DELETE FROM dev_document WHERE id = 950;
         DELETE FROM dev_folder_grant WHERE folder_id = 901;
         DELETE FROM dev_folder WHERE id IN (901, 902, 903);
         DELETE FROM dev_folder WHERE id = 900;",
    )
    .execute(pool)
    .await
    .unwrap();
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
