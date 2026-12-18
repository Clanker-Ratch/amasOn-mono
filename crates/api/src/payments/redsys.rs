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

    const REFERENCE: &str = "123456789012";

    fn config() -> RedsysConfig {
        let key: [u8; 24] = std::array::from_fn(|index| index as u8);
        RedsysConfig::new(
            "999123456",
            "1",
            &STANDARD.encode(key),
            "https://example.test",
        )
        .unwrap()
    }

    /// A response as Redsys sends it, signed with the key of the order.
    fn response(config: &RedsysConfig, changes: serde_json::Value) -> SignedForm {
        let mut payload = serde_json::json!({
            "Ds_Order": REFERENCE,
            "Ds_Amount": "1250",
            "Ds_MerchantCode": "999123456",
            "Ds_Terminal": "001",
            "Ds_Currency": "978",
            "Ds_TransactionType": "0",
            "Ds_Response": "0000",
        });
        for (key, value) in changes.as_object().unwrap() {
            payload[key] = value.clone();
        }
        let parameters = URL_SAFE.encode(serde_json::to_vec(&payload).unwrap());
        let reference = payload["Ds_Order"].as_str().unwrap();
        let signature = URL_SAFE.encode(
            config
                .signature(reference, &parameters)
                .finalize()
                .into_bytes(),
        );
        SignedForm {
            version: VERSION.into(),
            parameters,
            signature,
        }
    }

    #[test]
    fn rejects_bad_merchant_terminal_and_key() {
        let key = STANDARD.encode([1; 24]);
        for merchant in ["99912345", "9991234567", "99912345a", ""] {
            assert!(RedsysConfig::new(merchant, "1", &key, "https://example.test").is_err());
        }
        for terminal in ["0", "100", "-1", "abc", ""] {
            assert!(
                RedsysConfig::new("999123456", terminal, &key, "https://example.test").is_err()
            );
        }
        for key in [
            STANDARD.encode([1; 16]),
            STANDARD.encode([1; 32]),
            "no base64!".into(),
        ] {
            assert!(RedsysConfig::new("999123456", "1", &key, "https://example.test").is_err());
        }
    }

    #[test]
    fn accepts_a_local_http_origin_and_drops_the_trailing_slash() {
        let key = STANDARD.encode([1; 24]);
        for origin in ["http://localhost:8080", "http://127.0.0.1:8080/"] {
            assert!(RedsysConfig::new("999123456", "1", &key, origin).is_ok());
        }
        let config = RedsysConfig::new("999123456", "1", &key, "https://example.test/").unwrap();
        assert!(
            config
                .checkout_url(REFERENCE)
                .starts_with("https://example.test/api/v1/payments/redsys/checkout/")
        );
    }

    #[test]
    fn the_order_form_carries_the_amount_reference_and_a_valid_signature() {
        let config = config();
        let form = config.order(REFERENCE, 1250).unwrap();
        assert_eq!(form.version, "HMAC_SHA256_V1");
        let parameters: serde_json::Value =
            serde_json::from_slice(&STANDARD.decode(&form.parameters).unwrap()).unwrap();
        assert_eq!(parameters["DS_MERCHANT_AMOUNT"], "1250");
        assert_eq!(parameters["DS_MERCHANT_ORDER"], REFERENCE);
        assert_eq!(parameters["DS_MERCHANT_CURRENCY"], "978");
        assert_eq!(parameters["DS_MERCHANT_TRANSACTIONTYPE"], "0");
        assert_eq!(
            parameters["DS_MERCHANT_MERCHANTURL"],
            "https://example.test/api/v1/payments/redsys/notification"
        );
        config
            .signature(REFERENCE, &form.parameters)
            .verify_slice(&STANDARD.decode(&form.signature).unwrap())
            .unwrap();
    }

    #[test]
    fn the_signature_depends_on_the_order_and_on_the_parameters() {
        let config = config();
        let base = config
            .signature(REFERENCE, "dGVzdA==")
            .finalize()
            .into_bytes();
        let other_order = config
            .signature("123456789013", "dGVzdA==")
            .finalize()
            .into_bytes();
        let other_parameters = config
            .signature(REFERENCE, "dGVzdB==")
            .finalize()
            .into_bytes();
        assert_ne!(base, other_order);
        assert_ne!(base, other_parameters);
    }

    #[test]
    fn accepts_a_signed_approved_notification() {
        let config = config();
        let notification = config
            .notification(&response(&config, serde_json::json!({})))
            .unwrap();
        assert_eq!(notification.reference, REFERENCE);
        assert_eq!(notification.amount_cents, 1250);
        assert!(notification.collected);
    }

    #[test]
    fn a_declined_notification_is_valid_but_not_collected() {
        let config = config();
        for code in ["0000", "0099", "0101", "0184", "9915", "0900"] {
            let form = response(&config, serde_json::json!({ "Ds_Response": code }));
            let notification = config.notification(&form).unwrap();
            assert_eq!(
                notification.collected,
                code.starts_with("00"),
                "code {code}"
            );
        }
    }

    #[test]
    fn rejects_a_notification_signed_with_another_key() {
        let config = config();
        let other = RedsysConfig::new(
            "999123456",
            "1",
            &STANDARD.encode([9; 24]),
            "https://example.test",
        )
        .unwrap();
        assert!(
            config
                .notification(&response(&other, serde_json::json!({})))
                .is_err()
        );
    }

    #[test]
    fn rejects_a_notification_with_tampered_parameters_or_signature() {
        let config = config();
        // A different amount under the signature of the original one.
        let original = response(&config, serde_json::json!({}));
        let tampered = response(&config, serde_json::json!({ "Ds_Amount": "1" }));
        let forged = SignedForm {
            version: original.version.clone(),
            parameters: tampered.parameters,
            signature: original.signature.clone(),
        };
        assert!(config.notification(&forged).is_err());

        for signature in ["", "AAAA", "not base64!", &original.signature[1..]] {
            let form = SignedForm {
                version: original.version.clone(),
                parameters: original.parameters.clone(),
                signature: signature.into(),
            };
            assert!(config.notification(&form).is_err(), "signature {signature}");
        }
    }

    #[test]
    fn rejects_the_signature_of_another_order() {
        let config = config();
        let first = response(&config, serde_json::json!({}));
        let second = response(&config, serde_json::json!({ "Ds_Order": "123456789013" }));
        let mixed = SignedForm {
            version: first.version,
            parameters: first.parameters,
            signature: second.signature,
        };
        assert!(config.notification(&mixed).is_err());
    }

    #[test]
    fn rejects_a_notification_with_the_wrong_version_or_garbage() {
        let config = config();
        let mut form = response(&config, serde_json::json!({}));
        form.version = "HMAC_SHA512_V2".into();
        assert!(config.notification(&form).is_err());

        let garbage = SignedForm {
            version: VERSION.into(),
            parameters: URL_SAFE.encode(b"not json"),
            signature: String::new(),
        };
        assert!(config.notification(&garbage).is_err());
        let not_base64 = SignedForm {
            version: VERSION.into(),
            parameters: "%%%".into(),
            signature: String::new(),
        };
        assert!(config.notification(&not_base64).is_err());
    }

    #[test]
    fn rejects_a_signed_notification_for_another_merchant_terminal_currency_or_type() {
        let config = config();
        for change in [
            serde_json::json!({ "Ds_MerchantCode": "999123457" }),
            serde_json::json!({ "Ds_Terminal": "002" }),
            serde_json::json!({ "Ds_Terminal": "x" }),
            serde_json::json!({ "Ds_Currency": "840" }),
            serde_json::json!({ "Ds_TransactionType": "3" }),
        ] {
            let form = response(&config, change.clone());
            assert!(config.notification(&form).is_err(), "{change}");
        }
    }

    #[test]
    fn rejects_a_signed_notification_with_an_unusable_amount_reference_or_response() {
        let config = config();
        for change in [
            serde_json::json!({ "Ds_Amount": "0" }),
            serde_json::json!({ "Ds_Amount": "-100" }),
            serde_json::json!({ "Ds_Amount": "12.50" }),
            serde_json::json!({ "Ds_Amount": "99999999999" }),
            serde_json::json!({ "Ds_Amount": "" }),
            serde_json::json!({ "Ds_Order": "12345" }),
            serde_json::json!({ "Ds_Order": "12345678901a" }),
            serde_json::json!({ "Ds_Response": "00" }),
            serde_json::json!({ "Ds_Response": "00a0" }),
            serde_json::json!({ "Ds_Response": "00000" }),
        ] {
            let form = response(&config, change.clone());
            assert!(config.notification(&form).is_err(), "{change}");
        }
    }

    #[test]
    fn the_same_notification_is_valid_every_time_so_the_caller_must_deduplicate() {
        // The signature has no nonce: replay protection belongs to the payment
        // record (integration tests), not to this parser.
        let config = config();
        let form = response(&config, serde_json::json!({}));
        assert!(config.notification(&form).is_ok());
        assert!(config.notification(&form).is_ok());
    }

    #[test]
    fn the_checkout_proof_only_opens_its_own_reference() {
        let config = config();
        let url = config.checkout_url(REFERENCE);
        let proof = url.split("proof=").nth(1).unwrap();
        assert!(config.valid_proof(REFERENCE, proof));
        assert!(!config.valid_proof("123456789013", proof));
        assert!(!config.valid_proof(REFERENCE, ""));
        assert!(!config.valid_proof(REFERENCE, "AAAA"));
        assert!(!config.valid_proof(REFERENCE, "%%%"));
        // A well-formed proof is useless for a reference that is not twelve digits.
        assert!(!config.valid_proof("12345", proof));
    }

    #[test]
    fn a_proof_from_another_key_is_refused() {
        let other = RedsysConfig::new(
            "999123456",
            "1",
            &STANDARD.encode([9; 24]),
            "https://example.test",
        )
        .unwrap();
        let url = other.checkout_url(REFERENCE);
        let proof = url.split("proof=").nth(1).unwrap();
        assert!(!config().valid_proof(REFERENCE, proof));
    }

    #[test]
    fn only_twelve_digit_references_are_valid() {
        assert!(valid_reference("000000000001"));
        for reference in [
            "",
            "12345678901",
            "1234567890123",
            "12345678901a",
            "１２３４５６７８９０１２",
        ] {
            assert!(!valid_reference(reference), "{reference}");
        }
    }
}
