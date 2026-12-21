use api::payments::RedsysConfig;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::ZeroPadding};
use des::TdesEde3;
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;

const KEY: [u8; 24] = [7; 24];

pub fn config() -> RedsysConfig {
    RedsysConfig::new(
        "999123456",
        "1",
        &STANDARD.encode(KEY),
        "https://example.test",
    )
    .unwrap()
}

pub fn signed_response(reference: &str, amount: i32, response: &str, tampered: bool) -> String {
    let params = URL_SAFE_NO_PAD.encode(
        json!({
            "Ds_Order": reference, "Ds_Amount": amount.to_string(), "Ds_Response": response,
            "Ds_MerchantCode": "999123456", "Ds_Terminal": "001", "Ds_Currency": "978",
            "Ds_TransactionType": "0"
        })
        .to_string(),
    );
    let mut buffer = [0; 16];
    buffer[..reference.len()].copy_from_slice(reference.as_bytes());
    let derived_key = cbc::Encryptor::<TdesEde3>::new(&KEY.into(), &[0; 8].into())
        .encrypt_padded_mut::<ZeroPadding>(&mut buffer, reference.len())
        .unwrap();
    let mut hmac = Hmac::<Sha256>::new_from_slice(derived_key).unwrap();
    hmac.update(params.as_bytes());
    let mut signature = hmac.finalize().into_bytes();
    if tampered {
        signature[0] ^= 1;
    }
    format!(
        "Ds_SignatureVersion=HMAC_SHA256_V1&Ds_MerchantParameters={params}&Ds_Signature={}",
        URL_SAFE_NO_PAD.encode(signature)
    )
}
