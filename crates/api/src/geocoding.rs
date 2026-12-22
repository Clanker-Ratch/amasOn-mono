//! Coordinates of shipment addresses (issue 593). Each new shipment is looked
//! up once, after it is saved, so a slow or failing provider never blocks its
//! registration. The map and the route proposal read the stored result.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use domain::events::DomainEvent;
use sqlx::MySqlPool;
use tokio::sync::{Mutex, broadcast::error::RecvError, mpsc};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use url::Url;

use crate::{events::EventBus, tables::sql};

/// Nominatim's usage policy: at most one request per second.
const MIN_INTERVAL: Duration = Duration::from_secs(1);
const TIMEOUT: Duration = Duration::from_secs(10);
/// The usage policy asks every application to identify itself.
const USER_AGENT: &str = concat!("amasOn-api/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq)]
pub struct Address {
    pub street: String,
    pub postal_code: String,
    pub city: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

/// Its message never includes the address, so it is safe to log.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct GeocodeError(String);

/// The geocoding provider. Tests use a fake, so they never reach the network.
#[async_trait]
pub trait Geocoder: Send + Sync {
    /// `Ok(None)` when the provider does not know the address.
    async fn locate(&self, address: &Address) -> Result<Option<Coordinates>, GeocodeError>;
}

pub struct Nominatim {
    client: reqwest::Client,
    search: Url,
    last_request: Mutex<Option<Instant>>,
}

impl Nominatim {
    /// `base_url` is the server, such as `https://nominatim.openstreetmap.org`.
    pub fn new(base_url: &str) -> Result<Self, &'static str> {
        const INVALID: &str = "NOMINATIM_URL must be an http or https URL";
        let search = Url::parse(&format!("{}/search", base_url.trim_end_matches('/')))
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .ok_or(INVALID)?;
        Ok(Self {
            client: http_client()?,
            search,
            last_request: Mutex::new(None),
        })
    }

    /// Waits for this request's turn. The lock is held while waiting, so
    /// concurrent callers queue up instead of firing together.
    async fn wait_for_turn(&self) {
        let mut last = self.last_request.lock().await;
        if let Some(previous) = *last {
            tokio::time::sleep_until(previous + MIN_INTERVAL).await;
        }
        *last = Some(Instant::now());
    }
}

/// The same TLS as the mail service (ring and the system's roots), so the API
/// keeps a single crypto provider.
fn http_client() -> Result<reqwest::Client, &'static str> {
    const FAILED: &str = "Could not set up the geocoding HTTP client";
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    // The deprecation points to aws-lc-rs, which the workspace does not link.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| FAILED)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .user_agent(USER_AGENT)
        .timeout(TIMEOUT)
        .build()
        .map_err(|_| FAILED)
}

/// Nominatim answers the coordinates as strings.
#[derive(serde::Deserialize)]
struct Place {
    lat: String,
    lon: String,
}

#[async_trait]
impl Geocoder for Nominatim {
    async fn locate(&self, address: &Address) -> Result<Option<Coordinates>, GeocodeError> {
        let mut url = self.search.clone();
        url.query_pairs_mut()
            .append_pair("street", building(&address.street))
            .append_pair("city", &address.city)
            .append_pair("postalcode", &address.postal_code)
            .append_pair("countrycodes", "es")
            .append_pair("format", "jsonv2")
            .append_pair("limit", "1");
        self.wait_for_turn().await;
        // `without_url`: the URL carries the address.
        let failed = |error: reqwest::Error| GeocodeError(error.without_url().to_string());
        let body = self
            .client
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(failed)?
            .bytes()
            .await
            .map_err(failed)?;
        let places: Vec<Place> =
            serde_json::from_slice(&body).map_err(|_| GeocodeError("unreadable answer".into()))?;
        places.first().map(coordinates).transpose()
    }
}

/// Nominatim finds nothing for a floor or door, such as "Calle Sol 4, 2º B",
/// so the street ends at the first comma after the house number.
fn building(street: &str) -> &str {
    let Some(number) = street.find(|c: char| c.is_ascii_digit()) else {
        return street;
    };
    match street[number..].find(',') {
        Some(comma) => &street[..number + comma],
        None => street,
    }
}

fn coordinates(place: &Place) -> Result<Coordinates, GeocodeError> {
    let number = |text: &str, limit: f64| {
        text.parse::<f64>()
            .ok()
            .filter(|value| (-limit..=limit).contains(value))
            .ok_or_else(|| GeocodeError("coordinates out of range".into()))
    };
    Ok(Coordinates {
        latitude: number(&place.lat, 90.0)?,
        longitude: number(&place.lon, 180.0)?,
    })
}

/// Stores the coordinates of every shipment registered from now on.
pub fn spawn_geocoder(
    events: &EventBus,
    database: MySqlPool,
    geocoder: Arc<dyn Geocoder>,
) -> JoinHandle<()> {
    let mut receiver = events.subscribe();
    // Lookups take at least a second each. Without this queue, a burst of
    // registrations would overflow the event bus and lose some of them.
    let (queue, mut pending) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(envelope) => {
                    if let DomainEvent::ShipmentRegistered { shipment_id, .. } = envelope.event
                        && queue.send(shipment_id).is_err()
                    {
                        break;
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    eprintln!("Geocoding missed {missed} events");
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
    tokio::spawn(async move {
        while let Some(shipment_id) = pending.recv().await {
            // One address failing does not stop the other.
            for party in [Party::Recipient, Party::Sender] {
                let result = locate(&database, geocoder.as_ref(), shipment_id, party).await;
                if let Err(message) = result {
                    eprintln!(
                        "Could not geocode the {} of shipment {shipment_id}: {message}",
                        party.name()
                    );
                }
            }
        }
    })
}

/// The two addresses a shipment may need on the map.
#[derive(Clone, Copy)]
enum Party {
    Recipient,
    /// Only when its postal code and city are known, as for a collection.
    Sender,
}

impl Party {
    fn name(self) -> &'static str {
        match self {
            Self::Recipient => "recipient",
            Self::Sender => "sender",
        }
    }

    /// The address still to be located, if any.
    fn pending(self) -> &'static str {
        match self {
            Self::Recipient => {
                "SELECT recipient_address,recipient_postal_code,recipient_city FROM {prefix}shipment
                 WHERE id=? AND destination_latitude IS NULL"
            }
            Self::Sender => {
                "SELECT sender_address,sender_postal_code,sender_city FROM {prefix}shipment
                 WHERE id=? AND sender_latitude IS NULL
                 AND sender_postal_code IS NOT NULL AND sender_city IS NOT NULL"
            }
        }
    }

    /// `updated_at` keeps meaning the last change to the shipment itself.
    fn store(self) -> &'static str {
        match self {
            Self::Recipient => {
                "UPDATE {prefix}shipment SET destination_latitude=?,destination_longitude=?,
                 updated_at=updated_at WHERE id=? AND destination_latitude IS NULL"
            }
            Self::Sender => {
                "UPDATE {prefix}shipment SET sender_latitude=?,sender_longitude=?,
                 updated_at=updated_at WHERE id=? AND sender_latitude IS NULL"
            }
        }
    }
}

async fn locate(
    database: &MySqlPool,
    geocoder: &dyn Geocoder,
    shipment_id: u64,
    party: Party,
) -> Result<(), String> {
    let failed = |_: sqlx::Error| "database operation failed".to_owned();
    let row: Option<(String, String, String)> = sqlx::query_as(&sql(party.pending()))
        .bind(shipment_id)
        .fetch_optional(database)
        .await
        .map_err(failed)?;
    let Some((street, postal_code, city)) = row else {
        return Ok(());
    };
    let address = Address {
        street,
        postal_code,
        city,
    };
    let Some(point) = geocoder
        .locate(&address)
        .await
        .map_err(|error| error.to_string())?
    else {
        eprintln!(
            "No coordinates found for the {} of shipment {shipment_id}",
            party.name()
        );
        return Ok(());
    };
    sqlx::query(&sql(party.store()))
        .bind(point.latitude)
        .bind(point.longitude)
        .bind(shipment_id)
        .execute(database)
        .await
        .map_err(failed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::{Router, extract::RawQuery, http::HeaderMap, http::StatusCode, routing::get};

    use super::*;

    fn address() -> Address {
        Address {
            street: "Calle Larios 5".into(),
            postal_code: "29005".into(),
            city: "Málaga".into(),
        }
    }

    /// A local stand-in for Nominatim that always gives the same answer.
    async fn server(status: StatusCode, body: &'static str) -> Nominatim {
        let app = Router::new().route(
            "/search",
            get(
                move |headers: HeaderMap, RawQuery(query): RawQuery| async move {
                    let query = query.unwrap_or_default();
                    assert!(query.contains("street=Calle+Larios+5"), "{query}");
                    assert!(query.contains("city=M%C3%A1laga"), "{query}");
                    assert!(
                        query.contains("postalcode=29005&countrycodes=es"),
                        "{query}"
                    );
                    assert_eq!(headers["user-agent"], USER_AGENT);
                    (status, body)
                },
            ),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Nominatim::new(&url).unwrap()
    }

    #[tokio::test]
    async fn reads_the_first_place_of_the_answer() {
        let nominatim = server(StatusCode::OK, r#"[{"lat":"36.7197","lon":"-4.4214"}]"#).await;
        assert_eq!(
            nominatim.locate(&address()).await.unwrap(),
            Some(Coordinates {
                latitude: 36.7197,
                longitude: -4.4214
            })
        );
    }

    #[tokio::test]
    async fn an_unknown_address_has_no_coordinates() {
        let nominatim = server(StatusCode::OK, "[]").await;
        assert_eq!(nominatim.locate(&address()).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_bad_answer_is_an_error_that_does_not_name_the_address() {
        for (status, body) in [
            (StatusCode::TOO_MANY_REQUESTS, "[]"),
            (StatusCode::OK, "<html>"),
            (StatusCode::OK, r#"[{"lat":"91","lon":"0"}]"#),
        ] {
            let error = server(status, body)
                .await
                .locate(&address())
                .await
                .unwrap_err()
                .to_string();
            assert!(!error.contains("Larios"), "{error}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn requests_are_one_second_apart() {
        let nominatim = Nominatim::new("http://localhost").unwrap();
        let start = Instant::now();
        for _ in 0..3 {
            nominatim.wait_for_turn().await;
        }
        assert_eq!(start.elapsed(), MIN_INTERVAL * 2);
    }

    #[test]
    fn the_floor_and_door_are_not_searched() {
        assert_eq!(building("Calle Sol 4, 2º B"), "Calle Sol 4");
        assert_eq!(building("Calle Sol, 4, bajo"), "Calle Sol, 4");
        assert_eq!(building("Calle Sol, 4"), "Calle Sol, 4");
        assert_eq!(building("Plaza Mayor, s/n"), "Plaza Mayor, s/n");
    }

    #[test]
    fn only_web_urls_are_accepted() {
        assert!(Nominatim::new("ftp://example.test").is_err());
        assert!(Nominatim::new("nominatim").is_err());
    }
}
