use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::Value;
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const FORM: &str = "multipart/form-data; boundary=fixture";

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_tickets_test"]
async fn tickets_get_the_next_number_and_land_in_the_claims_folder_of_administration() {
    let url = std::env::var("TICKETS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_tickets_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150), active TINYINT(1), type VARCHAR(20), department_id INT,
           is_department_head TINYINT(1) NOT NULL DEFAULT 0, name VARCHAR(80) NOT NULL DEFAULT 'Test', last_name VARCHAR(120));
         INSERT INTO dev_app_user (id,email,active,type,department_id) VALUES
           (1,'admin@amason.test',1,'admin',NULL),(2,'office@amason.test',1,'employee',30),
           (3,'logistics@amason.test',1,'employee',20),(4,'ana@example.com',1,'customer',NULL);
         CREATE TABLE dev_customer (id INT PRIMARY KEY, user_id INT, active TINYINT(1));
         INSERT INTO dev_customer VALUES (40,4,1);
         CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(80));
         INSERT INTO dev_department VALUES (20,'Logística'),(30,'Administración');
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT, name VARCHAR(80) NOT NULL DEFAULT 'Role');
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY (user_id,role_id));
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,drive_owner_id INT,created_at DATETIME,trashed_at DATETIME,trashed_by INT,
           parent_key INT AS (COALESCE(parent_folder_id, 0)) STORED, UNIQUE(parent_key,name));
         CREATE TABLE dev_folder_permission (folder_id INT,role_id INT,access_level ENUM('view','edit'),PRIMARY KEY(folder_id,role_id));
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME,trashed_at DATETIME,trashed_by INT,
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id));
         CREATE TABLE dev_document_permission (document_id INT,role_id INT,access_level ENUM('view','edit') NOT NULL DEFAULT 'view',PRIMARY KEY(document_id,role_id));
         CREATE TABLE dev_folder_grant (id INT PRIMARY KEY AUTO_INCREMENT, folder_id INT NOT NULL, scope ENUM('user','department','company') NOT NULL,
           user_id INT, department_id INT, access_level ENUM('view','edit') NOT NULL DEFAULT 'view');
         CREATE TABLE dev_document_grant (id INT PRIMARY KEY AUTO_INCREMENT, document_id INT NOT NULL, scope ENUM('user','department','company') NOT NULL,
           user_id INT, department_id INT, access_level ENUM('view','edit') NOT NULL DEFAULT 'view');
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500) NOT NULL,description VARCHAR(255),updated_by INT,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);
         CREATE TABLE dev_event_outbox (id BIGINT PRIMARY KEY AUTO_INCREMENT, event_id CHAR(36), actor_email VARCHAR(150), payload LONGTEXT, created_at DATETIME(3), published_at DATETIME(3));",
    )
    .execute(&pool)
    .await
    .unwrap();
    let root = std::env::temp_dir().join(format!("amason-tickets-{}", Uuid::new_v4()));
    let jwt = Jwt::new(&[1; 32]).unwrap();
    let state = AppState::new(jwt.clone(), pool.clone()).with_document_root(root.clone());
    let client = app(state);
    let token = |id: i32, kind: AccountKind| jwt.issue_for(id, Purpose::Access, kind).unwrap();
    let customer = token(4, AccountKind::Customer);
    let office = token(2, AccountKind::Employee);
    let logistics = token(3, AccountKind::Employee);

    // A customer sends two files with the same name.
    let form = multipart(
        Some("The parcel arrived broken; see the photos."),
        &[("photo.jpg", "one"), ("photo.jpg", "two")],
    );
    let response = send(
        &client,
        &customer,
        "POST",
        "/api/v1/help/tickets",
        FORM,
        form,
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let first = body(response).await;
    assert_eq!(first["number"], 1);
    assert_eq!(first["attachments"], 2);
    assert!(first["created_at"].as_str().unwrap().ends_with("+01:00"));

    // An employee's ticket takes the next number.
    let form = multipart(Some("I cannot open the map"), &[]);
    let response = send(&client, &office, "POST", "/api/v1/help/tickets", FORM, form).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(body(response).await["number"], 2);

    let claims: (i32, Option<i32>, Option<i32>) = sqlx::query_as(
        "SELECT id, parent_folder_id, department_id FROM dev_folder WHERE name = 'Claims'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((claims.1, claims.2), (None, Some(30)));
    let grant: (String, i32, String) = sqlx::query_as(
        "SELECT scope, department_id, access_level FROM dev_folder_grant WHERE folder_id = ?",
    )
    .bind(claims.0)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(grant, ("department".into(), 30, "edit".into()));
    let tickets: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM dev_folder WHERE parent_folder_id = ? AND department_id = 30 ORDER BY id",
    )
    .bind(claims.0)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(tickets, ["1", "2"]);
    let files: Vec<(i32, String)> = sqlx::query_as(
        "SELECT d.id, d.name FROM dev_document d JOIN dev_folder f ON f.id = d.folder_id
         WHERE f.name = '1' ORDER BY d.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let names: Vec<&str> = files.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names, ["ticket-1.csv", "photo.jpg", "photo (2).jpg"]);
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE entity = 'ticket' AND action = 'create'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 2);

    // Administration opens "Claims" and reads the CSV; other departments do not
    // see it, and a customer never reaches Documents.
    let listed = body(
        send(
            &client,
            &office,
            "GET",
            "/api/v1/folders",
            FORM,
            String::new(),
        )
        .await,
    )
    .await;
    assert!(listed.to_string().contains("\"Claims\""));
    let listed = body(
        send(
            &client,
            &logistics,
            "GET",
            "/api/v1/folders",
            FORM,
            String::new(),
        )
        .await,
    )
    .await;
    assert!(!listed.to_string().contains("\"Claims\""));
    let refused = send(
        &client,
        &customer,
        "GET",
        "/api/v1/folders",
        FORM,
        String::new(),
    )
    .await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    let download = format!("/api/v1/documents/{}/download", files[0].0);
    let response = send(&client, &office, "GET", &download, FORM, String::new()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let csv = String::from_utf8(
        to_bytes(response.into_body(), 65536)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(csv.starts_with("\u{feff}ticket;created_at;user;message\r\n1;2026-"));
    assert!(csv.ends_with(";ana@example.com;\"The parcel arrived broken; see the photos.\"\r\n"));
    let photo = format!("/api/v1/documents/{}/download", files[2].0);
    let response = send(&client, &office, "GET", &photo, FORM, String::new()).await;
    assert_eq!(to_bytes(response.into_body(), 64).await.unwrap(), "two");

    // Bad forms create nothing.
    let too_many = [("a.txt", "a"); 6];
    for form in [
        multipart(None, &[("a.txt", "a")]),
        multipart(Some("   "), &[]),
        multipart(Some("Too many"), &too_many),
    ] {
        let response = send(
            &client,
            &customer,
            "POST",
            "/api/v1/help/tickets",
            FORM,
            form,
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let response = send(
        &client,
        "not-a-token",
        "POST",
        "/api/v1/help/tickets",
        FORM,
        multipart(Some("Hello"), &[]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dev_folder WHERE parent_folder_id = ?")
            .bind(claims.0)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 2);

    // A ticket folder in the trash keeps its number taken.
    sqlx::query("UPDATE dev_folder SET trashed_at = UTC_TIMESTAMP() WHERE name = '2'")
        .execute(&pool)
        .await
        .unwrap();
    let response = send(
        &client,
        &customer,
        "POST",
        "/api/v1/help/tickets",
        FORM,
        multipart(Some("Third"), &[]),
    )
    .await;
    assert_eq!(body(response).await["number"], 3);
    let _ = std::fs::remove_dir_all(root);
}

fn multipart(message: Option<&str>, files: &[(&str, &str)]) -> String {
    let mut form = String::new();
    if let Some(message) = message {
        form.push_str(&format!(
            "--fixture\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\n{message}\r\n"
        ));
    }
    for (name, content) in files {
        form.push_str(&format!(
            "--fixture\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\nContent-Type: text/plain\r\n\r\n{content}\r\n"
        ));
    }
    form.push_str("--fixture--\r\n");
    form
}

async fn send(
    client: &Router,
    token: &str,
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
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", mime)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn body(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
}
