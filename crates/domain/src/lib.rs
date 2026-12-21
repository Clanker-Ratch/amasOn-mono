//! Shared business types and rules for the amasOn API and simulator.

pub mod assignment;
pub mod daily_assignment;
pub mod deviation;
pub mod events;
pub mod geo;
pub mod http;
#[cfg(feature = "jetstream")]
pub mod jetstream;
#[cfg(feature = "jwt")]
pub mod jwt;
pub mod mail;
pub mod opening_hours;
pub mod receipt;
#[cfg(feature = "jwt")]
pub mod revocations;
pub mod routing;
pub mod shipment;
pub mod tables;
pub mod time;
pub mod tracking;
