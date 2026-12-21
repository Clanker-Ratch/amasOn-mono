//! Route deviation alarm (TRK-02). The rules and the per-vehicle state live
//! in `shipments_api::deviation`; this module announces the alarm.

use domain::events::DomainEvent;
use domain::tracking::{RouteDeviation, TrackingEvent};
pub use shipments_api::deviation::{DeviationWatch, parse_geometry};

use crate::AppState;

/// What the API does when the alarm is raised: tell the panel and publish
/// the domain event, so alerts and the audit log can follow it.
pub async fn announce(state: &AppState, deviation: RouteDeviation) {
    let event = state
        .events
        .stage(
            &state.database,
            None,
            DomainEvent::VehicleDeviated {
                vehicle: deviation.vehicle.clone(),
                route_id: deviation.route_id,
                distance_m: deviation.distance_m,
            },
        )
        .await;
    match event {
        Ok(event) => {
            state.events.dispatch(event);
        }
        Err(_) => eprintln!("Could not store a route deviation event"),
    }
    // Send only fails when no panel is connected, which is fine.
    drop(state.tracking.send(TrackingEvent::Deviation(deviation)));
}
