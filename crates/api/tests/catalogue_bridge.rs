use std::time::Duration;

use api::{events::EventBus, store_catalogue_bridge::publish_changes};
use serde_json::Value;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_catalogue_bridge_test"]
async fn bridge_publishes_changes_and_detects_a_deletion_after_restart() {
    let url = std::env::var("CATALOGUE_BRIDGE_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_catalogue_bridge_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_product (id INT PRIMARY KEY,collaborator_id INT NULL,reference VARCHAR(40),name VARCHAR(150),
          description TEXT NULL,price_cents INT NULL,vat_rate DECIMAL(5,2),stock INT NULL,weight_g INT NULL,active BOOLEAN);
         INSERT INTO dev_product VALUES (1,1,'MUG-1','Taza',NULL,1000,21.00,2,100,1);
         CREATE TABLE dev_event (id BIGINT UNSIGNED PRIMARY KEY AUTO_INCREMENT,type VARCHAR(64),data JSON,
             actor VARCHAR(150),occurred_at DATETIME(3),source VARCHAR(40),published_at DATETIME(3));",
    ).execute(&pool).await.unwrap();

    let worker = tokio::spawn(publish_changes(pool.clone(), EventBus::new().with_outbox()));
    let initial = wait_event(&pool, 1).await;
    assert_eq!(initial["vat_rate"], "21.00");
    assert_eq!(initial["stock"], 2);
    sqlx::query("UPDATE dev_product SET stock=1 WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    let updated = wait_event(&pool, 2).await;
    assert_eq!(updated["stock"], 1);
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_event")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
    worker.abort();
    let _ = worker.await;
    sqlx::query("DELETE FROM dev_product WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    let worker = tokio::spawn(publish_changes(pool.clone(), EventBus::new().with_outbox()));
    let removed = wait_event(&pool, 3).await;
    assert_eq!(removed["product_id"], 1);
    assert_eq!(removed["active"], false);
    worker.abort();
    let _ = worker.await;
}

async fn wait_event(pool: &MySqlPool, id: i64) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let row: Option<String> = sqlx::query_scalar(
                "SELECT CAST(data AS CHAR) FROM dev_event WHERE id=? AND type='product.changed'",
            )
            .bind(id)
            .fetch_optional(pool)
            .await
            .unwrap();
            if let Some(row) = row {
                return serde_json::from_str(&row).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("Expected catalogue event")
}
