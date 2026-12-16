//! Draws a delivery note or an invoice on one A4 page. It uses Helvetica, one
//! of the standard PDF fonts, so no font file is embedded, and WinAnsi
//! encoding, which covers Spanish letters and the euro sign.

use chrono::NaiveDate;
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};
use serde_json::{Value, json};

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
}

impl Sheet {
    /// Base, VAT and total in cents, for invoices. VAT rounds half up.
    pub(crate) fn totals(&self) -> Option<(i64, i64, i64)> {
        let rate = i64::from(self.tax_rate?);
        let base: i64 = self
            .lines
            .iter()
            .map(|line| line.quantity * line.unit_price_cents.unwrap_or_default())
            .sum();
        let tax = (base * rate + 50) / 100;
        Some((base, tax, base + tax))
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
            })).collect::<Vec<_>>(),
            "tax_rate": self.tax_rate,
            "total_cents": self.totals().map(|(_, _, total)| total),
            "notes": self.notes,
        })
    }
}

/// Whether the character can be written with WinAnsi encoding.
pub(crate) fn printable(c: char) -> bool {
    winansi(c).is_some()
}

fn winansi(c: char) -> Option<u8> {
    match c {
        ' '..='~' | '\u{A0}'..='\u{FF}' => u8::try_from(u32::from(c)).ok(),
        '€' => Some(0x80),
        '…' => Some(0x85),
        '‘' => Some(0x91),
        '’' => Some(0x92),
        '“' => Some(0x93),
        '”' => Some(0x94),
        '–' => Some(0x96),
        '—' => Some(0x97),
        _ => None,
    }
}

fn encode(text: &str) -> Vec<u8> {
    text.chars().map(|c| winansi(c).unwrap_or(b'?')).collect()
}

/// Helvetica advance widths of printable ASCII, in thousandths of the size.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn width(text: &str, size: f32) -> f32 {
    let units: u32 = text
        .chars()
        .map(|c| match c {
            ' '..='~' => u32::from(WIDTHS[c as usize - 32]),
            _ => 556,
        })
        .sum();
    units as f32 * size / 1000.0
}

/// Cuts the text with an ellipsis so it fits in `max` points.
fn fit(text: &str, size: f32, max: f32) -> String {
    if width(text, size) <= max {
        return text.to_owned();
    }
    let mut cut = String::new();
    for c in text.chars() {
        if width(&format!("{cut}{c}…"), size) > max {
            break;
        }
        cut.push(c);
    }
    format!("{}…", cut.trim_end())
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

const REGULAR: Name<'static> = Name(b"F1");
const BOLD: Name<'static> = Name(b"F2");
const LEFT: f32 = 50.0;
const RIGHT: f32 = 545.0;

struct Page(Content);

impl Page {
    fn text(&mut self, font: Name, size: f32, x: f32, y: f32, text: &str) {
        self.0
            .begin_text()
            .set_font(font, size)
            .next_line(x, y)
            .show(Str(&encode(text)))
            .end_text();
    }

    fn right(&mut self, font: Name, size: f32, x: f32, y: f32, text: &str) {
        self.text(font, size, x - width(text, size), y, text);
    }

    fn rule(&mut self, y: f32) {
        self.0
            .set_line_width(0.5)
            .move_to(LEFT, y)
            .line_to(RIGHT, y)
            .stroke();
    }
}

pub(crate) fn render(sheet: &Sheet) -> Vec<u8> {
    let mut page = Page(Content::new());
    let invoice = sheet.kind == Kind::Invoice;

    // Header: who issues it and what it is.
    page.0.set_fill_rgb(0.95, 0.55, 0.1);
    page.0.rect(LEFT, 770.0, 6.0, 30.0).fill_nonzero();
    page.0.set_fill_gray(0.0);
    page.text(BOLD, 18.0, LEFT + 14.0, 788.0, "amaSón Logistics");
    page.text(REGULAR, 9.0, LEFT + 14.0, 774.0, "Management and logistics");
    page.right(BOLD, 20.0, RIGHT, 786.0, &sheet.kind.title().to_uppercase());
    page.rule(760.0);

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
    for line in [
        &sheet.customer_name,
        &format!("Tax ID: {}", sheet.tax_id),
        &sheet.address,
    ] {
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
    page.rule(y);

    if let (Some((base, tax, total)), Some(rate)) = (sheet.totals(), sheet.tax_rate) {
        for (label, value, font) in [
            ("Taxable base".to_owned(), base, REGULAR),
            (format!("VAT {rate}%"), tax, REGULAR),
            ("Total".to_owned(), total, BOLD),
        ] {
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
        page.text(
            REGULAR,
            9.0,
            326.0,
            128.0,
            "Received by (name, ID and signature)",
        );
    }
    page.text(
        REGULAR,
        8.0,
        LEFT,
        40.0,
        &format!("{} {}", sheet.kind.title(), sheet.number),
    );

    let mut pdf = Pdf::new();
    let (catalog, tree, page_id, regular, bold, content) = (
        Ref::new(1),
        Ref::new(2),
        Ref::new(3),
        Ref::new(4),
        Ref::new(5),
        Ref::new(6),
    );
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree).kids([page_id]).count(1);
    let mut writer = pdf.page(page_id);
    writer
        .media_box(Rect::new(0.0, 0.0, 595.0, 842.0))
        .parent(tree)
        .contents(content);
    writer
        .resources()
        .fonts()
        .pair(REGULAR, regular)
        .pair(BOLD, bold);
    writer.finish();
    for (id, base) in [(regular, "Helvetica"), (bold, "Helvetica-Bold")] {
        pdf.type1_font(id)
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
    }
    pdf.stream(content, &page.0.finish());
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_money_and_quantities() {
        assert_eq!(money(0), "0.00 €");
        assert_eq!(money(123_456_789), "1,234,567.89 €");
        assert_eq!(quantity(1_000_000), "1,000,000");
    }

    #[test]
    fn writes_spanish_text_in_winansi() {
        assert_eq!(encode("Núñez 5€"), b"N\xfa\xf1ez 5\x80");
        assert!(!printable('😀'));
    }

    #[test]
    fn cuts_long_text() {
        let long = "a".repeat(200);
        let cut = fit(&long, 10.0, 100.0);
        assert!(cut.ends_with('…'));
        assert!(width(&cut, 10.0) <= 100.0);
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
            }],
            tax_rate: Some(21),
            notes: None,
        };
        let bytes = render(&sheet);
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(15).any(|w| w == b"WinAnsiEncoding"));
    }
}
