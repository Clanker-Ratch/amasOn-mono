//! The documents' FTP server (#548), driven by a real FTP client against a
//! disposable database, as FileZilla or curl would use it.

use std::time::Duration;

use api::ftp::{FtpConfig, server};
use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
use files_service::Storage;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use suppaftp::tokio::AsyncFtpStream;
use suppaftp::types::FileType;
use tokio::net::TcpListener;
use uuid::Uuid;

const PASSWORD: &str = "correct password";

async fn schema(pool: &MySqlPool) {
    let salt = SaltString::encode_b64(b"ftp-test-salt").unwrap();
    let hash = Argon2::default()
        .hash_password(PASSWORD.as_bytes(), &salt)
        .unwrap()
        .to_string();
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150) UNIQUE, password_hash VARCHAR(255) NOT NULL DEFAULT '',
            name VARCHAR(80) NOT NULL DEFAULT 'Test', last_name VARCHAR(120),
            type ENUM('admin','employee','collaborator','customer','service') NOT NULL, department_id INT,
            is_department_head TINYINT(1) NOT NULL DEFAULT 0, active TINYINT(1) NOT NULL,
            failed_attempts TINYINT NOT NULL DEFAULT 0, locked_until DATETIME NULL, updated_at DATETIME NULL);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT, name VARCHAR(80) NOT NULL DEFAULT 'Role');
         CREATE TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT, name VARCHAR(150), parent_folder_id INT, department_id INT,
           customer_id INT, owner_id INT, drive_owner_id INT, created_at DATETIME, trashed_at DATETIME, trashed_by INT,
           UNIQUE(parent_folder_id, name));
         CREATE TABLE dev_folder_permission (folder_id INT, role_id INT, access_level ENUM('view','edit','owner'), PRIMARY KEY(folder_id, role_id));
         CREATE TABLE dev_folder_grant (id INT PRIMARY KEY AUTO_INCREMENT, folder_id INT NOT NULL, scope ENUM('user','department','company') NOT NULL,
           user_id INT, department_id INT, access_level ENUM('view','edit','owner') NOT NULL DEFAULT 'view');
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT, folder_id INT, name VARCHAR(255), file_path VARCHAR(255),
           mime_type VARCHAR(100), size_bytes BIGINT, owner_id INT, active TINYINT(1), created_at DATETIME, updated_at DATETIME,
           trashed_at DATETIME, trashed_by INT);
         CREATE TABLE dev_document_permission (document_id INT, role_id INT, access_level ENUM('view','edit','owner') NOT NULL DEFAULT 'view',
           PRIMARY KEY(document_id, role_id));
         CREATE TABLE dev_document_grant (id INT PRIMARY KEY AUTO_INCREMENT, document_id INT NOT NULL, scope ENUM('user','department','company') NOT NULL,
           user_id INT, department_id INT, access_level ENUM('view','edit','owner') NOT NULL DEFAULT 'view');
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT NOT NULL, action VARCHAR(20), entity VARCHAR(50),
           entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT, occurred_at DATETIME(3),
           -- As in the real schema: an entry written on another connection while
           -- the user's row is locked waits for that lock (the dev hang of #548).
           FOREIGN KEY (user_id) REFERENCES dev_app_user (id));
         INSERT INTO dev_role VALUES (10, 20, 'Accounting editors'), (11, NULL, 'Readers');
         INSERT INTO dev_folder (id, name, department_id, owner_id, created_at) VALUES (1, 'Accounting', 20, 1, UTC_TIMESTAMP());
         INSERT INTO dev_folder_permission VALUES (1, 10, 'edit'), (1, 11, 'view');",
    )
    .execute(pool)
    .await
    .unwrap();
    for (id, email, kind, department, role) in [
        (1, "admin@amason.com", "admin", None, None),
        (2, "editor@amason.com", "employee", Some(20), Some(10)),
        (3, "viewer@amason.com", "employee", Some(20), Some(11)),
        (4, "nobody@amason.com", "employee", Some(30), None),
    ] {
        sqlx::query(
            "INSERT INTO dev_app_user (id, email, password_hash, type, department_id, active) VALUES (?, ?, ?, ?, ?, 1)",
        )
        .bind(id)
        .bind(email)
        .bind(&hash)
        .bind(kind)
        .bind(department)
        .execute(pool)
        .await
        .unwrap();
        if let Some(role) = role {
            sqlx::query("INSERT INTO dev_user_role VALUES (?, ?)")
                .bind(id)
                .bind(role)
                .execute(pool)
                .await
                .unwrap();
        }
    }
}

async fn connect(address: &str, user: &str) -> AsyncFtpStream {
    let mut ftp = AsyncFtpStream::connect(address).await.unwrap();
    ftp.login(user, PASSWORD).await.unwrap();
    ftp.transfer_type(FileType::Binary).await.unwrap();
    ftp
}

async fn upload(ftp: &mut AsyncFtpStream, path: &str, bytes: &[u8]) -> bool {
    let mut reader = bytes;
    ftp.put_file(path, &mut reader).await.is_ok()
}

async fn download(ftp: &mut AsyncFtpStream, path: &str) -> Option<Vec<u8>> {
    ftp.retr(path, |mut stream| {
        Box::pin(async move {
            let mut bytes = Vec::new();
            tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut bytes)
                .await
                .map_err(suppaftp::FtpError::ConnectionError)?;
            Ok((bytes, stream))
        })
    })
    .await
    .ok()
}

/// The names in a listing (the last field of each `LIST` line).
async fn names(ftp: &mut AsyncFtpStream, path: &str) -> Vec<String> {
    let mut names: Vec<String> = ftp
        .list(Some(path))
        .await
        .unwrap()
        .iter()
        .filter_map(|line| line.parse::<suppaftp::list::File>().ok())
        .map(|file| file.name().to_owned())
        .collect();
    names.sort();
    names
}

async fn count(pool: &MySqlPool, query: &str) -> i64 {
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_ftp_test"]
async fn employees_see_and_change_only_what_their_level_allows() {
    let url = std::env::var("FTP_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_ftp_test");
    schema(&pool).await;

    let root = std::env::temp_dir().join(format!("amason-ftp-{}", Uuid::new_v4()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let config = FtpConfig {
        bind: address.clone(),
        passive_ports: 41000..=41049,
        passive_host: Some("127.0.0.1".to_owned()),
        tls: None,
    };
    let ftp_server = server(pool.clone(), Storage::local(root.clone()), &config).unwrap();
    tokio::spawn(async move { ftp_server.listen_with_listener(listener).await });
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Nobody gets in without a valid account; a known account's failure counts.
    let mut anonymous = AsyncFtpStream::connect(&address).await.unwrap();
    assert!(
        anonymous
            .login("anonymous", "guest@example.com")
            .await
            .is_err()
    );
    let mut wrong = AsyncFtpStream::connect(&address).await.unwrap();
    assert!(wrong.login("editor", "wrong password").await.is_err());
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM dev_audit_log WHERE user_id = 2 AND action = 'login_failed'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT failed_attempts FROM dev_app_user WHERE id = 2"
        )
        .await,
        1
    );

    // The administrator puts a file in the shared drive. Staff log in with
    // their user name, as in the web.
    let mut admin = connect(&address, "admin").await;
    assert!(upload(&mut admin, "/Accounting/budget.xlsx", b"budget").await);
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM dev_document WHERE name = 'budget.xlsx' AND owner_id = 1 AND folder_id = 1").await,
        1,
        "the file is in Documents, as if uploaded from the web"
    );

    // Read: lists and downloads, nothing else.
    let mut viewer = connect(&address, "viewer@amason.com").await;
    assert_eq!(
        names(&mut viewer, "/").await,
        ["Accounting", "Shared with me", "viewer@amason.com"]
    );
    assert_eq!(names(&mut viewer, "/Accounting").await, ["budget.xlsx"]);
    assert_eq!(
        download(&mut viewer, "/Accounting/budget.xlsx")
            .await
            .as_deref(),
        Some(&b"budget"[..])
    );
    assert!(!upload(&mut viewer, "/Accounting/notes.txt", b"x").await);
    assert!(viewer.mkdir("/Accounting/Mine").await.is_err());
    assert!(viewer.rm("/Accounting/budget.xlsx").await.is_err());

    // Write: adds files and folders, changes only its own.
    let mut editor = connect(&address, "editor").await;
    assert!(upload(&mut editor, "/Accounting/invoice.pdf", b"%PDF").await);
    editor.mkdir("/Accounting/2026").await.unwrap();
    editor
        .rename("/Accounting/invoice.pdf", "/Accounting/2026/invoice-1.pdf")
        .await
        .unwrap();
    assert_eq!(
        names(&mut editor, "/Accounting/2026").await,
        ["invoice-1.pdf"]
    );
    assert!(
        editor.rm("/Accounting/budget.xlsx").await.is_err(),
        "not its file"
    );
    assert!(
        editor
            .rename("/Accounting/budget.xlsx", "/Accounting/old.xlsx")
            .await
            .is_err()
    );
    assert!(
        !upload(&mut editor, "/Accounting/budget.xlsx", b"overwritten").await,
        "nor overwrite it"
    );
    editor.rm("/Accounting/2026/invoice-1.pdf").await.unwrap();
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM dev_document WHERE name = 'invoice-1.pdf' AND trashed_at IS NOT NULL").await,
        1,
        "deleting moves to the trash, as in the web"
    );

    // The private drive is the user's alone.
    assert!(upload(&mut editor, "/editor@amason.com/private.txt", b"mine").await);
    assert!(
        names(&mut viewer, "/")
            .await
            .iter()
            .all(|n| n != "editor@amason.com")
    );
    assert!(
        download(&mut viewer, "/editor@amason.com/private.txt")
            .await
            .is_none()
    );
    let mut nobody = connect(&address, "nobody").await;
    assert_eq!(
        names(&mut nobody, "/").await,
        ["Shared with me", "nobody@amason.com"]
    );

    // The administrator owns the shared drive: renames and deletes anything.
    admin
        .rename("/Accounting/2026", "/Accounting/Year 2026")
        .await
        .unwrap();
    admin.rm("/Accounting/budget.xlsx").await.unwrap();
    admin.rmdir("/Accounting/Year 2026").await.unwrap();
    assert!(admin.rmdir("/Accounting").await.is_err(), "a drive stays");

    // Paths never leave the tree.
    assert!(download(&mut viewer, "/../../etc/passwd").await.is_none());

    for mut session in [admin, viewer, editor, nobody] {
        session.quit().await.unwrap();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Every step is in the log, the refusals as `denied`.
    for (query, expected) in [
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'login' AND entity = 'user'",
            4,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'logout' AND entity = 'user'",
            4,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'download' AND user_id = 3",
            1,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'denied' AND user_id = 3",
            3,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'denied' AND user_id = 2",
            3,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'read' AND entity = 'folder' AND user_id = 3",
            3,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'create' AND entity = 'folder' AND user_id = 2",
            1,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'update' AND user_id IN (1, 2)",
            2,
        ),
        (
            "SELECT COUNT(*) FROM dev_audit_log WHERE action = 'delete' AND user_id = 1",
            2,
        ),
    ] {
        assert_eq!(count(&pool, query).await, expected, "{query}");
    }
    // The web's three permission levels also apply through an FTP client.
    let mut admin = connect(&address, "admin").await;
    let mut editor = connect(&address, "editor").await;
    let mut viewer = connect(&address, "viewer").await;
    let mut nobody = connect(&address, "nobody").await;
    assert!(upload(&mut admin, "/Accounting/delegated.txt", b"delegated").await);
    sqlx::query("INSERT INTO dev_document_permission SELECT id, 11, 'owner' FROM dev_document WHERE name='delegated.txt'")
        .execute(&pool).await.unwrap();
    viewer
        .rename(
            "/Accounting/delegated.txt",
            "/Accounting/delegated-renamed.txt",
        )
        .await
        .unwrap();
    viewer
        .rm("/Accounting/delegated-renamed.txt")
        .await
        .unwrap();

    assert!(upload(&mut editor, "/Accounting/locked-own.txt", b"original").await);
    sqlx::query("INSERT INTO dev_document_permission SELECT id, 10, 'view' FROM dev_document WHERE name='locked-own.txt'")
        .execute(&pool).await.unwrap();
    assert!(
        editor
            .rename("/Accounting/locked-own.txt", "/Accounting/locked-other.txt")
            .await
            .is_err()
    );
    assert!(editor.rm("/Accounting/locked-own.txt").await.is_err());
    assert!(!upload(&mut editor, "/Accounting/locked-own.txt", b"overwrite").await);
    assert_eq!(
        download(&mut editor, "/Accounting/locked-own.txt")
            .await
            .as_deref(),
        Some(&b"original"[..])
    );

    editor.mkdir("/Accounting/Mixed").await.unwrap();
    assert!(upload(&mut admin, "/Accounting/Mixed/admin.txt", b"admin").await);
    assert!(editor.rmdir("/Accounting/Mixed").await.is_err());
    sqlx::query("INSERT INTO dev_folder_grant (folder_id, scope, user_id, access_level) SELECT id,'user',2,'owner' FROM dev_folder WHERE name='Mixed'")
        .execute(&pool).await.unwrap();
    editor.rmdir("/Accounting/Mixed").await.unwrap();

    // Sharing a private drive as view does not turn the administrator into its owner.
    sqlx::query("INSERT INTO dev_folder_grant (folder_id, scope, user_id, access_level) SELECT id,'user',1,'view' FROM dev_folder WHERE drive_owner_id=2 AND parent_folder_id IS NULL")
        .execute(&pool).await.unwrap();
    assert_eq!(
        download(&mut admin, "/editor@amason.com/private.txt")
            .await
            .as_deref(),
        Some(&b"mine"[..])
    );
    assert!(admin.rm("/editor@amason.com/private.txt").await.is_err());

    // The virtual Shared with me directory remains read-only, as ADR 0012 requires.
    assert!(upload(&mut admin, "/Accounting/standalone.txt", b"shared").await);
    sqlx::query("INSERT INTO dev_document_grant (document_id, scope, user_id, access_level) SELECT id,'user',4,'owner' FROM dev_document WHERE name='standalone.txt'")
        .execute(&pool).await.unwrap();
    assert_eq!(
        download(&mut nobody, "/Shared with me/standalone.txt")
            .await
            .as_deref(),
        Some(&b"shared"[..])
    );
    assert!(nobody.rm("/Shared with me/standalone.txt").await.is_err());
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM dev_audit_log WHERE user_id=4 AND action='denied'"
        )
        .await,
        1
    );
    for mut session in [admin, viewer, editor, nobody] {
        session.quit().await.unwrap();
    }
    let _ = std::fs::remove_dir_all(root);
}
