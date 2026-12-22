//! Coordinates of new shipments (issue 593), with a fake provider.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use api::events::EventBus;
use api::geocoding::{Address, Coordinates, GeocodeError, Geocoder, spawn_geocoder};
use async_trait::async_trait;
use domain::events::DomainEvent;
use sqlx::mysql::MySqlPoolOptions;

#[derive(Default)]
struct FakeGeocoder {
    asked: Mutex<Vec<Address>>,
}

#[async_trait]
impl Geocoder for FakeGeocoder {
    async fn locate(&self, address: &Address) -> Result<Option<Coordinates>, GeocodeError> {
        self.asked.lock().unwrap().push(address.clone());
        Ok((address.street != "Unknown").then_some(Coordinates {
            latitude: 36.72,
            longitude: -4.42,
        }))
    }
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_geocoding_test"]
async fn a_registered_shipment_gets_its_coordinates_once() {
    let url = std::env::var("GEOCODING_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_geocoding_test");
    // 1: unknown to the provider. 2: already located. 3: both addresses to be
    // located. A sender without postal code and city is never looked up.
    sqlx::raw_sql(
        "CREATE TABLE dev_shipment (id INT PRIMARY KEY, recipient_address VARCHAR(200),
           recipient_postal_code CHAR(5), recipient_city VARCHAR(80),
           destination_latitude DECIMAL(9,6), destination_longitude DECIMAL(9,6),
           sender_address VARCHAR(200), sender_postal_code CHAR(5), sender_city VARCHAR(80),
           sender_latitude DECIMAL(9,6), sender_longitude DECIMAL(9,6),
           updated_at DATETIME NOT NULL ON UPDATE CURRENT_TIMESTAMP);
         INSERT INTO dev_shipment VALUES
           (1,'Unknown','29001','Málaga',NULL,NULL,'Warehouse',NULL,NULL,NULL,NULL,'2026-01-01 10:00:00'),
           (2,'Calle Nueva 1','29005','Málaga',1.000000,2.000000,'Calle Vieja 2','29005','Málaga',
             3.000000,4.000000,'2026-01-01 10:00:00'),
           (3,'Calle Larios 5','29005','Málaga',NULL,NULL,'Calle Sol 4','29012','Málaga',
             NULL,NULL,'2026-01-01 10:00:00');",
    )
    .execute(&pool)
    .await
    .unwrap();
    api::tables::set_prefix("dev_").unwrap();
    let geocoder = Arc::new(FakeGeocoder::default());
    let events = EventBus::new();
    spawn_geocoder(&events, pool.clone(), geocoder.clone());

    for shipment_id in [1, 2, 3] {
        events.publish(
            None,
            DomainEvent::ShipmentRegistered {
                shipment_id,
                tracking_code: format!("AMS-{shipment_id}"),
            },
        );
    }

    // Shipments are located in order, so the last one closes the work.
    let stored = async |id: i32| -> (Option<f64>, Option<f64>, String) {
        sqlx::query_as(
            "SELECT CAST(destination_latitude AS DOUBLE),CAST(sender_latitude AS DOUBLE),
             CAST(updated_at AS CHAR) FROM dev_shipment WHERE id=?",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    tokio::time::timeout(Duration::from_secs(10), async {
        while stored(3).await.1.is_none() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the last shipment was not located");

    let untouched = "2026-01-01 10:00:00".to_owned();
    assert_eq!(stored(1).await, (None, None, untouched.clone()));
    assert_eq!(stored(2).await, (Some(1.0), Some(3.0), untouched.clone()));
    assert_eq!(stored(3).await, (Some(36.72), Some(36.72), untouched));
    let asked = geocoder.asked.lock().unwrap();
    let streets: Vec<&str> = asked
        .iter()
        .map(|address| address.street.as_str())
        .collect();
    assert_eq!(streets, ["Unknown", "Calle Larios 5", "Calle Sol 4"]);
}
