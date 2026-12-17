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

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_master_test"]
async fn master_data_crud_respects_roles_and_audits_changes() {
    let url = std::env::var("MASTER_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_master_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY,active TINYINT(1),type VARCHAR(20),department_id INT);
         INSERT INTO dev_app_user VALUES (1,1,'admin',NULL),(2,1,'employee',20),(3,1,'employee',30),(4,1,'employee',40);
         CREATE TABLE dev_role (id INT PRIMARY KEY,department_id INT);
         INSERT INTO dev_role VALUES (2,20),(3,30),(4,40);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY(user_id,role_id));
         INSERT INTO dev_user_role VALUES (2,2),(3,3),(4,4);
         CREATE TABLE dev_permission (id INT PRIMARY KEY,code VARCHAR(80),department_id INT);
         INSERT INTO dev_permission VALUES (2,'customers.manage',20),(3,'fleet.manage',30),(4,'settings.manage',40);
         CREATE TABLE dev_role_permission (role_id INT,permission_id INT,PRIMARY KEY(role_id,permission_id));
         INSERT INTO dev_role_permission VALUES (2,2),(3,3),(4,4);
         CREATE TABLE dev_province (code CHAR(2) PRIMARY KEY,name VARCHAR(80) NOT NULL UNIQUE);
         INSERT INTO dev_province VALUES ('28','Madrid'),('29','Málaga');
         CREATE TABLE dev_customer (id INT PRIMARY KEY AUTO_INCREMENT,type ENUM('individual','company') NOT NULL,
           tax_id VARCHAR(15) NOT NULL UNIQUE,name VARCHAR(150) NOT NULL,email VARCHAR(150),phone VARCHAR(20),address VARCHAR(200),
           postal_code CHAR(5),city VARCHAR(80),latitude DECIMAL(9,6),longitude DECIMAL(9,6),
           billing_mode ENUM('immediate','fixed_date') NOT NULL DEFAULT 'immediate',billing_day TINYINT,
           max_installments TINYINT NOT NULL DEFAULT 1,user_id INT UNIQUE,active TINYINT(1) NOT NULL DEFAULT 1,
           created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,row_version INT NOT NULL DEFAULT 0);
         CREATE SQL SECURITY INVOKER VIEW dev_v_customer AS SELECT c.*,p.name AS province
           FROM dev_customer c LEFT JOIN dev_province p ON p.code=LEFT(c.postal_code,2);
         CREATE TABLE dev_vehicle_type (type ENUM('motorbike','van','truck') PRIMARY KEY,required_license ENUM('A','B','C') NOT NULL);
         INSERT INTO dev_vehicle_type VALUES ('motorbike','A'),('van','B'),('truck','C');
         CREATE TABLE dev_vehicle_model (id INT PRIMARY KEY AUTO_INCREMENT,make VARCHAR(80) NOT NULL,model VARCHAR(80) NOT NULL,
           UNIQUE KEY (make,model));
         INSERT INTO dev_vehicle_model VALUES (7,'Mercedes Benz','Sprinter');
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY AUTO_INCREMENT,plate_number VARCHAR(10) NOT NULL UNIQUE,
           type ENUM('motorbike','van','truck') NOT NULL,model_id INT,max_load_kg DECIMAL(7,2) NOT NULL,max_volume_m3 DECIMAL(6,2),
           mileage INT NOT NULL DEFAULT 0,inspection_date DATE,next_service_date DATE,
           status ENUM('active','broken_down','in_workshop','decommissioned') NOT NULL DEFAULT 'active',notes VARCHAR(255),
           row_version INT NOT NULL DEFAULT 0,FOREIGN KEY (model_id) REFERENCES dev_vehicle_model(id),
           FOREIGN KEY (type) REFERENCES dev_vehicle_type(type));
         CREATE SQL SECURITY INVOKER VIEW dev_v_vehicle AS SELECT v.*,m.make,m.model,t.required_license
           FROM dev_vehicle v JOIN dev_vehicle_type t ON t.type=v.type LEFT JOIN dev_vehicle_model m ON m.id=v.model_id;
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150) NOT NULL,type ENUM('own','external') NOT NULL,
           tax_id VARCHAR(15),phone VARCHAR(20),email VARCHAR(150),address VARCHAR(200) NOT NULL,postal_code CHAR(5) NOT NULL,
           city VARCHAR(80) NOT NULL,latitude DECIMAL(9,6) NOT NULL,longitude DECIMAL(9,6) NOT NULL,
           commission_pct DECIMAL(5,2) NOT NULL DEFAULT 0,user_id INT UNIQUE,active TINYINT(1) NOT NULL DEFAULT 1,
           created_by INT NOT NULL,created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,row_version INT NOT NULL DEFAULT 0);
         CREATE TABLE dev_pickup_point_hours (pickup_point_id INT NOT NULL,weekday TINYINT NOT NULL,opens_at TIME NOT NULL,
           closes_at TIME NOT NULL,PRIMARY KEY (pickup_point_id,weekday,opens_at),
           FOREIGN KEY (pickup_point_id) REFERENCES dev_pickup_point(id) ON DELETE CASCADE,
           CHECK (weekday BETWEEN 1 AND 7),CHECK (closes_at>opens_at));
         INSERT INTO dev_app_user VALUES (5,1,'employee',50);
         INSERT INTO dev_role VALUES (5,50);
         INSERT INTO dev_user_role VALUES (5,5);
         INSERT INTO dev_permission VALUES (5,'suppliers.manage',50),(6,'items.manage',50);
         INSERT INTO dev_role_permission VALUES (5,5),(5,6);
         CREATE TABLE dev_supplier (id INT PRIMARY KEY AUTO_INCREMENT,tax_id VARCHAR(15) NOT NULL UNIQUE,
           name VARCHAR(150) NOT NULL,email VARCHAR(150),phone VARCHAR(20),address VARCHAR(200),
           active TINYINT(1) NOT NULL DEFAULT 1,created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
           row_version INT NOT NULL DEFAULT 0);
         CREATE TABLE dev_product (id INT PRIMARY KEY AUTO_INCREMENT,supplier_id INT,reference VARCHAR(40) NOT NULL UNIQUE,
           name VARCHAR(150) NOT NULL,description TEXT,is_own TINYINT(1) NOT NULL DEFAULT 0,price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00,weight_g INT,stock INT,min_stock INT,
           active TINYINT(1) NOT NULL DEFAULT 1,created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
           row_version INT NOT NULL DEFAULT 0,FOREIGN KEY (supplier_id) REFERENCES dev_supplier(id));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,
           data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));",
    ).execute(&pool).await.unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let api = app(state.clone());

    let customers = "/api/v1/customers";
    let customer = json!({"type":"company","name":"Amasón Test","tax_id":"b12345","billing_mode":"immediate","max_installments":1});
    assert_eq!(
        call(&api, &state, 3, "POST", customers, Some(customer.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = call(&api, &state, 2, "POST", customers, Some(customer.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["tax_id"], "B12345");
    assert!(created["address"].is_null());
    assert_eq!(
        call(&api, &state, 2, "POST", customers, Some(customer))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let id = created["id"].as_i64().unwrap();
    let path = format!("{customers}/{id}");
    let (status, updated) = call(
        &api,
        &state,
        2,
        "PATCH",
        &path,
        Some(json!({"phone":"5551234","postal_code":"29001"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["phone"], "5551234");
    assert_eq!(updated["province"], "Málaga");
    assert_eq!(
        call(
            &api,
            &state,
            2,
            "PATCH",
            &path,
            Some(json!({"province":"Madrid"}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    for query in ["Amas%C3%B3n", "B123"] {
        let (_, found) = call(
            &api,
            &state,
            2,
            "GET",
            &format!("{customers}?q={query}"),
            None,
        )
        .await;
        assert_eq!(found[0]["id"], id);
    }
    assert_eq!(
        call(&api, &state, 2, "DELETE", &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 2, "GET", customers, None).await.1,
        json!([])
    );
    assert_eq!(
        call(
            &api,
            &state,
            2,
            "GET",
            &format!("{customers}?include_inactive=true"),
            None
        )
        .await
        .1[0]["active"],
        false
    );

    let vehicles = "/api/v1/vehicles";
    let truck = json!({"type":"truck","plate_number":"1234abc","make_model":"Iveco  Daily 35","max_load_kg":2500.5,
        "mileage":0,"status":"active","inspection_date":"2027-06-01"});
    let (status, created) = call(&api, &state, 3, "POST", vehicles, Some(truck)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["plate_number"], "1234ABC");
    assert_eq!(created["required_license"], "C");
    assert_eq!(created["make_model"], "Iveco Daily 35");
    assert_eq!(created["inspection_date"], "2027-06-01");
    let path = format!("{vehicles}/{}", created["id"].as_i64().unwrap());
    for (plate, make_model, shown) in [
        ("2222bbb", json!("Iveco Daily 35"), json!("Iveco Daily 35")),
        (
            "3333ccc",
            json!("Mercedes Benz Sprinter"),
            json!("Mercedes Benz Sprinter"),
        ),
        ("4444ddd", json!("Vespa"), json!("Vespa")),
        ("5555fff", Value::Null, Value::Null),
    ] {
        let vehicle = json!({"type":"van","plate_number":plate,"make_model":make_model,"max_load_kg":500,
            "mileage":0,"status":"active"});
        let (status, created) = call(&api, &state, 3, "POST", vehicles, Some(vehicle)).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert_eq!(created["make_model"], shown);
        assert_eq!(created["required_license"], "B");
    }
    let models: Vec<(String, String)> =
        sqlx::query_as("SELECT make,model FROM dev_vehicle_model ORDER BY make")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        models
            .iter()
            .map(|(make, model)| (make.as_str(), model.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Iveco", "Daily 35"),
            ("Mercedes Benz", "Sprinter"),
            ("Vespa", "")
        ]
    );
    let (_, listed) = call(&api, &state, 3, "GET", &format!("{vehicles}?q=3333"), None).await;
    assert_eq!(listed[0]["make_model"], "Mercedes Benz Sprinter");
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &path,
            Some(json!({"required_license":"A"}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &path,
            Some(json!({"status":"in_workshop"}))
        )
        .await
        .1["status"],
        "in_workshop"
    );
    assert_eq!(
        call(&api, &state, 3, "DELETE", &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 3, "GET", &path, None).await.1["status"],
        "decommissioned"
    );

    let points = "/api/v1/pickup-points";
    assert_eq!(public_points(&api).await, json!([]));
    let point = json!({"name":"Centro","type":"own","address":"Calle Uno","postal_code":"29001","city":"Málaga",
        "latitude":36.72,"longitude":-4.42,"commission_pct":10,"phone":"123456789",
        "tax_id":"B12345678","email":"private@example.test"});
    assert_eq!(
        call(&api, &state, 4, "POST", points, Some(point.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = call(&api, &state, 1, "POST", points, Some(point)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(created["opening_hours"].is_null());
    let path = format!("{points}/{}", created["id"].as_i64().unwrap());
    let hours = "Mon-Fri 9:00-14:00, Mon-Fri 17:00-20:00, Sat 10:00-14:00";
    for (sent, status) in [
        (json!("9:00-17:00"), StatusCode::BAD_REQUEST),
        (json!("Mon-Fri 9:00-20:00"), StatusCode::OK),
        (json!(hours), StatusCode::OK),
    ] {
        let patch = Some(json!({"opening_hours":sent}));
        assert_eq!(
            call(&api, &state, 4, "PATCH", &path, patch).await.0,
            status,
            "{sent}"
        );
    }
    let (_, listed) = call(&api, &state, 4, "GET", points, None).await;
    assert_eq!(listed[0]["opening_hours"], hours);
    assert_eq!(
        public_points(&api).await,
        json!([{
            "id": created["id"], "name": "Centro", "address": "Calle Uno", "postal_code": "29001",
            "city": "Málaga", "latitude": 36.72, "longitude": -4.42, "opening_hours": hours
        }])
    );
    let stored: (i64, String, String) = sqlx::query_as(
        "SELECT COUNT(*),CAST(MIN(opens_at) AS CHAR),CAST(MAX(closes_at) AS CHAR) FROM dev_pickup_point_hours",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (11, "09:00:00".into(), "20:00:00".into()));
    assert_eq!(
        call(
            &api,
            &state,
            4,
            "PATCH",
            &path,
            Some(json!({"active":false}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 4, "DELETE", &path, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 1, "DELETE", &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(public_points(&api).await, json!([]));
    assert_eq!(
        call(
            &api,
            &state,
            1,
            "PATCH",
            &path,
            Some(json!({"active":true}))
        )
        .await
        .1["active"],
        true
    );

    let point = json!({"name":"Norte","type":"external","address":"Calle Dos","postal_code":"28001","city":"Madrid",
        "latitude":40.41,"longitude":-3.7,"commission_pct":5,"opening_hours":"Sun 10:00-24:00"});
    let (status, created) = call(&api, &state, 1, "POST", points, Some(point)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["opening_hours"], "Sun 10:00-24:00");
    let path = format!("{points}/{}", created["id"].as_i64().unwrap());
    let (_, cleared) = call(
        &api,
        &state,
        4,
        "PATCH",
        &path,
        Some(json!({"opening_hours":null})),
    )
    .await;
    assert!(cleared["opening_hours"].is_null(), "{cleared}");
    let visible = public_points(&api).await;
    assert_eq!(visible[1]["id"], created["id"]);
    assert!(visible[1]["opening_hours"].is_null());

    let audited: Vec<(String, String)> =
        sqlx::query_as("SELECT entity,action FROM dev_audit_log ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        audited
            .iter()
            .map(|(entity, action)| (entity.as_str(), action.as_str()))
            .collect::<Vec<_>>(),
        [
            ("customer", "create"),
            ("customer", "update"),
            ("customer", "delete"),
            ("vehicle", "create"),
            ("vehicle", "create"),
            ("vehicle", "create"),
            ("vehicle", "create"),
            ("vehicle", "create"),
            ("vehicle", "update"),
            ("vehicle", "delete"),
            ("pickup_point", "create"),
            ("pickup_point", "update"),
            ("pickup_point", "update"),
            ("pickup_point", "delete"),
            ("pickup_point", "update"),
            ("pickup_point", "create"),
            ("pickup_point", "update"),
        ]
    );

    let suppliers = "/api/v1/suppliers";
    let items = "/api/v1/items";
    let supplier = json!({"tax_id":"b55112","name":"Embalajes Norte"});
    assert_eq!(
        call(&api, &state, 2, "GET", suppliers, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, supplier) = call(&api, &state, 5, "POST", suppliers, Some(supplier)).await;
    assert_eq!(status, StatusCode::CREATED, "{supplier}");
    let supplier_id = supplier["id"].as_i64().unwrap();
    assert_eq!(
        call(&api, &state, 5, "GET", &format!("{suppliers}?q=B551"), None)
            .await
            .1[0]["id"],
        supplier_id
    );

    let item = json!({"supplier_id":supplier_id,"reference":"box-01","name":"Caja","is_own":true,
        "price_cents":1299,"weight_grams":420,"stock":10});
    let (status, created) = call(&api, &state, 5, "POST", items, Some(item)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["reference"], "BOX-01");
    assert_eq!(created["weight_grams"], 420);
    assert_eq!(created["is_own"], true);
    let item_id = created["id"].as_i64().unwrap();
    let item_path = format!("{items}/{item_id}");
    assert_eq!(
        call(&api, &state, 5, "GET", &format!("{items}?q=BOX-"), None)
            .await
            .1[0]["id"],
        item_id
    );
    assert_eq!(
        call(
            &api,
            &state,
            5,
            "PATCH",
            &item_path,
            Some(json!({"stock":-1}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &api,
            &state,
            5,
            "DELETE",
            &format!("{suppliers}/{supplier_id}"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 5, "GET", suppliers, None).await.1,
        json!([])
    );
    assert_eq!(
        call(
            &api,
            &state,
            5,
            "GET",
            &format!("{suppliers}?include_inactive=true"),
            None
        )
        .await
        .1[0]["active"],
        false
    );
    let (status, updated) = call(
        &api,
        &state,
        5,
        "PATCH",
        &item_path,
        Some(json!({"stock":12,"description":"Caja reciclable"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["stock"], 12);
    assert_eq!(updated["supplier_id"], supplier_id);
    let (status, _) = call(
        &api,
        &state,
        5,
        "POST",
        items,
        Some(json!({"supplier_id":supplier_id,"reference":"box-02","name":"Caja pequeña"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        call(&api, &state, 2, "DELETE", &item_path, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 5, "DELETE", &item_path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(call(&api, &state, 5, "GET", items, None).await.1, json!([]));
    assert_eq!(
        call(&api, &state, 5, "GET", &item_path, None).await.1["active"],
        false
    );

    let catalogue_audit: Vec<(String, String)> = sqlx::query_as(
        "SELECT entity,action FROM dev_audit_log WHERE entity IN ('supplier','item') ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        catalogue_audit
            .iter()
            .map(|(entity, action)| (entity.as_str(), action.as_str()))
            .collect::<Vec<_>>(),
        [
            ("supplier", "create"),
            ("item", "create"),
            ("supplier", "delete"),
            ("item", "update"),
            ("item", "delete")
        ]
    );
}

async fn public_points(api: &Router) -> Value {
    let response = api
        .clone()
        .oneshot(
            Request::get("/api/v1/public/pickup-points")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

async fn call(
    api: &Router,
    state: &AppState,
    id: i32,
    method: &str,
    path: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(
                    "authorization",
                    format!("Bearer {}", state.jwt.issue(id, Purpose::Access).unwrap()),
                )
                .header("content-type", "application/json")
                .body(payload.map_or_else(Body::empty, |value| Body::from(value.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 65536).await.unwrap();
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap()
    };
    (status, value)
}
