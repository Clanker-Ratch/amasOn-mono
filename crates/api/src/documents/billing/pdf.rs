//! Draws a delivery note or an invoice on one A4 page.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde_json::{Value, json};

use crate::pdf::{A4, BOLD, Jpeg, Page, REGULAR, document, fit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    DeliveryNote,
    Invoice,
}

impl Kind {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::DeliveryNote => "Delivery note",
            Self::Invoice => "Invoice",
        }
    }

    /// The shared folder that keeps the PDFs of this kind.
    pub(crate) fn folder(self) -> &'static str {
        match self {
            Self::DeliveryNote => "Delivery notes",
            Self::Invoice => "Invoices",
        }
    }

    pub(crate) fn entity(self) -> &'static str {
        match self {
            Self::DeliveryNote => "delivery_note",
            Self::Invoice => "invoice",
        }
    }
}

pub(crate) struct SheetLine {
    pub(crate) description: String,
    pub(crate) quantity: i64,
    pub(crate) unit_price_cents: Option<i64>,
    /// The line's own VAT in hundredths of a percent (21% is 2100), for
    /// invoices drawn from an order, whose products can have different
    /// rates. `None` takes the sheet's `tax_rate`.
    pub(crate) tax_hundredths: Option<u32>,
}

/// The amounts of an invoice, in cents.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Totals {
    pub(crate) base: i64,
    /// VAT of each rate, in hundredths of a percent, from the lowest rate.
    pub(crate) taxes: Vec<(u32, i64)>,
    pub(crate) total: i64,
}

/// A validated form, ready to draw.
pub(crate) struct Sheet {
    pub(crate) kind: Kind,
    pub(crate) number: String,
    pub(crate) date: NaiveDate,
    pub(crate) due_date: Option<NaiveDate>,
    pub(crate) customer_name: String,
    pub(crate) tax_id: String,
    pub(crate) address: String,
    pub(crate) delivery_address: Option<String>,
    pub(crate) lines: Vec<SheetLine>,
    pub(crate) tax_rate: Option<u8>,
    pub(crate) notes: Option<String>,
    /// Who received the goods, on a delivery note signed at delivery.
    pub(crate) received: Option<Received>,
}

/// The receiver's ID and signature, taken when the parcel was handed over.
pub(crate) struct Received {
    pub(crate) id_number: String,
    pub(crate) signature: Jpeg,
    /// Madrid time, such as `21/12/2026 07:51`.
    pub(crate) at: String,
}

impl Sheet {
    /// Base, VAT and total in cents, for invoices. VAT is worked out once
    /// for each rate, as `v_customer_order` does, and rounds half up.
    pub(crate) fn totals(&self) -> Option<Totals> {
        if self.kind != Kind::Invoice {
            return None;
        }
        let sheet_rate = self.tax_rate.map(|rate| u32::from(rate) * 100);
        let mut bases: BTreeMap<u32, i64> = BTreeMap::new();
        for line in &self.lines {
            let rate = line.tax_hundredths.or(sheet_rate)?;
            *bases.entry(rate).or_default() +=
                line.quantity * line.unit_price_cents.unwrap_or_default();
        }
        let base = bases.values().sum();
        let taxes: Vec<(u32, i64)> = bases
            .into_iter()
            .map(|(rate, base)| (rate, (base * i64::from(rate) + 5_000) / 10_000))
            .collect();
        let total = base + taxes.iter().map(|(_, tax)| tax).sum::<i64>();
        Some(Totals { base, taxes, total })
    }

    pub(crate) fn to_json(&self) -> Value {
        json!({
            "number": self.number,
            "date": self.date.to_string(),
            "due_date": self.due_date.map(|date| date.to_string()),
            "customer": {"name": self.customer_name, "tax_id": self.tax_id, "address": self.address},
            "delivery_address": self.delivery_address,
            "lines": self.lines.iter().map(|line| json!({
                "description": line.description,
                "quantity": line.quantity,
                "unit_price_cents": line.unit_price_cents,
                "tax_rate": line.tax_hundredths.map(|rate| f64::from(rate) / 100.0),
            })).collect::<Vec<_>>(),
            "tax_rate": self.tax_rate,
            "total_cents": self.totals().map(|totals| totals.total),
            "notes": self.notes,
            "received": self.received.as_ref().map(|received| json!({
                "id_number": received.id_number,
                "at": received.at,
            })),
        })
    }
}

/// 2100 → "21", 550 → "5.5".
pub(crate) fn percent(hundredths: u32) -> String {
    let units = hundredths / 100;
    match hundredths % 100 {
        0 => units.to_string(),
        cents if cents % 10 == 0 => format!("{units}.{}", cents / 10),
        cents => format!("{units}.{cents:02}"),
    }
}

/// 1234567 → "12,345.67 €".
fn money(cents: i64) -> String {
    let units = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, digit) in units.chars().enumerate() {
        if i > 0 && (units.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped}.{:02} €", cents % 100)
}

fn quantity(value: i64) -> String {
    money(value * 100)
        .trim_end_matches(" €")
        .trim_end_matches(".00")
        .to_owned()
}

const LEFT: f32 = 50.0;
const RIGHT: f32 = 545.0;

pub(crate) fn render(sheet: &Sheet) -> Vec<u8> {
    let mut page = Page::new();
    let invoice = sheet.kind == Kind::Invoice;

    // Header: who issues it and what it is.
    page.0.set_fill_rgb(0.95, 0.55, 0.1);
    page.0.rect(LEFT, 770.0, 6.0, 30.0).fill_nonzero();
    page.0.set_fill_gray(0.0);
    page.text(BOLD, 18.0, LEFT + 14.0, 788.0, "amaSón Logistics");
    page.text(REGULAR, 9.0, LEFT + 14.0, 774.0, "Management and logistics");
    page.right(BOLD, 20.0, RIGHT, 786.0, &sheet.kind.title().to_uppercase());
    page.line(LEFT, RIGHT, 760.0);

    let mut y = 735.0;
    page.text(BOLD, 10.0, LEFT, y, "Number");
    page.text(REGULAR, 10.0, LEFT + 80.0, y, &sheet.number);
    y -= 16.0;
    page.text(BOLD, 10.0, LEFT, y, "Date");
    page.text(
        REGULAR,
        10.0,
        LEFT + 80.0,
        y,
        &sheet.date.format("%d/%m/%Y").to_string(),
    );
    if let Some(due) = sheet.due_date {
        y -= 16.0;
        page.text(BOLD, 10.0, LEFT, y, "Due date");
        page.text(
            REGULAR,
            10.0,
            LEFT + 80.0,
            y,
            &due.format("%d/%m/%Y").to_string(),
        );
    }

    // Customer block on the right.
    let column = 320.0;
    let mut cy = 735.0;
    page.text(BOLD, 10.0, column, cy, "Customer");
    let tax_id = (!sheet.tax_id.is_empty()).then(|| format!("Tax ID: {}", sheet.tax_id));
    for line in [Some(&sheet.customer_name), tax_id.as_ref(), Some(&sheet.address)]
        .into_iter()
        .flatten()
    {
        cy -= 14.0;
        page.text(REGULAR, 10.0, column, cy, &fit(line, 10.0, RIGHT - column));
    }
    if let Some(delivery) = &sheet.delivery_address {
        cy -= 20.0;
        page.text(BOLD, 10.0, column, cy, "Deliver to");
        cy -= 14.0;
        page.text(
            REGULAR,
            10.0,
            column,
            cy,
            &fit(delivery, 10.0, RIGHT - column),
        );
    }

    // Lines.
    let mut y = y.min(cy) - 35.0;
    let (qty_x, price_x, amount_x) = (if invoice { 360.0 } else { RIGHT }, 450.0, RIGHT);
    let description_width = if invoice { 250.0 } else { 400.0 };
    page.0.set_fill_gray(0.92);
    page.0
        .rect(LEFT, y - 6.0, RIGHT - LEFT, 20.0)
        .fill_nonzero();
    page.0.set_fill_gray(0.0);
    page.text(BOLD, 10.0, LEFT + 6.0, y, "Description");
    page.right(BOLD, 10.0, qty_x - 6.0, y, "Quantity");
    if invoice {
        page.right(BOLD, 10.0, price_x, y, "Unit price");
        page.right(BOLD, 10.0, amount_x - 6.0, y, "Amount");
    }
    for line in &sheet.lines {
        y -= 20.0;
        page.text(
            REGULAR,
            10.0,
            LEFT + 6.0,
            y,
            &fit(&line.description, 10.0, description_width),
        );
        page.right(REGULAR, 10.0, qty_x - 6.0, y, &quantity(line.quantity));
        if let Some(price) = line.unit_price_cents {
            page.right(REGULAR, 10.0, price_x, y, &money(price));
            page.right(
                REGULAR,
                10.0,
                amount_x - 6.0,
                y,
                &money(price * line.quantity),
            );
        }
    }
    y -= 12.0;
    page.line(LEFT, RIGHT, y);

    if let Some(totals) = sheet.totals() {
        let mut rows = vec![("Taxable base".to_owned(), totals.base, REGULAR)];
        for (rate, tax) in &totals.taxes {
            rows.push((format!("VAT {}%", percent(*rate)), *tax, REGULAR));
        }
        rows.push(("Total".to_owned(), totals.total, BOLD));
        for (label, value, font) in rows {
            y -= 18.0;
            page.right(font, 11.0, price_x, y, &label);
            page.right(font, 11.0, amount_x - 6.0, y, &money(value));
        }
    }

    if let Some(notes) = &sheet.notes {
        y -= 35.0;
        page.text(BOLD, 10.0, LEFT, y, "Notes");
        y -= 14.0;
        page.text(REGULAR, 9.0, LEFT, y, &fit(notes, 9.0, RIGHT - LEFT));
    }

    if !invoice {
        // Room for the person who receives the goods.
        page.0
            .set_line_width(0.5)
            .rect(320.0, 70.0, RIGHT - 320.0, 70.0)
            .stroke();
        match &sheet.received {
            Some(received) => {
                page.text(
                    REGULAR,
                    9.0,
                    326.0,
                    128.0,
                    &format!("Received by ID {} on {}", received.id_number, received.at),
                );
                // The signature keeps its shape inside the box.
                let (room_w, room_h) = (RIGHT - 320.0 - 12.0, 50.0);
                let picture = &received.signature;
                let scale =
                    (room_w / f32::from(picture.width)).min(room_h / f32::from(picture.height));
                let (w, h) = (
                    f32::from(picture.width) * scale,
                    f32::from(picture.height) * scale,
                );
                page.jpeg(picture, 326.0, 74.0, w, h);
            }
            None => page.text(
                REGULAR,
                9.0,
                326.0,
                128.0,
                "Received by (name, ID and signature)",
            ),
        }
    }
    page.text(
        REGULAR,
        8.0,
        LEFT,
        40.0,
        &format!("{} {}", sheet.kind.title(), sheet.number),
    );

    document(vec![page], A4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_money_and_quantities() {
        assert_eq!(money(0), "0.00 €");
        assert_eq!(money(123_456_789), "1,234,567.89 €");
        assert_eq!(quantity(1_000_000), "1,000,000");
        assert_eq!(
            [percent(2100), percent(550), percent(1005), percent(0)],
            ["21", "5.5", "10.05", "0"]
        );
    }

    #[test]
    fn renders_a_pdf() {
        let sheet = Sheet {
            kind: Kind::Invoice,
            number: "F-1".into(),
            date: NaiveDate::from_ymd_opt(2026, 12, 16).unwrap(),
            due_date: NaiveDate::from_ymd_opt(2026, 12, 31),
            customer_name: "Ferretería Núñez".into(),
            tax_id: "B12345678".into(),
            address: "Calle Mayor 1 (Madrid)".into(),
            delivery_address: None,
            lines: vec![SheetLine {
                description: "Caja".into(),
                quantity: 2,
                unit_price_cents: Some(1000),
                tax_hundredths: None,
            }],
            tax_rate: Some(21),
            notes: None,
            received: None,
        };
        let bytes = render(&sheet);
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(15).any(|w| w == b"WinAnsiEncoding"));
    }

    #[test]
    fn a_signed_delivery_note_shows_the_signature() {
        let sheet = Sheet {
            kind: Kind::DeliveryNote,
            number: "AMS-1".into(),
            date: NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(),
            due_date: None,
            customer_name: "Ana Núñez".into(),
            tax_id: "12345678Z".into(),
            address: "Calle Mayor 1".into(),
            delivery_address: None,
            lines: Vec::new(),
            tax_rate: None,
            notes: None,
            received: Some(Received {
                id_number: "12345678Z".into(),
                signature: Jpeg::parse(crate::pdf::tests::tiny_jpeg(600, 240)).unwrap(),
                at: "21/12/2026 07:51".into(),
            }),
        };
        let bytes = render(&sheet);
        assert!(bytes.windows(10).any(|w| w == b"/DCTDecode"));
        assert!(bytes.windows(15).any(|w| w == b"Received by ID "));
        assert_eq!(sheet.to_json()["received"]["id_number"], "12345678Z");
    }
}
