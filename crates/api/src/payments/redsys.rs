use std::env;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::ZeroPadding};
use des::TdesEde3;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use url::Url;

use crate::error::AppError;

pub(super) const ORDER_URL: &str = "https://sis-t.redsys.es:25443/sis/realizarPago";
const VERSION: &str = "HMAC_SHA256_V1";
const CURRENCY: &str = "978";
const PURCHASE: &str = "0";

pub struct RedsysConfig {
    merchant: String,
    terminal: u8,
    signing_key: [u8; 24],
    public_origin: String,
}

impl RedsysConfig {
    pub fn from_env() -> Result<Option<Self>, &'static str> {
        let vars = [
            env::var("REDSYS_MERCHANT_CODE"),
            env::var("REDSYS_TERMINAL"),
            env::var("REDSYS_SIGNING_KEY"),
            env::var("REDSYS_PUBLIC_ORIGIN"),
        ];
        if vars
            .iter()
            .all(|value| matches!(value, Err(env::VarError::NotPresent)))
        {
            return Ok(None);
        }
        let [Ok(merchant), Ok(terminal), Ok(key), Ok(origin)] = vars else {
            return Err("Set all Redsys variables together (see .env.example)");
        };
        Self::new(&merchant, &terminal, &key, &origin).map(Some)
    }

    pub fn new(
        merchant: &str,
        terminal: &str,
        key: &str,
        origin: &str,
    ) -> Result<Self, &'static str> {
        if merchant.len() != 9 || !merchant.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("REDSYS_MERCHANT_CODE must contain nine digits");
        }
        let terminal = terminal
            .parse::<u8>()
            .ok()
            .filter(|value| (1..=99).contains(value))
            .ok_or("REDSYS_TERMINAL must be between 1 and 99")?;
        let signing_key = STANDARD
            .decode(key)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or("REDSYS_SIGNING_KEY must encode 24 bytes in Base64")?;
        let parsed = Url::parse(origin).map_err(|_| "Invalid REDSYS_PUBLIC_ORIGIN")?;
        let local = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if parsed.host().is_none()
            || !(parsed.scheme() == "https" || (local && parsed.scheme() == "http"))
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.path() != "/"
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err("REDSYS_PUBLIC_ORIGIN must be an HTTPS origin or a local HTTP origin");
        }

        Ok(Self {
            merchant: merchant.into(),
            terminal,
            signing_key,
            public_origin: parsed.origin().ascii_serialization(),
        })
    }

    pub(super) fn checkout_url(&self, reference: &str) -> String {
        let proof = URL_SAFE_NO_PAD.encode(self.proof(reference).finalize().into_bytes());
        format!(
            "{}/api/v1/payments/redsys/checkout/{reference}?proof={proof}",
            self.public_origin
        )
    }

    pub(super) fn valid_proof(&self, reference: &str, proof: &str) -> bool {
        valid_reference(reference)
            && URL_SAFE_NO_PAD
                .decode(proof)
                .is_ok_and(|proof| self.proof(reference).verify_slice(&proof).is_ok())
    }

    fn proof(&self, reference: &str) -> Hmac<Sha256> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.signing_key).expect("HMAC accepts any key size");
        mac.update(b"amason-redsys-checkout:");
        mac.update(reference.as_bytes());
        mac
    }

    pub(super) fn order(&self, reference: &str, amount: i32) -> Result<SignedForm, AppError> {
        let order = serde_json::json!({
            "DS_MERCHANT_AMOUNT": amount.to_string(),
            "DS_MERCHANT_ORDER": reference,
            "DS_MERCHANT_MERCHANTCODE": self.merchant,
            "DS_MERCHANT_CURRENCY": CURRENCY,
            "DS_MERCHANT_TRANSACTIONTYPE": PURCHASE,
            "DS_MERCHANT_TERMINAL": self.terminal.to_string(),
            "DS_MERCHANT_MERCHANTURL": format!("{}/api/v1/payments/redsys/notification", self.public_origin),
        });
        let parameters = STANDARD.encode(
            serde_json::to_vec(&order)
                .map_err(|_| AppError::Internal("Could not encode Redsys order".into()))?,
        );
        let signature = STANDARD.encode(
            self.signature(reference, &parameters)
                .finalize()
                .into_bytes(),
        );
        Ok(SignedForm {
            version: VERSION.into(),
            parameters,
            signature,
        })
    }

    pub(super) fn notification(&self, form: &SignedForm) -> Result<Notification, AppError> {
        if form.version != VERSION {
            return Err(invalid_notification());
        }
        let parameters = decode(&form.parameters)?;
        let payload: ResponseParameters =
            serde_json::from_slice(&parameters).map_err(|_| invalid_notification())?;
        if !valid_reference(&payload.reference) {
            return Err(invalid_notification());
        }
        self.signature(&payload.reference, &form.parameters)
            .verify_slice(&decode(&form.signature)?)
            .map_err(|_| invalid_notification())?;

        if payload.merchant != self.merchant
            || payload.terminal.parse::<u8>() != Ok(self.terminal)
            || payload.currency != CURRENCY
            || payload.transaction_type != PURCHASE
        {
            return Err(invalid_notification());
        }
        let amount_cents = payload
            .amount
            .parse::<i32>()
            .ok()
            .filter(|amount| *amount > 0)
            .ok_or_else(invalid_notification)?;
        if payload.response.len() != 4
            || !payload.response.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid_notification());
        }
        Ok(Notification {
            reference: payload.reference,
            amount_cents,
            collected: payload.response.as_bytes().starts_with(b"00"),
        })
    }

    fn signature(&self, reference: &str, encoded_parameters: &str) -> Hmac<Sha256> {
        // Redsys uses the merchant key to derive a per-order key with 3DES
        // CBC, a zero IV and zero padding, then signs the original Base64.
        let mut buffer = [0; 16];
        buffer[..reference.len()].copy_from_slice(reference.as_bytes());
        let key = cbc::Encryptor::<TdesEde3>::new(&self.signing_key.into(), &[0; 8].into())
            .encrypt_padded_mut::<ZeroPadding>(&mut buffer, reference.len())
            .expect("16 bytes fit a 12-byte reference and its padding");
        let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key size");
        mac.update(encoded_parameters.as_bytes());
        mac
    }
}

fn decode(input: &str) -> Result<Vec<u8>, AppError> {
    URL_SAFE
        .decode(input)
        .or_else(|_| URL_SAFE_NO_PAD.decode(input))
        .or_else(|_| STANDARD.decode(input))
        .or_else(|_| STANDARD_NO_PAD.decode(input))
        .map_err(|_| invalid_notification())
}

pub(super) fn valid_reference(reference: &str) -> bool {
    reference.len() == 12 && reference.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn invalid_notification() -> AppError {
    AppError::InvalidRequest("Invalid Redsys notification".into())
}

#[derive(Deserialize, Serialize)]
pub(super) struct SignedForm {
    #[serde(rename = "Ds_SignatureVersion")]
    pub version: String,
    #[serde(rename = "Ds_MerchantParameters")]
    pub parameters: String,
    #[serde(rename = "Ds_Signature")]
    pub signature: String,
}

#[derive(Deserialize)]
struct ResponseParameters {
    #[serde(rename = "Ds_Order")]
    reference: String,
    #[serde(rename = "Ds_Amount")]
    amount: String,
    #[serde(rename = "Ds_MerchantCode")]
    merchant: String,
    #[serde(rename = "Ds_Terminal")]
    terminal: String,
    #[serde(rename = "Ds_Currency")]
    currency: String,
    #[serde(rename = "Ds_TransactionType")]
    transaction_type: String,
    #[serde(rename = "Ds_Response")]
    response: String,
}

pub(super) struct Notification {
    pub reference: String,
    pub amount_cents: i32,
    pub collected: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_with_the_per_order_triple_des_key() {
        let key: [u8; 24] = std::array::from_fn(|index| index as u8);
        let config = RedsysConfig::new(
            "999123456",
            "1",
            &STANDARD.encode(key),
            "https://example.test",
        )
        .unwrap();
        let signature = config
            .signature("123456789012", "dGVzdA==")
            .finalize()
            .into_bytes();
        // Independently computed with OpenSSL's des-ede3-cbc and HMAC-SHA256.
        assert_eq!(
            STANDARD.encode(signature),
            "OYJcXdbegnKqMYZq2W+xYe2TvyDFRC59q/sLk+9KbwU="
        );
    }

    #[test]
    fn requires_a_safe_callback_origin() {
        for origin in [
            "http://example.test",
            "https://user:pass@example.test",
            "https://example.test/path",
            "https://example.test/?query",
            "https://example.test/#fragment",
        ] {
            assert!(
                RedsysConfig::new("999123456", "1", &STANDARD.encode([1; 24]), origin).is_err()
            );
        }
    }
}
