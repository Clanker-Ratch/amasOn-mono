//! Messages exchanged on the real-time WebSockets: tracking and driver alerts.
//!
//! The wire format is described in ADR 0003 (Proposed). Change it here only,
//! so the API, the simulator and the driver app cannot drift apart.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// First message a client sends on a tracking WebSocket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthMessage {
    pub token: String,
}

/// Position of one vehicle at one moment, sent on the positions WebSocket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VehiclePosition {
    pub vehicle: String,
    pub lat: f64,
    pub lon: f64,
    /// Speed in km/h.
    pub speed: f64,
    /// Sent with the Europe/Madrid offset (see `crate::time`). The offset
    /// keeps the original instant when a device sends stored positions later.
    #[serde(with = "crate::time::madrid")]
    pub timestamp: DateTime<Utc>,
    /// Sent by the simulator. The API also sets it for a position that arrives
    /// with the simulator's token, whatever the message says, so the panel
    /// can tell a demo van from a real one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub simulated: bool,
}

/// Longest vehicle identifier accepted, to keep untrusted input bounded.
pub const MAX_VEHICLE_LEN: usize = 64;

/// Why a received position was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidPosition {
    Vehicle,
    Latitude,
    Longitude,
    Speed,
}

impl std::fmt::Display for InvalidPosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Vehicle => "vehicle must have between 1 and 64 characters",
            Self::Latitude => "lat must be between -90 and 90",
            Self::Longitude => "lon must be between -180 and 180",
            Self::Speed => "speed must be a number of at least 0",
        })
    }
}

impl std::error::Error for InvalidPosition {}

impl VehiclePosition {
    /// Checks the ranges that serde cannot: positions come from devices and
    /// must not put a marker off the map or break the deviation alarm.
    pub fn validate(&self) -> Result<(), InvalidPosition> {
        let vehicle = self.vehicle.trim();
        if vehicle.is_empty() || vehicle.chars().count() > MAX_VEHICLE_LEN {
            return Err(InvalidPosition::Vehicle);
        }
        // Range checks are written so that NaN fails them too.
        if !(-90.0..=90.0).contains(&self.lat) {
            return Err(InvalidPosition::Latitude);
        }
        if !(-180.0..=180.0).contains(&self.lon) {
            return Err(InvalidPosition::Longitude);
        }
        if !(self.speed.is_finite() && self.speed >= 0.0) {
            return Err(InvalidPosition::Speed);
        }
        Ok(())
    }
}

/// A vehicle that stayed too far from its route for too long (TRK-02).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteDeviation {
    pub vehicle: String,
    pub route_id: u64,
    /// Distance to the route when the alarm was raised, in meters.
    pub distance_m: u32,
    /// Limit of the route that was exceeded, in meters.
    pub threshold_m: u32,
    /// Moment of the position that raised the alarm.
    #[serde(with = "crate::time::madrid")]
    pub timestamp: DateTime<Utc>,
}

/// Message the API sends on the tracking WebSocket to the logistics panel.
///
/// Tagged with `type` because the same socket also carries deviation alarms
/// and will carry status changes later (ADR 0003).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TrackingEvent {
    Position(VehiclePosition),
    Deviation(RouteDeviation),
}

/// A parcel of the driver's route that was cancelled while out for delivery
/// (APP-04): the driver must not hand it over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelledShipment {
    pub shipment_id: u64,
    /// The QR code on the parcel, which the driver app must not accept.
    pub qr_code: Option<String>,
}

/// Urgent message the API sends to a driver app on `/ws/driver`.
///
/// Tagged with `type` like the panel socket, so the same socket can carry
/// other alerts, such as a new return to pick up, without breaking the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DriverAlert {
    ShipmentCancelled(CancelledShipment),
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn deviation_event_is_tagged_with_its_type() {
        let event = TrackingEvent::Deviation(RouteDeviation {
            vehicle: "van-3".to_owned(),
            route_id: 7,
            distance_m: 3300,
            threshold_m: 2000,
            timestamp: Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap(),
        });

        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            json!({
                "type": "deviation",
                "vehicle": "van-3",
                "route_id": 7,
                "distance_m": 3300,
                "threshold_m": 2000,
                "timestamp": "2026-12-11T11:46:00+01:00"
            })
        );
    }

    #[test]
    fn cancellation_alert_is_tagged_with_its_type() {
        let alert = DriverAlert::ShipmentCancelled(CancelledShipment {
            shipment_id: 42,
            qr_code: Some("QR-42".to_owned()),
        });

        let value = serde_json::to_value(&alert).unwrap();

        assert_eq!(
            value,
            json!({"type": "shipment_cancelled", "shipment_id": 42, "qr_code": "QR-42"})
        );
        assert_eq!(serde_json::from_value::<DriverAlert>(value).unwrap(), alert);
    }

    fn malaga_position() -> VehiclePosition {
        VehiclePosition {
            vehicle: "van-1".to_owned(),
            lat: 36.7213,
            lon: -4.4214,
            speed: 32.5,
            timestamp: Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap(),
            simulated: false,
        }
    }

    #[test]
    fn position_uses_the_agreed_wire_format() {
        let position = malaga_position();

        let value = serde_json::to_value(&position).unwrap();

        assert_eq!(
            value,
            json!({
                "vehicle": "van-1",
                "lat": 36.7213,
                "lon": -4.4214,
                "speed": 32.5,
                "timestamp": "2026-12-11T11:46:00+01:00"
            })
        );
        assert_eq!(
            serde_json::from_value::<VehiclePosition>(value).unwrap(),
            position
        );
    }

    #[test]
    fn auth_message_carries_only_the_token() {
        let value = serde_json::to_value(AuthMessage {
            token: "abc".to_owned(),
        })
        .unwrap();
        assert_eq!(value, json!({ "token": "abc" }));
    }

    #[test]
    fn valid_position_passes() {
        assert_eq!(malaga_position().validate(), Ok(()));
    }

    #[test]
    fn out_of_range_positions_are_rejected() {
        let cases = [
            (
                VehiclePosition {
                    vehicle: " ".to_owned(),
                    ..malaga_position()
                },
                InvalidPosition::Vehicle,
            ),
            (
                VehiclePosition {
                    vehicle: "v".repeat(MAX_VEHICLE_LEN + 1),
                    ..malaga_position()
                },
                InvalidPosition::Vehicle,
            ),
            (
                VehiclePosition {
                    lat: 90.1,
                    ..malaga_position()
                },
                InvalidPosition::Latitude,
            ),
            (
                VehiclePosition {
                    lat: f64::NAN,
                    ..malaga_position()
                },
                InvalidPosition::Latitude,
            ),
            (
                VehiclePosition {
                    lon: -180.5,
                    ..malaga_position()
                },
                InvalidPosition::Longitude,
            ),
            (
                VehiclePosition {
                    speed: -1.0,
                    ..malaga_position()
                },
                InvalidPosition::Speed,
            ),
            (
                VehiclePosition {
                    speed: f64::INFINITY,
                    ..malaga_position()
                },
                InvalidPosition::Speed,
            ),
        ];
        for (position, expected) in cases {
            assert_eq!(position.validate(), Err(expected));
        }
    }

    #[test]
    fn tracking_event_is_tagged_with_its_type() {
        let value = serde_json::to_value(TrackingEvent::Position(malaga_position())).unwrap();
        assert_eq!(value["type"], "position");
        assert_eq!(value["vehicle"], "van-1");
        assert_eq!(value["timestamp"], "2026-12-11T11:46:00+01:00");
    }

    #[test]
    fn position_accepts_a_utc_timestamp() {
        let mut value = serde_json::to_value(malaga_position()).unwrap();
        value["timestamp"] = json!("2026-12-11T10:46:00Z");

        let position: VehiclePosition = serde_json::from_value(value).unwrap();
        assert_eq!(position, malaga_position());
    }

    #[test]
    fn position_without_offset_is_rejected() {
        let mut value = serde_json::to_value(malaga_position()).unwrap();
        value["timestamp"] = json!("2026-12-11T11:46:00");

        assert!(serde_json::from_value::<VehiclePosition>(value).is_err());
    }
}
