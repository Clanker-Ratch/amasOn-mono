use std::env;

use api::credentials::authenticate_employee;
use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires a disposable MariaDB database named amason_auth_test"]
async fn fifth_failure_locks_an_employee_until_the_lock_expires() {
    let url = env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_auth_test");

    sqlx::query(
        "CREATE TABLE DEV_app_user (
            id INT PRIMARY KEY, email VARCHAR(150) UNIQUE NOT NULL, password_hash VARCHAR(255) NOT NULL,
            type ENUM('admin','employee','collaborator','customer') NOT NULL,
            active TINYINT(1) NOT NULL, failed_attempts TINYINT NOT NULL DEFAULT 0,
            locked_until DATETIME NULL, updated_at DATETIME NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .expect("the database must be empty");

    let salt = SaltString::encode_b64(b"lockout-test-salt").unwrap();
    let hash = Argon2::default()
        .hash_password(b"correct password", &salt)
        .unwrap()
        .to_string();
    let email = "employee@amason.test";
    sqlx::query(
        "INSERT INTO DEV_app_user (id, email, password_hash, type, active, updated_at)
         VALUES (1, ?, ?, 'employee', 1, UTC_TIMESTAMP())",
    )
    .bind(email)
    .bind(hash)
    .execute(&pool)
    .await
    .unwrap();

    for _ in 0..5 {
        assert_eq!(
            authenticate_employee(&pool, email, "wrong password".into(), 15)
                .await
                .unwrap(),
            None
        );
    }

    assert_eq!(
        authenticate_employee(&pool, email, "correct password".into(), 15)
            .await
            .unwrap(),
        None
    );

    sqlx::query(
        "UPDATE DEV_app_user SET locked_until = UTC_TIMESTAMP() - INTERVAL 1 SECOND WHERE id = 1",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        authenticate_employee(&pool, email, "correct password".into(), 15)
            .await
            .unwrap(),
        Some(1)
    );
    let failures: i8 = sqlx::query_scalar("SELECT failed_attempts FROM DEV_app_user WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(failures, 0);
}
