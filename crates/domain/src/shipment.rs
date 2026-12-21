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
