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
         INSERT INTO dev_app_user VALUES (1,1,'admin',NULL),(2,1,'employee',20),(3,1,'employee',30),(4,1,'employee',40),(5,1,'employee',50);
         CREATE TABLE dev_role (id INT PRIMARY KEY,department_id INT);
         INSERT INTO dev_role VALUES (2,20),(3,30),(4,40),(5,50);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY(user_id,role_id));
         INSERT INTO dev_user_role VALUES (2,2),(3,3),(4,4),(5,5);
         CREATE TABLE dev_permission (id INT PRIMARY KEY,code VARCHAR(80),department_id INT);
         INSERT INTO dev_permission VALUES (2,'customers.manage',20),(3,'fleet.manage',30),(4,'settings.manage',40),(5,'shipments.manage',50);
         CREATE TABLE dev_role_permission (role_id INT,permission_id INT,PRIMARY KEY(role_id,permission_id));
         INSERT INTO dev_role_permission VALUES (2,2),(3,3),(4,4),(5,5);
         CREATE TABLE dev_province (code CHAR(2) PRIMARY KEY,name VARCHAR(80) NOT NULL UNIQUE);
         INSERT INTO dev_province VALUES ('28','Madrid'),('29','Málaga');
         CREATE TABLE dev_customer (id INT PRIMARY KEY AUTO_INCREMENT,type ENUM('individual','company') NOT NULL,
           tax_id VARCHAR(15) NOT NULL UNIQUE,name VARCHAR(150) NOT NULL,email VARCHAR(150),phone VARCHAR(20),address VARCHAR(200),
           postal_code CHAR(5),city VARCHAR(80),latitude DECIMAL(9,6),longitude DECIMAL(9,6),
           billing_mode ENUM('immediate','fixed_date') NOT NULL DEFAULT 'immediate',billing_day TINYINT,
           max_installments TINYINT NOT NULL DEFAULT 1,billing_approved TINYINT(1) NOT NULL DEFAULT 0,user_id INT UNIQUE,active TINYINT(1) NOT NULL DEFAULT 1,
           created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,row_version INT NOT NULL DEFAULT 0);
         CREATE SQL SECURITY INVOKER VIEW dev_v_customer AS SELECT c.*,p.name AS province
           FROM dev_customer c LEFT JOIN dev_province p ON p.code=LEFT(c.postal_code,2);
         CREATE TABLE dev_vehicle_type (type ENUM('motorbike','van','truck','minivan') PRIMARY KEY,required_license ENUM('A','B','C') NOT NULL);
         INSERT INTO dev_vehicle_type VALUES ('motorbike','A'),('van','B'),('truck','C'),('minivan','B');
         CREATE TABLE dev_vehicle_model (id INT PRIMARY KEY AUTO_INCREMENT,make VARCHAR(80) NOT NULL,model VARCHAR(80) NOT NULL,
           UNIQUE KEY (make,model));
         INSERT INTO dev_vehicle_model VALUES (7,'Mercedes Benz','Sprinter');
         CREATE TABLE dev_warehouse (id INT PRIMARY KEY AUTO_INCREMENT, name VARCHAR(150) UNIQUE, address VARCHAR(200),
           postal_code CHAR(5), city VARCHAR(80), latitude DECIMAL(9,6), longitude DECIMAL(9,6), active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_warehouse (id,name,address,postal_code,city) VALUES (1,'Base','Street','29001','Málaga');
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY AUTO_INCREMENT,plate_number VARCHAR(10) NOT NULL UNIQUE,
           type ENUM('motorbike','van','truck','minivan') NOT NULL,warehouse_id INT REFERENCES dev_warehouse(id),model_id INT,max_load_kg DECIMAL(7,2) NOT NULL,max_volume_m3 DECIMAL(6,2),
           mileage INT NOT NULL DEFAULT 0,inspection_date DATE,next_service_date DATE,
           status ENUM('active','broken_down','in_workshop','decommissioned') NOT NULL DEFAULT 'active',notes VARCHAR(255),
           row_version INT NOT NULL DEFAULT 0,FOREIGN KEY (model_id) REFERENCES dev_vehicle_model(id),
           FOREIGN KEY (type) REFERENCES dev_vehicle_type(type));
         CREATE SQL SECURITY INVOKER VIEW dev_v_vehicle AS SELECT v.*,m.make,m.model,t.required_license
           FROM dev_vehicle v JOIN dev_vehicle_type t ON t.type=v.type LEFT JOIN dev_vehicle_model m ON m.id=v.model_id;
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY AUTO_INCREMENT,code VARCHAR(32),name VARCHAR(150) NOT NULL,type ENUM('own','external') NOT NULL,
           tax_id VARCHAR(15),phone VARCHAR(20),email VARCHAR(150),address VARCHAR(200) NOT NULL,postal_code CHAR(5) NOT NULL,
           city VARCHAR(80) NOT NULL,latitude DECIMAL(9,6) NOT NULL,longitude DECIMAL(9,6) NOT NULL,
           commission_pct DECIMAL(5,2) NOT NULL DEFAULT 0,user_id INT UNIQUE,collaborator_id INT,active TINYINT(1) NOT NULL DEFAULT 1,
           created_by INT NOT NULL,created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,row_version INT NOT NULL DEFAULT 0,last_shipment_number INT NOT NULL DEFAULT 0,
           UNIQUE KEY dev_uq_pickup_point_code (code));
         CREATE TABLE dev_shipment (id INT PRIMARY KEY,pickup_point_id INT,suggested_vehicle_id INT,status VARCHAR(20),drop_off_pickup_point_id INT);
         CREATE VIEW dev_v_shipment AS SELECT * FROM dev_shipment;
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY,origin_pickup_point_id INT,destination_pickup_point_id INT,status VARCHAR(20));
         CREATE VIEW dev_v_pickup_point_counters AS SELECT p.id AS pickup_point_id,
           (SELECT COUNT(*) FROM dev_shipment s WHERE s.pickup_point_id=p.id) AS shipments,
           (SELECT COUNT(*) FROM dev_customer_order o WHERE o.destination_pickup_point_id=p.id AND o.status IN ('delivered','received')) AS orders_delivered,
           (SELECT COUNT(*) FROM dev_customer_order o WHERE o.origin_pickup_point_id=p.id AND o.status IN ('shipped','out_for_delivery','delivered','received')) AS orders_picked_up FROM dev_pickup_point p;
         CREATE TABLE dev_route_stop (id INT PRIMARY KEY,pickup_point_id INT,status VARCHAR(20));
         CREATE TABLE dev_vehicle_assignment (id INT PRIMARY KEY,vehicle_id INT);
         CREATE TABLE dev_route (id INT PRIMARY KEY,assignment_id INT,status VARCHAR(20));
         CREATE TABLE dev_pickup_point_hours (pickup_point_id INT NOT NULL,weekday TINYINT NOT NULL,opens_at TIME NOT NULL,
           closes_at TIME NOT NULL,PRIMARY KEY (pickup_point_id,weekday,opens_at),
           FOREIGN KEY (pickup_point_id) REFERENCES dev_pickup_point(id) ON DELETE CASCADE,
           CHECK (weekday BETWEEN 1 AND 7),CHECK (closes_at>opens_at));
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
    // A new company is not approved to pay by invoice until administration
    // does it, and it loses the approval if it becomes an individual.
    assert_eq!(created["billing_approved"], false);
    for (user, change, expected) in [
        (3, json!({"billing_approved":true}), None),
        (5, json!({"billing_approved":true}), None),
        (2, json!({"billing_approved":true}), Some(true)),
        (2, json!({"type":"individual"}), Some(false)),
        (2, json!({"type":"company"}), Some(false)),
    ] {
        let (status, body) = call(&api, &state, user, "PATCH", &path, Some(change)).await;
        match expected {
            Some(approved) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(body["billing_approved"], approved);
            }
            None => assert_eq!(status, StatusCode::FORBIDDEN),
        }
    }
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
    // Logistics (`shipments.manage`) only reads the active customers, with no sensitive fields.
    let (status, listed) = call(&api, &state, 5, "GET", customers, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(
        listed,
        json!([{"id": id, "active": true, "name": "Amasón Test"}])
    );
    // Its search cannot probe the tax id, and it cannot list the inactive ones.
    assert_eq!(
        call(&api, &state, 5, "GET", &format!("{customers}?q=B123"), None)
            .await
            .1,
        json!([])
    );
    // Other departments and any write or single read stay forbidden.
    assert_eq!(
        call(&api, &state, 3, "GET", customers, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 5, "GET", &path, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 5, "POST", customers, Some(json!({"type":"company","name":"X","tax_id":"c1","billing_mode":"immediate","max_installments":1})))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 5, "PATCH", &path, Some(json!({"phone":"1"})))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&api, &state, 5, "DELETE", &path, None).await.0,
        StatusCode::FORBIDDEN
    );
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

    assert_eq!(
        call(
            &api,
            &state,
            5,
            "GET",
            &format!("{customers}?include_inactive=true"),
            None
        )
        .await
        .1,
        json!([])
    );

    let vehicles = "/api/v1/vehicles";
    let truck = json!({"type":"truck","warehouse_id":1,"plate_number":"1234abc","make_model":"Iveco  Daily 35","max_load_kg":2500.5,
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
        let vehicle = json!({"type":"van","warehouse_id":1,"plate_number":plate,"make_model":make_model,"max_load_kg":500,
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
    let point = json!({"name":"Centro","type":"own","code":"P-CENTRO","address":"Calle Uno","postal_code":"29001","city":"Málaga",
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
    assert_eq!(created["code"], "P-CENTRO");
    assert_eq!(created["shipments"], 0);
    assert_eq!(created["orders_delivered"], 0);
    assert_eq!(created["orders_picked_up"], 0);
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
    // The collaborator of a point comes from its application and is only read.
    assert!(listed[0]["collaborator_id"].is_null());
    assert_eq!(
        call(
            &api,
            &state,
            4,
            "PATCH",
            &path,
            Some(json!({"collaborator_id":1}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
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
    assert!(created["code"].as_str().unwrap().starts_with("P-"));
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

    // Refused requests are audited too (`denied`, #556); this checks the changes.
    let audited: Vec<(String, String)> = sqlx::query_as(
        "SELECT entity,action FROM dev_audit_log WHERE action <> 'denied' ORDER BY id",
    )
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
            // The three changes of the approval and the edit.
            ("customer", "update"),
            ("customer", "update"),
            ("customer", "update"),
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

    // Base lifecycle, type validation and deactivation safeguards (#553).
    let warehouses = "/api/v1/warehouses";
    let base = json!({"name":"North base","address":"Street","postal_code":"28001","city":"Madrid","latitude":40.4,"longitude":-3.7});
    assert_eq!(
        call(&api, &state, 2, "POST", warehouses, Some(base.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = call(&api, &state, 3, "POST", warehouses, Some(base.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let base_id = created["id"].as_i64().unwrap();
    let base_path = format!("{warehouses}/{base_id}");
    assert_eq!(
        call(&api, &state, 3, "POST", warehouses, Some(base))
            .await
            .1["code"],
        "DUPLICATE_WAREHOUSE_NAME"
    );
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &base_path,
            Some(json!({"postal_code":"wrong"}))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &base_path,
            Some(json!({"latitude":null}))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &base_path,
            Some(json!({"name":"North changed"}))
        )
        .await
        .1["name"],
        "North changed"
    );
    assert_eq!(
        call(&api, &state, 3, "GET", &base_path, None).await.1["name"],
        "North changed"
    );
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "GET",
            &format!("{warehouses}?q=North"),
            None
        )
        .await
        .1[0]["id"],
        base_id
    );
    let mut minivan = json!({"type":"minivan","plate_number":"BASE-1","max_load_kg":500,"mileage":0,"status":"active"});
    assert_eq!(
        call(&api, &state, 3, "POST", vehicles, Some(minivan.clone()))
            .await
            .1["code"],
        "VEHICLE_BASE_REQUIRED"
    );
    minivan["warehouse_id"] = json!(9999);
    assert_eq!(
        call(&api, &state, 3, "POST", vehicles, Some(minivan.clone()))
            .await
            .1["code"],
        "INVALID_VEHICLE_BASE"
    );
    minivan["warehouse_id"] = json!(base_id);
    minivan["type"] = json!("lorry");
    assert_eq!(
        call(&api, &state, 3, "POST", vehicles, Some(minivan.clone()))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    minivan["type"] = json!("minivan");
    let (status, vehicle) = call(&api, &state, 3, "POST", vehicles, Some(minivan)).await;
    assert_eq!(status, StatusCode::CREATED, "{vehicle}");
    assert_eq!(vehicle["required_license"], "B");
    assert_eq!(vehicle["warehouse_id"], base_id);
    let vehicle_id = vehicle["id"].as_i64().unwrap();
    let vehicle_path = format!("{vehicles}/{vehicle_id}");
    for (method, payload) in [("DELETE", None), ("PATCH", Some(json!({"active":false})))] {
        let (status, body) = call(&api, &state, 3, method, &base_path, payload).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["code"], "BASE_HAS_VEHICLES");
    }
    sqlx::query("INSERT INTO dev_shipment VALUES (1,NULL,?,'assigned',NULL)")
        .bind(vehicle_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&api, &state, 3, "DELETE", &vehicle_path, None).await.1["code"],
        "VEHICLE_HAS_SHIPMENTS"
    );
    sqlx::query("UPDATE dev_shipment SET status='delivered' WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dev_vehicle_assignment VALUES (1,?)")
        .bind(vehicle_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dev_route VALUES (1,1,'confirmed')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &vehicle_path,
            Some(json!({"status":"decommissioned"}))
        )
        .await
        .1["code"],
        "VEHICLE_HAS_ROUTES"
    );
    sqlx::query("UPDATE dev_route SET status='closed' WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&api, &state, 3, "DELETE", &vehicle_path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 3, "DELETE", &base_path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 3, "GET", &base_path, None).await.1["active"],
        false
    );
    assert_eq!(
        call(
            &api,
            &state,
            3,
            "PATCH",
            &vehicle_path,
            Some(json!({"status":"active"}))
        )
        .await
        .1["code"],
        "INVALID_VEHICLE_BASE"
    );

    let point_id = visible[1]["id"].as_i64().unwrap();
    let point_path = format!("{points}/{point_id}");
    let (status, body) = call(
        &api,
        &state,
        1,
        "PATCH",
        &point_path,
        Some(json!({"code":"p-centro"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "DUPLICATE_PICKUP_POINT_CODE");
    sqlx::query("INSERT INTO dev_shipment VALUES (2,?,NULL,'paid',NULL)")
        .bind(point_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&api, &state, 1, "DELETE", &point_path, None).await.1["code"],
        "POINT_HAS_SHIPMENTS"
    );
    sqlx::query("UPDATE dev_shipment SET status='delivered' WHERE id=2")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dev_customer_order VALUES (1,NULL,?,'registered')")
        .bind(point_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            &api,
            &state,
            1,
            "PATCH",
            &point_path,
            Some(json!({"active":false}))
        )
        .await
        .1["code"],
        "POINT_HAS_ORDERS"
    );
    sqlx::query("UPDATE dev_customer_order SET origin_pickup_point_id=destination_pickup_point_id,destination_pickup_point_id=NULL WHERE id=1").execute(&pool).await.unwrap();
    assert_eq!(
        call(&api, &state, 1, "DELETE", &point_path, None).await.1["code"],
        "POINT_HAS_ORDERS"
    );
    sqlx::query("UPDATE dev_customer_order SET status='received' WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dev_route_stop VALUES (1,?,'pending')")
        .bind(point_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&api, &state, 1, "DELETE", &point_path, None).await.1["code"],
        "POINT_HAS_ROUTE_STOPS"
    );
    sqlx::query("UPDATE dev_route_stop SET status='done' WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&api, &state, 1, "DELETE", &point_path, None).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, point) = call(&api, &state, 1, "GET", &point_path, None).await;
    assert_eq!(point["shipments"], 1);
    assert_eq!(point["orders_picked_up"], 1);
    sqlx::query("UPDATE dev_customer_order SET origin_pickup_point_id=1,destination_pickup_point_id=? WHERE id=1").bind(point_id).execute(&pool).await.unwrap();
    let (_, point) = call(&api, &state, 1, "GET", &point_path, None).await;
    assert_eq!(point["orders_delivered"], 1);
    assert_eq!(point["orders_picked_up"], 0);
    let (_, listed) = call(
        &api,
        &state,
        1,
        "GET",
        &format!("{points}?include_inactive=true"),
        None,
    )
    .await;
    assert_eq!(listed[0]["orders_picked_up"], 1);
    assert_eq!(listed[1]["orders_delivered"], 1);
    let base_audit: Vec<String> =
        sqlx::query_scalar("SELECT action FROM dev_audit_log WHERE entity='warehouse' ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(base_audit, ["create", "update", "delete"]);

    // Supplier and item management left the scope: amaSón sells nothing of its own.
    for path in ["/api/v1/suppliers", "/api/v1/items/1"] {
        assert_eq!(
            call(&api, &state, 1, "GET", path, None).await.0,
            StatusCode::NOT_FOUND
        );
    }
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
