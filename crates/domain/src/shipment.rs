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
