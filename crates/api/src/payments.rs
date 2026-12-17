//! Payment gateway used by public prepayments (ENV-05).
//!
//! The Redsys sandbox integration (PAG-01, #53) implements [`PaymentGateway`];
//! until it exists the API starts with [`UnavailableGateway`], so no shipment
//! can be prepaid by mistake. [`FakeGateway`] is for development and tests.

use std::{collections::BTreeMap, sync::Arc};

/// What the gateway needs to start one payment.
pub struct PaymentRequest<'a> {
    /// Order number sent to the POS and sent back in its notification.
    pub reference: &'a str,
    pub amount_cents: i32,
    pub description: &'a str,
}

/// How the customer continues after the payment was started.
#[derive(Debug, PartialEq, Eq)]
pub enum PaymentStart {
    /// The money is already collected, with no redirect to a POS.
    Collected,
    /// The browser must POST `fields` to `url` (the Redsys virtual POS form).
    Redirect {
        url: String,
        fields: BTreeMap<String, String>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum PaymentError {
    /// No gateway is configured in this environment.
    Unavailable,
    /// The gateway refused or could not build the request.
    Failed,
}

pub trait PaymentGateway: Send + Sync {
    fn start(&self, request: &PaymentRequest<'_>) -> Result<PaymentStart, PaymentError>;
}

/// Default: refuses every payment until a real gateway is configured.
pub struct UnavailableGateway;

impl PaymentGateway for UnavailableGateway {
    fn start(&self, _: &PaymentRequest<'_>) -> Result<PaymentStart, PaymentError> {
        Err(PaymentError::Unavailable)
    }
}

/// Approves every payment at once. Never use it with real shipments.
pub struct FakeGateway;

impl PaymentGateway for FakeGateway {
    fn start(&self, _: &PaymentRequest<'_>) -> Result<PaymentStart, PaymentError> {
        Ok(PaymentStart::Collected)
    }
}

/// Picks the gateway from `PAYMENT_GATEWAY`. Only `fake` turns payments on
/// for now; anything else is a typo that must not approve payments.
pub fn from_env(value: Option<&str>) -> Result<Arc<dyn PaymentGateway>, &'static str> {
    match value.map(str::trim) {
        None | Some("") => Ok(Arc::new(UnavailableGateway)),
        Some("fake") => Ok(Arc::new(FakeGateway)),
        Some(_) => Err("PAYMENT_GATEWAY can only be empty or fake"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUEST: PaymentRequest = PaymentRequest {
        reference: "000000000001",
        amount_cents: 290,
        description: "Shipment",
    };

    #[test]
    fn picks_the_gateway_from_the_variable() {
        assert_eq!(
            from_env(None).unwrap().start(&REQUEST),
            Err(PaymentError::Unavailable)
        );
        assert_eq!(
            from_env(Some("fake")).unwrap().start(&REQUEST),
            Ok(PaymentStart::Collected)
        );
        assert!(from_env(Some("redsys-typo")).is_err());
    }
}
