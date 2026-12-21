//! Proof of delivery (APP-03): the receiver shows a DNI or NIE and signs on
//! the screen, whether a driver hands the parcel over or a pickup point does
//! (PO, December 21, 2026). The monolith and shipments-api check it the same
//! way before the signature reaches a delivery note.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;

/// What the signature box of the app sends.
pub const SIGNATURE_PREFIX: &str = "data:image/jpeg;base64,";
/// A signature of 600 x 240 pixels is about 15 KB.
const MAX_SIGNATURE_BYTES: usize = 200 * 1024;
const ID_LETTERS: &[u8; 23] = b"TRWAGMYFPDXBNJZSQVHLCKE";

/// A baseline JPEG picture, checked enough to be embedded in a PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jpeg {
    pub bytes: Vec<u8>,
    pub width: u16,
    pub height: u16,
    /// 1 for grey, 3 for colour.
    pub components: u8,
}

impl Jpeg {
    /// Reads the size from the frame header. `None` if the bytes are not a
    /// JPEG with one or three components, which is what a browser writes.
    pub fn parse(bytes: Vec<u8>) -> Option<Self> {
        if !bytes.starts_with(&[0xFF, 0xD8]) {
            return None;
        }
        let mut at = 2;
        while at + 4 <= bytes.len() {
            if bytes[at] != 0xFF {
                return None;
            }
            let marker = bytes[at + 1];
            let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
            // Start of frame: baseline, extended or progressive.
            if matches!(marker, 0xC0..=0xC2) {
                let frame = bytes.get(at + 4..at + 2 + length)?;
                let height = u16::from_be_bytes([*frame.get(1)?, *frame.get(2)?]);
                let width = u16::from_be_bytes([*frame.get(3)?, *frame.get(4)?]);
                let components = *frame.get(5)?;
                if width == 0 || height == 0 || !matches!(components, 1 | 3) {
                    return None;
                }
                return Some(Self {
                    bytes,
                    width,
                    height,
                    components,
                });
            }
            if length < 2 {
                return None;
            }
            at += 2 + length;
        }
        None
    }
}

/// The receiver's ID and signature, as the app sends them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// DNI or NIE, such as `12345678Z` or `X1234567L`.
    pub id_number: String,
    /// `data:image/jpeg;base64,...`
    pub signature: String,
}

/// A receipt whose ID and signature passed the checks.
pub struct CheckedReceipt {
    pub id_number: String,
    pub signature: Jpeg,
}

/// Why a receipt is refused.
#[derive(Debug, PartialEq, Eq)]
pub enum ReceiptError {
    InvalidIdNumber,
    InvalidSignature,
}

impl Receipt {
    pub fn check(&self) -> Result<CheckedReceipt, ReceiptError> {
        let id_number: String = self
            .id_number
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect::<String>()
            .to_uppercase();
        if !valid_id_number(&id_number) {
            return Err(ReceiptError::InvalidIdNumber);
        }
        let signature = self
            .signature
            .strip_prefix(SIGNATURE_PREFIX)
            .filter(|data| data.len() <= MAX_SIGNATURE_BYTES * 4 / 3 + 4)
            .and_then(|data| STANDARD.decode(data).ok())
            .and_then(Jpeg::parse)
            .ok_or(ReceiptError::InvalidSignature)?;
        Ok(CheckedReceipt {
            id_number,
            signature,
        })
    }
}

/// A DNI (eight digits) or NIE (X, Y or Z and seven digits) with the right
/// control letter, the same rule as the `id_number_valid` column.
pub fn valid_id_number(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 9 || !bytes[1..8].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let first = match bytes[0] {
        b'X' => b'0',
        b'Y' => b'1',
        b'Z' => b'2',
        digit if digit.is_ascii_digit() => digit,
        _ => return false,
    };
    let number = std::iter::once(first)
        .chain(bytes[1..8].iter().copied())
        .fold(0_u32, |number, digit| number * 10 + u32::from(digit - b'0'));
    ID_LETTERS[(number % 23) as usize] == bytes[8]
}

/// Encodes a checked signature as the app sends it, to carry it in an event.
pub fn signature_data(signature: &Jpeg) -> String {
    format!("{SIGNATURE_PREFIX}{}", STANDARD.encode(&signature.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00];
        bytes.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        bytes
    }

    fn receipt(id_number: &str, signature: String) -> Receipt {
        Receipt {
            id_number: id_number.into(),
            signature,
        }
    }

    fn signature() -> String {
        format!("{SIGNATURE_PREFIX}{}", STANDARD.encode(tiny_jpeg(600, 240)))
    }

    #[test]
    fn checks_the_letter_of_a_dni_or_nie() {
        for id in [
            "12345678Z",
            "00000000T",
            "X1234567L",
            "Y1234567X",
            "Z1234567R",
        ] {
            assert!(valid_id_number(id), "{id}");
        }
        for id in [
            "12345678A",
            "1234567Z",
            "123456789",
            "W1234567L",
            "X123456AL",
            "",
        ] {
            assert!(!valid_id_number(id), "{id}");
        }
    }

    #[test]
    fn accepts_an_id_typed_with_spaces_or_in_lower_case() {
        let checked = receipt(" 12345678-z ", signature()).check().ok().unwrap();
        assert_eq!(checked.id_number, "12345678Z");
        assert_eq!(checked.signature.width, 600);
    }

    #[test]
    fn rejects_a_wrong_id_or_signature() {
        assert_eq!(
            receipt("12345678A", signature()).check().err(),
            Some(ReceiptError::InvalidIdNumber)
        );
        let png = format!("data:image/png;base64,{}", STANDARD.encode(b"\x89PNG"));
        let not_jpeg = format!("{SIGNATURE_PREFIX}{}", STANDARD.encode(b"hello"));
        let huge = format!("{SIGNATURE_PREFIX}{}", "A".repeat(400 * 1024));
        for bad in [
            String::new(),
            png,
            not_jpeg,
            huge,
            format!("{SIGNATURE_PREFIX}!!"),
        ] {
            assert_eq!(
                receipt("12345678Z", bad).check().err(),
                Some(ReceiptError::InvalidSignature)
            );
        }
    }
}
