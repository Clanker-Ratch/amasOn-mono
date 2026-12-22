//! The day's routes for the simulator (SIM-02).

use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_orders_test"]
async fn the_simulator_reads_the_confirmed_routes_of_the_day() {
    let url = std::env::var("ORDERS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_orders_test");
    // 1: simulator account (only tracking.positions.send). 2: a service
    // account that can do more. 3: an employee with a normal access token.
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, type VARCHAR(20), active TINYINT(1));
         INSERT INTO dev_app_user VALUES (1,'service',1),(2,'service',1),(3,'admin',1);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,NULL),(2,NULL);
         CREATE TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (1,1),(2,2);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'tracking.positions.send',NULL),(2,'shipments.manage',NULL);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (1,1),(2,1),(2,2);
         CREATE TABLE dev_warehouse (id INT PRIMARY KEY, active TINYINT(1), latitude DECIMAL(9,6), longitude DECIMAL(9,6));
         INSERT INTO dev_warehouse VALUES (1,1,36.700000,-4.450000);
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY, plate_number VARCHAR(10));
         INSERT INTO dev_vehicle VALUES (1,'1111AAA'),(2,'2222BBB'),(3,'3333CCC');
         CREATE TABLE dev_v_route (id INT PRIMARY KEY, vehicle_id INT, route_date DATE, status VARCHAR(20), route_geometry LONGTEXT);
         INSERT INTO dev_v_route VALUES
           (1,1,CURRENT_DATE,'confirmed',NULL),
           (2,2,CURRENT_DATE,'in_progress','{\"type\":\"LineString\",\"coordinates\":[[-4.4,36.7],[-4.3,36.8],[-4.2,36.7]]}'),
           (3,3,CURRENT_DATE,'proposed',NULL);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY, latitude DECIMAL(9,6), longitude DECIMAL(9,6));
         INSERT INTO dev_pickup_point VALUES (1,36.730000,-4.410000);
         CREATE TABLE dev_v_shipment (id INT PRIMARY KEY, destination_latitude DECIMAL(9,6), destination_longitude DECIMAL(9,6),
           sender_latitude DECIMAL(9,6), sender_longitude DECIMAL(9,6));
         INSERT INTO dev_v_shipment VALUES (1,36.720000,-4.420000,NULL,NULL),(2,NULL,NULL,NULL,NULL),
           (3,36.740000,-4.400000,NULL,NULL);
         CREATE TABLE dev_route_stop (id INT PRIMARY KEY, route_id INT, stop_order INT, shipment_id INT, pickup_point_id INT, status VARCHAR(20),
           type VARCHAR(20) NOT NULL DEFAULT 'delivery');
         INSERT INTO dev_route_stop (id,route_id,stop_order,shipment_id,pickup_point_id,status) VALUES (1,1,1,1,NULL,'pending'),(2,1,2,2,NULL,'pending'),
           (3,1,3,3,1,'pending'),(4,1,4,1,NULL,'cancelled');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool);
    let client = app(state.clone());
    let get = |token: String, uri: &'static str| {
        let client = client.clone();
        async move {
            let response = client
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let token = |user, purpose| state.jwt.issue(user, purpose).unwrap();

    let (status, routes) = get(token(1, Purpose::Simulator), "/api/v1/simulator/routes").await;
    assert_eq!(status, StatusCode::OK, "{routes}");
    let routes = routes.as_array().unwrap();
    assert_eq!(routes.len(), 2, "the proposed route is not simulated");
    // The warehouse, then the located stops in order: a shipment without
    // coordinates and a cancelled stop are left out; a pickup point wins.
    assert_eq!(routes[0]["vehicle"], "1111AAA");
    assert_eq!(routes[0]["path_kind"], "stops");
    assert_eq!(
        routes[0]["path"],
        json!([[-4.45, 36.7], [-4.42, 36.72], [-4.41, 36.73]])
    );
    // A stored road geometry is followed as it is.
    assert_eq!(routes[1]["path_kind"], "road");
    assert_eq!(routes[1]["path"].as_array().unwrap().len(), 3);

    // Only the simulator's own token and account are accepted.
    for (token, status) in [
        (token(3, Purpose::Access), StatusCode::UNAUTHORIZED),
        (token(2, Purpose::Simulator), StatusCode::UNAUTHORIZED),
        ("nope".to_owned(), StatusCode::UNAUTHORIZED),
    ] {
        assert_eq!(get(token, "/api/v1/simulator/routes").await.0, status);
    }
    let (status, _) = get(
        token(1, Purpose::Simulator),
        "/api/v1/simulator/routes?date=x",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
