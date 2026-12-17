//! The public store catalogue only shows products for sale (MKT-04).

use api::{AppState, app, jwt::Jwt};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn the_catalogue_only_shows_products_of_sellers_with_an_agreement_in_force() {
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
        "CREATE TEMPORARY TABLE dev_collaborator (
           id INT PRIMARY KEY, legal_name VARCHAR(150) NOT NULL, trade_name VARCHAR(150),
           active TINYINT(1) NOT NULL DEFAULT 1);
         CREATE TEMPORARY TABLE dev_sales_agreement (
           id INT PRIMARY KEY, collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL,
           accepted_sequence INT, end_date DATE);
         CREATE TEMPORARY TABLE dev_sales_negotiation_step (
           agreement_id INT NOT NULL, sequence INT NOT NULL, start_date DATE NOT NULL,
           PRIMARY KEY (agreement_id, sequence));
         CREATE TEMPORARY TABLE dev_product (
           id INT PRIMARY KEY, collaborator_id INT, reference VARCHAR(40) NOT NULL,
           name VARCHAR(150) NOT NULL, description TEXT, price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00, stock INT, active TINYINT(1) NOT NULL DEFAULT 1);
         CREATE TEMPORARY TABLE dev_setting (
           setting_key VARCHAR(80) PRIMARY KEY, setting_value VARCHAR(500) NOT NULL);
         INSERT INTO dev_collaborator VALUES
           (1, 'Cerámicas del Sur SL', 'Barro Fino', 1),
           (2, 'Paco Pérez', NULL, 1),
           (3, 'Suspended SL', NULL, 1),
           (4, 'Future SL', NULL, 1),
           (5, 'Expired SL', NULL, 1),
           (6, 'Negotiating SL', NULL, 1),
           (7, 'Inactive SL', NULL, 0);
         INSERT INTO dev_sales_agreement VALUES
           (1, 1, 'agreed', 1, NULL),
           (2, 2, 'agreed', 2, DATE_ADD(UTC_DATE(), INTERVAL 1 DAY)),
           (3, 3, 'suspended', 1, NULL),
           (4, 4, 'agreed', 1, NULL),
           (5, 5, 'agreed', 1, DATE_SUB(UTC_DATE(), INTERVAL 1 DAY)),
           (6, 6, 'negotiating', NULL, NULL),
           (7, 7, 'agreed', 1, NULL);
         INSERT INTO dev_sales_negotiation_step VALUES
           (1, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY)),
           (2, 1, DATE_ADD(UTC_DATE(), INTERVAL 5 DAY)),
           (2, 2, UTC_DATE()),
           (3, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY)),
           (4, 1, DATE_ADD(UTC_DATE(), INTERVAL 1 DAY)),
           (5, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY)),
           (6, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY)),
           (7, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY));
         INSERT INTO dev_product VALUES
           (1, 1, 'MUG-1', 'Taza de barro', 'Hecha a mano', 1000, 21.00, 4, 1),
           (2, 2, 'BAG-1', 'Bolso 100% piel', NULL, 4500, 21.00, NULL, 1),
           (3, 1, 'MUG-2', 'Plato', 'Juego de taza y plato', 800, 10.00, 0, 1),
           (4, 1, 'OLD-1', 'Taza retirada', NULL, 900, 21.00, 5, 0),
           (5, 1, 'NOP-1', 'Taza sin precio', NULL, NULL, 21.00, 5, 1),
           (6, 3, 'SUS-1', 'Taza suspendida', NULL, 900, 21.00, 5, 1),
           (7, 4, 'FUT-1', 'Taza futura', NULL, 900, 21.00, 5, 1),
           (8, 5, 'EXP-1', 'Taza caducada', NULL, 900, 21.00, 5, 1),
           (9, 6, 'NEG-1', 'Taza en negociación', NULL, 900, 21.00, 5, 1),
           (10, 7, 'INA-1', 'Taza de vendedor inactivo', NULL, 900, 21.00, 5, 1),
           (11, NULL, 'OWN-1', 'Taza propia', NULL, 900, 21.00, 5, 1);
         INSERT INTO dev_setting VALUES
           ('store.featured_products', '3,4,99,1'),
           ('store.category.2', 'MUG:Cerámica'),
           ('store.category.5', 'BAG:Bolsos'),
           ('store.category.9', 'TOY:Juguetes'),
           ('store.category.x', 'BAD:Mal escrita'),
           ('routes.departure_time', '09:00');",
    )
    .execute(&database)
    .await
    .unwrap();
    let api = app(AppState::new(Jwt::new(&[5; 32]).unwrap(), database.clone()));

    let (status, all) = get(&api, "/api/v1/store/products").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids(&all),
        [2, 3, 1],
        "sorted by name, only products for sale"
    );
    assert_eq!(
        all[2],
        json!({"id": 1, "reference": "MUG-1", "name": "Taza de barro", "description": "Hecha a mano",
               "price_cents": 1000, "vat_rate": 21.0, "category": {"id": 2, "name": "Cerámica"},
               "seller": "Barro Fino", "in_stock": true})
    );
    assert_eq!(
        all[0]["seller"], "Paco Pérez",
        "the legal name without a trade name"
    );
    assert_eq!(
        all[0]["in_stock"], true,
        "no stock number means it is not counted"
    );
    assert_eq!(all[1]["in_stock"], false);

    let (_, found) = get(&api, "/api/v1/store/products?q=%20taza%20").await;
    assert_eq!(ids(&found), [3, 1], "name or description, trimmed");
    let (_, found) = get(&api, "/api/v1/store/products?q=TAZA%20DE").await;
    assert_eq!(ids(&found), [1], "case does not matter");
    let (_, found) = get(&api, "/api/v1/store/products?q=100%25").await;
    assert_eq!(ids(&found), [2], "% is a plain character");
    let (_, found) = get(&api, "/api/v1/store/products?q=%25").await;
    assert_eq!(ids(&found), [2]);
    let (_, found) = get(&api, "/api/v1/store/products?q=").await;
    assert_eq!(
        ids(&found),
        [2, 3, 1],
        "an empty search is the whole catalogue"
    );

    let long = "a".repeat(101);
    let (status, body) = get(&api, &format!("/api/v1/store/products?q={long}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "INVALID_REQUEST");
    let (status, _) = get(&api, "/api/v1/store/products?stock=1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, product) = get(&api, "/api/v1/store/products/3").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(product["reference"], "MUG-2");
    assert_eq!(product["vat_rate"], 10.0);
    for id in ["4", "5", "6", "7", "8", "9", "10", "11", "999", "abc", "-1"] {
        let (status, body) = get(&api, &format!("/api/v1/store/products/{id}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "product {id}");
        assert_eq!(body["code"], "NOT_FOUND");
    }

    let (status, featured) = get(&api, "/api/v1/store/featured").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids(&featured),
        [3, 1],
        "in the order of the setting, only products for sale"
    );

    let (status, categories) = get(&api, "/api/v1/store/categories").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        categories,
        json!([{"id": 5, "name": "Bolsos"}, {"id": 2, "name": "Cerámica"},
               {"id": 9, "name": "Juguetes"}]),
        "by name, skipping settings out of format"
    );

    let (_, found) = get(&api, "/api/v1/store/products?category=2").await;
    assert_eq!(ids(&found), [3, 1], "references starting with MUG-");
    let (_, found) = get(&api, "/api/v1/store/products?category=2&q=barro").await;
    assert_eq!(ids(&found), [1], "category and text together");
    let (_, found) = get(&api, "/api/v1/store/products?category=5").await;
    assert_eq!(found[0]["category"], json!({"id": 5, "name": "Bolsos"}));
    let (_, found) = get(&api, "/api/v1/store/products?category=9").await;
    assert_eq!(
        ids(&found),
        Vec::<i64>::new(),
        "a category with nothing for sale"
    );
    let (status, found) = get(&api, "/api/v1/store/products?category=77").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&found), Vec::<i64>::new(), "an unknown category");
    let (status, _) = get(&api, "/api/v1/store/products?category=abc").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    sqlx::raw_sql("DELETE FROM dev_setting")
        .execute(&database)
        .await
        .unwrap();
    let (_, featured) = get(&api, "/api/v1/store/featured").await;
    assert_eq!(
        ids(&featured),
        Vec::<i64>::new(),
        "nothing featured without the setting"
    );
    let (_, categories) = get(&api, "/api/v1/store/categories").await;
    assert_eq!(categories, json!([]));
    let (_, product) = get(&api, "/api/v1/store/products/1").await;
    assert_eq!(
        product["category"],
        Value::Null,
        "no category without the setting"
    );
}

async fn get(api: &Router, uri: &str) -> (StatusCode, Value) {
    let response = api
        .clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

fn ids(products: &Value) -> Vec<i64> {
    products
        .as_array()
        .unwrap()
        .iter()
        .map(|product| product["id"].as_i64().unwrap())
        .collect()
}
