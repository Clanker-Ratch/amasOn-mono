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
use sqlx::mysql::MySqlPoolOptions;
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
        "CREATE TABLE DEV_app_user (id INT PRIMARY KEY, email VARCHAR(150), active TINYINT(1), type VARCHAR(20), department_id INT);
         INSERT INTO DEV_app_user VALUES (1,'admin@amason.test',1,'admin',NULL),(2,'accounting@amason.test',1,'employee',20),
           (3,'sales@amason.test',1,'employee',10),(4,'viewer@amason.test',1,'employee',20);
         CREATE TABLE DEV_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO DEV_role VALUES (10,20),(11,NULL);
         CREATE TABLE DEV_user_role (user_id INT,role_id INT,PRIMARY KEY (user_id,role_id));
         INSERT INTO DEV_user_role VALUES (2,10),(3,11),(4,11);
         CREATE TABLE DEV_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,created_at DATETIME);
         CREATE TABLE DEV_folder_permission (folder_id INT,role_id INT,access_level ENUM('view','edit'),PRIMARY KEY(folder_id,role_id));
         CREATE TABLE DEV_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME);
         CREATE TABLE DEV_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));",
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
    assert_eq!(
        call(
            &client,
            &state,
            2,
            "POST",
            "/api/v1/folders",
            "application/json",
            child.to_string()
        )
        .await
        .status(),
        StatusCode::CREATED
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

    let entries: Vec<(i32,String)> = sqlx::query_as("SELECT user_id, action FROM DEV_audit_log WHERE entity='document' AND entity_id=? ORDER BY id")
        .bind(doc_id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        entries,
        [
            (2, "create".into()),
            (4, "download".into()),
            (2, "delete".into())
        ]
    );
    let key: String = sqlx::query_scalar("SELECT file_path FROM DEV_document WHERE id=?")
        .bind(doc_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(Uuid::parse_str(&key).is_ok());
    if !ftp {
        tokio::fs::remove_file(root.join(key)).await.unwrap();
        tokio::fs::remove_dir(root).await.unwrap();
    }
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
