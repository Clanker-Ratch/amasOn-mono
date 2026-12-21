use std::str::FromStr;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use domain::{
    events::{DomainEvent, EventEnvelope, StoredEvent},
    jetstream::{Broker, Environment},
};
use public_api::{catalogue, products};
use serde_json::Value;
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_public_catalogue_test"]
async fn catalogue_uses_only_its_projection_and_ignores_stale_events() {
    let url = std::env::var("PUBLIC_CATALOGUE_TEST_DATABASE_URL").unwrap();
    let options = MySqlConnectOptions::from_str(&url).unwrap();
    let setup = MySqlPoolOptions::new()
        .connect_with(options.clone())
        .await
        .unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&setup)
        .await
        .unwrap();
    assert_eq!(database, "amason_public_catalogue_test");
    assert!(products::check_schema(&setup).await.is_err());

    sqlx::raw_sql(
        "CREATE TABLE dev_product (id INT PRIMARY KEY,collaborator_id INT NULL,reference VARCHAR(40),name VARCHAR(150),
          description TEXT NULL,price_cents INT NULL,vat_rate DECIMAL(5,2),stock INT NULL,weight_g INT NULL,active BOOLEAN);
         INSERT INTO dev_product VALUES
          (1,1,'MUG-1','Taza','Cerámica',1000,21.00,2,100,1),
          (2,2,'MUG-2','Oculto',NULL,1000,21.00,4,50,1),
          (3,1,'BAG-1','Bolsa',NULL,2000,10.00,NULL,200,1);
         CREATE TABLE dev_collaborator (id INT PRIMARY KEY,trade_name VARCHAR(150),legal_name VARCHAR(150),active BOOLEAN);
         INSERT INTO dev_collaborator VALUES (1,'Tienda','Tienda SA',1),(2,NULL,'Otra',1);
         CREATE TABLE dev_sales_agreement (id INT PRIMARY KEY,collaborator_id INT,status VARCHAR(20),accepted_sequence INT,end_date DATE NULL);
         INSERT INTO dev_sales_agreement VALUES (1,1,'agreed',1,NULL),(2,2,'proposed',1,NULL);
         CREATE TABLE dev_sales_negotiation_step (agreement_id INT,sequence INT,start_date DATE);
         INSERT INTO dev_sales_negotiation_step VALUES (1,1,UTC_DATE()),(2,1,UTC_DATE());
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500));
         INSERT INTO dev_setting VALUES ('store.category.1','MUG:Vajilla'),('store.category.2','BAG:Bolsas'),
            ('store.featured_products','3,1,2');
         CREATE TABLE dev_product_translation (product_id INT,language VARCHAR(2),name VARCHAR(150),description TEXT,
            PRIMARY KEY (product_id,language));
         INSERT INTO dev_product_translation VALUES (1,'en','Mug','Ceramic');",
    ).execute(&setup).await.unwrap();
    let migration = include_str!("../../../docs/database/0025_create_store_product_projection.sql");
    sqlx::raw_sql(migration).execute(&setup).await.unwrap();
    assert!(products::check_schema(&setup).await.is_ok());
    sqlx::raw_sql("CREATE USER IF NOT EXISTS 'catalogue_fixture'@'%' IDENTIFIED BY 'fixture-only-285';
        GRANT SELECT,INSERT,UPDATE,DELETE ON amason_public_catalogue_test.dev_store_product TO 'catalogue_fixture'@'%';
        GRANT SELECT ON amason_public_catalogue_test.dev_collaborator TO 'catalogue_fixture'@'%';
        GRANT SELECT ON amason_public_catalogue_test.dev_sales_agreement TO 'catalogue_fixture'@'%';
        GRANT SELECT ON amason_public_catalogue_test.dev_sales_negotiation_step TO 'catalogue_fixture'@'%';
        GRANT SELECT ON amason_public_catalogue_test.dev_setting TO 'catalogue_fixture'@'%';
        GRANT SELECT ON amason_public_catalogue_test.dev_product_translation TO 'catalogue_fixture'@'%';"
    ).execute(&setup).await.unwrap();
    let public = MySqlPoolOptions::new()
        .connect_with(
            options
                .username("catalogue_fixture")
                .password("fixture-only-285"),
        )
        .await
        .unwrap();
    assert!(
        sqlx::query("SELECT id FROM dev_product")
            .execute(&public)
            .await
            .is_err()
    );
    let app = catalogue::routes(public.clone());

    let (status, spanish) = get(&app, "/api/v1/store/products/1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(spanish["name"], "Taza");
    assert_eq!(spanish["seller"], "Tienda");
    assert_eq!(spanish["category"]["name"], "Vajilla");
    assert!(spanish.get("stock").is_none());
    let (_, english) = get(&app, "/api/v1/store/products?q=Mug", Some("en-GB,en;q=0.9")).await;
    assert_eq!(english[0]["name"], "Mug");
    assert_eq!(
        get(&app, "/api/v1/store/products/2", None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, featured) = get(&app, "/api/v1/store/featured", None).await;
    assert_eq!(
        featured
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [3, 1]
    );

    for (event_id, active, price_cents) in [(2, true, 900), (1, true, 999), (2, true, 500)] {
        products::apply(&public, change(event_id, active, price_cents))
            .await
            .unwrap();
    }
    // Migration backfill is repeatable and cannot replace a newer snapshot.
    sqlx::raw_sql(migration).execute(&setup).await.unwrap();
    let (_, updated) = get(&app, "/api/v1/store/products/1", None).await;
    assert_eq!(updated["price_cents"], 900);
    assert_eq!(updated["in_stock"], false);
    products::apply(&public, change(3, false, 900))
        .await
        .unwrap();
    assert_eq!(
        get(&app, "/api/v1/store/products/1", None).await.0,
        StatusCode::NOT_FOUND
    );

    if let Ok(url) = std::env::var("PUBLIC_CATALOGUE_TEST_NATS_URL") {
        let broker = Broker::connect(&url, Environment::Dev).await.unwrap();
        products::start(public.clone(), broker.clone())
            .await
            .unwrap();
        let event = change(4, true, 850);
        broker
            .publish(
                event.id,
                "product.changed",
                serde_json::to_vec(&event).unwrap(),
            )
            .await
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(6), async {
            loop {
                if get(&app, "/api/v1/store/products/1", None).await.1["price_cents"] == 850 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("JetStream catalogue was not populated");
    }
}

fn change(id: u64, active: bool, price_cents: i32) -> StoredEvent {
    StoredEvent {
        id,
        envelope: EventEnvelope::new(
            DomainEvent::ProductChanged {
                product_id: 1,
                collaborator_id: Some(1),
                reference: "MUG-1".into(),
                name: "Taza".into(),
                description: Some("Cerámica".into()),
                price_cents: Some(price_cents),
                vat_rate: "21.00".into(),
                stock: Some(0),
                weight_g: Some(100),
                active,
            },
            None,
            chrono::Utc::now(),
        ),
    }
}

async fn get(app: &Router, path: &str, language: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::builder().uri(path);
    if let Some(language) = language {
        request = request.header("accept-language", language);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
