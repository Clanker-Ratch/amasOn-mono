//! An approved driver application makes an outside driver whatever the
//! account type: a customer that applied from the web stays a customer.

use api::credentials::approved_driver;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn an_approved_customer_or_collaborator_is_an_outside_driver() {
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
           id INT PRIMARY KEY, type VARCHAR(20) NOT NULL, active TINYINT(1) NOT NULL);
         INSERT INTO dev_app_user VALUES
           (1, 'collaborator', 1), (2, 'customer', 1), (3, 'customer', 1),
           (4, 'customer', 0), (5, 'employee', 1);
         CREATE TEMPORARY TABLE dev_v_collaborator (
           user_id INT, active TINYINT(1) NOT NULL, is_driver INT NOT NULL);
         INSERT INTO dev_v_collaborator VALUES
           (1, 1, 1), (2, 1, 1), (3, 1, 0), (4, 1, 1), (5, 1, 1);",
    )
    .execute(&database)
    .await
    .unwrap();

    for (user_id, expected) in [
        (1, true),  // collaborator with an approved application
        (2, true),  // customer with an approved application
        (3, false), // customer whose application is not approved
        (4, false), // deactivated account
        (5, false), // employees drive through `routes.drive`
        (6, false), // no account
    ] {
        assert_eq!(
            approved_driver(&database, user_id).await.unwrap(),
            expected,
            "user {user_id}"
        );
    }
}
