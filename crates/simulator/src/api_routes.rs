//! The day's confirmed routes, read from the API with the simulator's token.

use domain::geo::Point;
use serde::Deserialize;

use crate::fleet::Van;
use crate::geo::Route;

/// Speed of a van on the road, in km/h. The API does not say how fast a
/// route is driven, so every van keeps a city pace.
const ROAD_SPEED_KMH: f64 = 30.0;

/// What `GET /api/v1/simulator/routes` answers for each route.
#[derive(Debug, Deserialize)]
pub struct ApiRoute {
    pub route_id: i32,
    /// The plate of the vehicle: the name its positions carry.
    pub vehicle: String,
    /// `[lon, lat]` pairs, as GeoJSON.
    pub path: Vec<[f64; 2]>,
}

/// Fetches the routes of `date` (`YYYY-MM-DD`, today in Madrid when `None`).
pub async fn fetch(
    base_url: &str,
    token: &str,
    date: Option<&str>,
) -> Result<Vec<ApiRoute>, reqwest::Error> {
    let mut request = reqwest::Client::new()
        .get(format!(
            "{}/api/v1/simulator/routes",
            base_url.trim_end_matches('/')
        ))
        .bearer_auth(token);
    if let Some(date) = date {
        request = request.query(&[("date", date)]);
    }
    request.send().await?.error_for_status()?.json().await
}

/// One van for each route that has a path to follow, in route order. A route
/// is closed: after its last point the van drives back to the first one.
pub fn vans(routes: Vec<ApiRoute>) -> Vec<Van> {
    routes
        .into_iter()
        .filter_map(|route| {
            let points = route
                .path
                .iter()
                .map(|&[lon, lat]| Point { lat, lon })
                .collect();
            Some(Van {
                id: route.vehicle,
                speed_kmh: ROAD_SPEED_KMH,
                route: Route::new(points)?,
                deviates: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(vehicle: &str, path: &[[f64; 2]]) -> ApiRoute {
        ApiRoute {
            route_id: 1,
            vehicle: vehicle.into(),
            path: path.to_vec(),
        }
    }

    #[test]
    fn a_van_takes_the_plate_and_follows_the_path() {
        let vans = vans(vec![route("1234ABC", &[[-4.42, 36.72], [-4.41, 36.73]])]);
        assert_eq!(vans.len(), 1);
        assert_eq!(vans[0].id, "1234ABC");
        let start = vans[0].route.point_at(0.0);
        assert_eq!((start.lat, start.lon), (36.72, -4.42));
    }

    #[test]
    fn a_route_with_nowhere_to_go_is_skipped() {
        let vans = vans(vec![
            route("A", &[[-4.42, 36.72]]),
            route("B", &[[-4.42, 36.72], [-4.42, 36.72]]),
        ]);
        assert!(vans.is_empty());
    }

    #[test]
    fn reads_the_api_answer() {
        let routes: Vec<ApiRoute> = serde_json::from_str(
            r#"[{"route_id":7,"vehicle":"1234ABC","path_kind":"stops","path":[[-4.4,36.7],[-4.3,36.8]]}]"#,
        )
        .unwrap();
        assert_eq!(routes[0].route_id, 7);
        assert_eq!(routes[0].path.len(), 2);
    }
}
