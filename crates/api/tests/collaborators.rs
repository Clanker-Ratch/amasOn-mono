//! External mail only goes to registered collaborators (COM-02).

use api::mail::is_collaborator;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn only_active_collaborators_can_receive_external_mail() {
    let url =
        std::env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    // One connection that holds temporary tables, so this test can share the
    // CI database with others and leave nothing behind.
    let database = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_app_user (
           id INT PRIMARY KEY, email VARCHAR(150) NOT NULL, type VARCHAR(20) NOT NULL, active TINYINT(1) NOT NULL);
         INSERT INTO dev_app_user VALUES
           (1, 'driver@partner.test', 'collaborator', 1),
           (2, 'former@partner.test', 'collaborator', 0),
           (3, 'sales@amason.com', 'employee', 1),
           (4, 'buyer@customer.test', 'customer', 1);",
    )
    .execute(&database)
    .await
    .unwrap();

    for (email, expected) in [
        ("driver@partner.test", true),
        ("  Driver@Partner.TEST ", true),
        ("former@partner.test", false),
        ("sales@amason.com", false),
        ("buyer@customer.test", false),
        ("nobody@partner.test", false),
    ] {
        assert_eq!(
            is_collaborator(&database, email).await.unwrap(),
            expected,
            "{email}"
        );
    }
}

#[tokio::test]
async fn a_database_failure_is_an_error_not_a_refusal() {
    let database = MySqlPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(1))
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    assert!(
        is_collaborator(&database, "driver@partner.test")
            .await
            .is_err()
    );
}
