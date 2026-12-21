//! Domain events: what happened in the business, published on the API's
//! event bus (ADR 0005).
//!
//! Each variant is one row of the catalog in `docs/specification.md`. On the
//! wire an event is `{"type": "...", "data": {...}, "actor": ..., "occurred_at": "..."}`.
//! Change the catalog here and in the specification together, so every
//! publisher and listener keeps agreeing on it.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// One thing that happened, with who caused it and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    #[serde(flatten)]
    pub event: DomainEvent,
    /// Email of the user or service account that caused it. `None` when the
    /// system acts on its own, as in the automatic rescue.
    pub actor: Option<String>,
    #[serde(with = "crate::time::madrid")]
    pub occurred_at: DateTime<Utc>,
}

impl EventEnvelope {
    pub fn new(event: DomainEvent, actor: Option<String>, occurred_at: DateTime<Utc>) -> Self {
        Self {
            event,
            actor,
            occurred_at,
        }
    }
}

/// Durable identity assigned by the database before the event is published.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    pub id: u64,
    #[serde(flatten)]
    pub envelope: EventEnvelope,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomerProvision {
    pub kind: String,
    pub tax_id: String,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
}

/// Order details frozen by checkout before the customer pays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderFulfilment {
    pub customer_id: i32,
    pub sender_name: String,
    pub sender_address: String,
    pub recipient_name: String,
    pub recipient_email: Option<String>,
    pub recipient_phone: Option<String>,
    pub recipient_address: String,
    pub recipient_postal_code: String,
    pub recipient_city: String,
    pub weight_grams: i32,
    pub rate_id: i32,
    pub shipping_cents: i32,
    pub total_cents: i32,
}

/// The event catalog. Ids are the database ids of the records involved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum DomainEvent {
    #[serde(rename = "user.audit_recorded")]
    UserAuditRecorded {
        user_id: i32,
        action: String,
        entity: String,
        entity_id: i32,
        before: Option<String>,
        after: Option<String>,
    },
    #[serde(rename = "auth.customer_access_changed")]
    CustomerAccessChanged {
        user_id: i32,
        customer_active: bool,
        driver: bool,
        pickup_point: bool,
        seller: bool,
    },

    #[serde(rename = "customer.provision_requested")]
    CustomerProvisionRequested {
        user_id: i32,
        customer: CustomerProvision,
    },
    #[serde(rename = "customer.provision_finished")]
    CustomerProvisionFinished {
        user_id: i32,
        customer_id: Option<i32>,
    },
    #[serde(rename = "customer.changed")]
    CustomerChanged {
        customer_id: i32,
        user_id: Option<i32>,
        name: String,
        active: bool,
    },
    #[serde(rename = "user.profile_changed")]
    UserProfileChanged {
        user_id: i32,
        name: String,
        email: String,
        active: bool,
    },
    #[serde(rename = "collaborator.logistics_changed")]
    CollaboratorLogisticsChanged {
        collaborator_id: i32,
        user_id: Option<i32>,
        active: bool,
        driver: bool,
        pickup_point: bool,
    },

    /// An account was deactivated and its issued access tokens must be rejected.
    #[serde(rename = "user.disabled")]
    UserDisabled { user_id: i32 },
    /// A role, department or account reactivation changed the user's access.
    #[serde(rename = "permissions.changed")]
    PermissionsChanged { user_id: i32 },

    /// The actor logged in.
    #[serde(rename = "user.logged_in")]
    UserLoggedIn {},
    /// Someone tried to log in with this email and failed. There is no
    /// actor: the caller is not authenticated.
    #[serde(rename = "user.login_failed")]
    UserLoginFailed { email: String },
    #[serde(rename = "message.sent")]
    MessageSent {
        message_id: u64,
        from: String,
        to: Vec<String>,
    },
    /// The actor downloaded a document.
    #[serde(rename = "document.downloaded")]
    DocumentDownloaded { document_id: u64 },
    #[serde(rename = "order.placed")]
    OrderPlaced {
        order_id: i32,
        fulfilment: Box<OrderFulfilment>,
    },
    #[serde(rename = "order.reservation_released")]
    OrderReservationReleased { order_id: i32 },
    /// An authorised store order is ready to be passed to logistics.
    #[serde(rename = "payment.confirmed")]
    PaymentConfirmed {
        order_id: i32,
        payment_id: i32,
        amount_cents: i32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        shipment_pending: bool,
    },
    /// The payment shown with a shipment changed: the active one (pending
    /// or collected) or, without one, the latest. `paid_at` is UTC, as the
    /// database stores it (`YYYY-MM-DD HH:MM:SS`).
    #[serde(rename = "shipment.payment_changed")]
    ShipmentPaymentChanged {
        shipment_id: i32,
        status: String,
        method: String,
        paid_at: Option<String>,
    },
    #[serde(rename = "shipment.registered")]
    ShipmentRegistered {
        shipment_id: u64,
        tracking_code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        order_id: Option<i32>,
    },
    /// `from` and `to` are values of the shipment `status` column in
    /// `docs/data-model.md`, such as `in_warehouse` or `out_for_delivery`.
    #[serde(rename = "shipment.status_changed")]
    ShipmentStatusChanged {
        shipment_id: u64,
        from: String,
        to: String,
    },
    #[serde(rename = "shipment.cancelled")]
    ShipmentCancelled {
        shipment_id: u64,
        /// The shipment was already on a van, so its driver must be warned.
        during_delivery: bool,
    },
    #[serde(rename = "route.confirmed")]
    RouteConfirmed {
        route_id: u64,
        vehicle: String,
        driver: String,
    },
    /// The vehicle has been off its route for longer than allowed.
    #[serde(rename = "vehicle.deviated")]
    VehicleDeviated {
        vehicle: String,
        route_id: u64,
        distance_m: u32,
    },
    #[serde(rename = "vehicle.broke_down")]
    VehicleBrokeDown {
        vehicle: String,
        /// The route it was driving, if any.
        route_id: Option<u64>,
        lat: f64,
        lon: f64,
        origin: BreakdownOrigin,
    },
    /// The pending stops of a broken-down route moved to another vehicle.
    #[serde(rename = "route.rescued")]
    RouteRescued {
        route_id: u64,
        rescue_route_id: u64,
        rescue_vehicle: String,
        stops_moved: u32,
    },
    /// A receiver signed for a parcel in shipments-api. Management writes
    /// the signed delivery note into Documents. `signature` is the JPEG as
    /// the app sends it (`data:image/jpeg;base64,...`), `signed_at` is Madrid
    /// time and `signature_key` names the stored picture (`delivery.signature_path`).
    #[serde(rename = "delivery.signed")]
    DeliverySigned {
        delivery_id: i32,
        shipment_id: i32,
        user_id: i32,
        tracking_code: String,
        recipient_name: String,
        address: String,
        order_id: Option<i32>,
        pickup_point: Option<String>,
        id_number: String,
        signature: String,
        signed_at: String,
        signature_key: String,
    },
    /// The actor, a driver or a pickup point, handed the shipment over.
    #[serde(rename = "delivery.completed")]
    DeliveryCompleted { shipment_id: u64 },
    /// A collaborator applied to work as a driver or a pickup point, and the
    /// logistics manager has to review it.
    #[serde(rename = "logistics_application.submitted")]
    LogisticsApplicationSubmitted {
        application_id: u64,
        collaborator_id: u64,
        /// `driver` or `pickup_point`, as in `logistics_application.service`.
        service: String,
    },
}

/// How a breakdown was reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakdownOrigin {
    /// The driver pressed "I'm stranded" in the PWA.
    AppButton,
    /// The vehicle stood still away from a stop for too long.
    AutomaticDetection,
    /// The logistics manager reported it.
    Manager,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn at_quarter_to_twelve() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 14, 10, 45, 0).unwrap()
    }

    #[test]
    fn envelope_uses_the_documented_wire_format() {
        let envelope = EventEnvelope::new(
            DomainEvent::ShipmentStatusChanged {
                shipment_id: 42,
                from: "in_warehouse".into(),
                to: "out_for_delivery".into(),
            },
            Some("logistics@amason.com".into()),
            at_quarter_to_twelve(),
        );

        assert_eq!(
            serde_json::to_value(&envelope).unwrap(),
            json!({
                "type": "shipment.status_changed",
                "data": {"shipment_id": 42, "from": "in_warehouse", "to": "out_for_delivery"},
                "actor": "logistics@amason.com",
                "occurred_at": "2026-12-14T11:45:00+01:00"
            })
        );
    }

    #[test]
    fn envelope_reads_back_what_it_writes() {
        let envelope = EventEnvelope::new(
            DomainEvent::VehicleBrokeDown {
                vehicle: "van-3".into(),
                route_id: Some(7),
                lat: 36.72,
                lon: -4.42,
                origin: BreakdownOrigin::AppButton,
            },
            Some("driver3@amason.com".into()),
            at_quarter_to_twelve(),
        );

        let text = serde_json::to_string(&envelope).unwrap();
        assert_eq!(
            serde_json::from_str::<EventEnvelope>(&text).unwrap(),
            envelope
        );
    }

    #[test]
    fn system_events_have_no_actor() {
        let envelope = EventEnvelope::new(
            DomainEvent::RouteRescued {
                route_id: 7,
                rescue_route_id: 9,
                rescue_vehicle: "van-5".into(),
                stops_moved: 12,
            },
            None,
            at_quarter_to_twelve(),
        );

        let value = serde_json::to_value(&envelope).unwrap();
        assert_eq!(value["type"], "route.rescued");
        assert_eq!(value["actor"], serde_json::Value::Null);
    }

    #[test]
    fn events_without_fields_still_carry_empty_data() {
        let value = serde_json::to_value(DomainEvent::UserLoggedIn {}).unwrap();
        assert_eq!(value, json!({"type": "user.logged_in", "data": {}}));
    }

    #[test]
    fn breakdown_origin_is_snake_case() {
        assert_eq!(
            serde_json::to_value(BreakdownOrigin::AutomaticDetection).unwrap(),
            json!("automatic_detection")
        );
    }
}
