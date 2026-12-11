//! Messages exchanged on the real-time tracking WebSockets.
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
    /// Serialized as RFC 3339 in UTC, so devices that send stored positions
    /// later keep the original time without time zone ambiguity.
    pub timestamp: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn position_uses_the_agreed_wire_format() {
        let position = VehiclePosition {
            vehicle: "van-1".to_owned(),
            lat: 36.7213,
            lon: -4.4214,
            speed: 32.5,
            timestamp: Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap(),
        };

        let value = serde_json::to_value(&position).unwrap();

        assert_eq!(
            value,
            json!({
                "vehicle": "van-1",
                "lat": 36.7213,
                "lon": -4.4214,
                "speed": 32.5,
                "timestamp": "2026-12-11T10:46:00Z"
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
}
