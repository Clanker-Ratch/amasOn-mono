//! Stored shipment states and their transitions.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShipmentStatus {
    Registered,
    Paid,
    InWarehouse,
    Assigned,
    OutForDelivery,
    Delivered,
    AtPickupPoint,
    Cancelled,
    Incident,
}

impl ShipmentStatus {
    pub fn value(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::Paid => "paid",
            Self::InWarehouse => "in_warehouse",
            Self::Assigned => "assigned",
            Self::OutForDelivery => "out_for_delivery",
            Self::Delivered => "delivered",
            Self::AtPickupPoint => "at_pickup_point",
            Self::Cancelled => "cancelled",
            Self::Incident => "incident",
        }
    }
}

impl ShipmentStatus {
    pub fn allows(self, next: Self) -> bool {
        use ShipmentStatus::*;
        matches!(
            (self, next),
            (Registered, Paid | Cancelled | Incident)
                | (Paid, InWarehouse | Cancelled | Incident)
                | (InWarehouse, Assigned | Cancelled | Incident)
                | (Assigned, OutForDelivery | Cancelled | Incident)
                | (
                    OutForDelivery,
                    Delivered | AtPickupPoint | Cancelled | Incident
                )
                | (AtPickupPoint, Delivered | Cancelled | Incident)
                | (Incident, Cancelled)
        )
    }
}

impl std::str::FromStr for ShipmentStatus {
    type Err = ();

    fn from_str(status: &str) -> Result<Self, Self::Err> {
        match status {
            "registered" => Ok(Self::Registered),
            "paid" => Ok(Self::Paid),
            "in_warehouse" => Ok(Self::InWarehouse),
            "assigned" => Ok(Self::Assigned),
            "out_for_delivery" => Ok(Self::OutForDelivery),
            "delivered" => Ok(Self::Delivered),
            "at_pickup_point" => Ok(Self::AtPickupPoint),
            "cancelled" => Ok(Self::Cancelled),
            "incident" => Ok(Self::Incident),
            _ => Err(()),
        }
    }
}

#[derive(Serialize)]
pub struct Rate {
    pub id: i32,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub max_weight_grams: i32,
    pub max_length_cm: i16,
    pub max_width_cm: i16,
    pub max_height_cm: i16,
    pub price_cents: i32,
}

pub type RateRow = (i32, String, String, i32, i16, i16, i16, i32);

impl From<RateRow> for Rate {
    fn from((id, kind, name, weight, length, width, height, price): RateRow) -> Self {
        Self {
            id,
            kind,
            name,
            max_weight_grams: weight,
            max_length_cm: length,
            max_width_cm: width,
            max_height_cm: height,
            price_cents: price,
        }
    }
}

impl Rate {
    /// A parcel can be turned to fit its rate's dimensions.
    pub fn fits(&self, weight_grams: i32, mut sides: [i16; 3]) -> bool {
        let mut limits = [self.max_length_cm, self.max_width_cm, self.max_height_cm];
        sides.sort_unstable();
        limits.sort_unstable();
        weight_grams <= self.max_weight_grams
            && sides
                .into_iter()
                .zip(limits)
                .all(|(side, limit)| side <= limit)
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShipmentType {
    Letter,
    Parcel,
}

impl ShipmentType {
    pub fn value(self) -> &'static str {
        match self {
            Self::Letter => "letter",
            Self::Parcel => "parcel",
        }
    }
}

/// The details of a shipment registered by an employee, a customer or a
/// store order. The monolith and shipments-api validate it the same way.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewShipment {
    #[serde(rename = "type")]
    pub kind: ShipmentType,
    pub weight_grams: i32,
    pub length_cm: i16,
    pub width_cm: i16,
    pub height_cm: i16,
    pub customer_id: i32,
    pub sender_name: String,
    pub sender_address: String,
    pub recipient_name: String,
    pub recipient_phone: Option<String>,
    pub recipient_email: Option<String>,
    pub recipient_address: String,
    pub recipient_postal_code: String,
    pub recipient_city: String,
}

/// The shipment request breaks one of the rules of [`NewShipment::validate`].
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidShipment;

impl NewShipment {
    /// Blank optional contacts are stored as missing, not as empty text.
    pub fn normalize_contacts(&mut self) {
        for contact in [&mut self.recipient_email, &mut self.recipient_phone] {
            *contact = contact
                .take()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
        }
    }

    pub fn validate(&self) -> Result<(), InvalidShipment> {
        if self.weight_grams <= 0
            || self.length_cm <= 0
            || self.width_cm <= 0
            || self.height_cm <= 0
        {
            return Err(InvalidShipment);
        }
        self.validate_addresses()
    }

    /// The customer, the sender and the recipient, without the parcel's
    /// size: a store order's shipment has no size.
    pub fn validate_addresses(&self) -> Result<(), InvalidShipment> {
        let valid_text = |value: &str, max| {
            !value.trim().is_empty()
                && value.chars().count() <= max
                && !value.chars().any(char::is_control)
        };
        let email = |address: &str| {
            valid_text(address, 150)
                && !address.chars().any(char::is_whitespace)
                && address.split_once('@').is_some_and(|(local, host)| {
                    !local.is_empty() && !host.is_empty() && !host.contains('@')
                })
        };
        if self.customer_id <= 0
            || !valid_text(&self.sender_name, 150)
            || !valid_text(&self.sender_address, 200)
            || !valid_text(&self.recipient_name, 150)
            || !valid_text(&self.recipient_address, 200)
            || !valid_text(&self.recipient_city, 80)
            || self.recipient_postal_code.len() != 5
            || !self
                .recipient_postal_code
                .bytes()
                .all(|byte| byte.is_ascii_digit())
            || self
                .recipient_email
                .as_deref()
                .is_some_and(|value| !email(value))
            || self
                .recipient_phone
                .as_deref()
                .is_some_and(|value| !valid_text(value, 20))
        {
            return Err(InvalidShipment);
        }
        Ok(())
    }
}

/// A size of 0 is unknown, as in a store order: it is stored as NULL.
pub fn known_size(side: i16) -> Option<i16> {
    (side > 0).then_some(side)
}
