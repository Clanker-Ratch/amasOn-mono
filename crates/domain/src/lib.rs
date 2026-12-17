//! Shared business types and rules for the amasOn API and simulator.

pub mod assignment;
pub mod deviation;
pub mod events;
pub mod geo;
#[cfg(feature = "jetstream")]
pub mod jetstream;
pub mod mail;
pub mod routing;
pub mod time;
pub mod tracking;
