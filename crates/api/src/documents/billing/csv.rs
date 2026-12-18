//! Billing CSV for Spanish-locale spreadsheets, using the same sheet as the PDF.

use super::pdf::{Sheet, percent};

const HEADER: &str = "number;type;date;due_date;customer_name;tax_id;address;delivery_address;line;description;quantity;unit_price;line_total";

pub(super) fn render(sheet: &Sheet) -> Vec<u8> {
    let mut csv = format!("\u{feff}{HEADER}\r\n");
    let date = sheet.date.to_string();
    let due = sheet
        .due_date
        .map(|date| date.to_string())
        .unwrap_or_default();
    let prefix = [
        sheet.number.as_str(),
        sheet.kind.entity(),
        &date,
        &due,
        &sheet.customer_name,
        &sheet.tax_id,
        &sheet.address,
        sheet.delivery_address.as_deref().unwrap_or_default(),
    ]
    .map(text)
    .join(";");

    for (index, line) in sheet.lines.iter().enumerate() {
        let price = line.unit_price_cents.map(money).unwrap_or_default();
        let total = line
            .unit_price_cents
            .map(|price| money(price * line.quantity))
            .unwrap_or_default();
        row(
            &mut csv,
            &prefix,
            [
                &(index + 1).to_string(),
                &text(&line.description),
                &line.quantity.to_string(),
                &price,
                &total,
            ],
        );
    }
    if let Some(totals) = sheet.totals() {
        row(
            &mut csv,
            &prefix,
            ["", "Taxable base", "", "", &money(totals.base)],
        );
        let several = totals.taxes.len() > 1;
        for (rate, tax) in &totals.taxes {
            // One rate keeps the plain label of hand-filled invoices.
            let label = if several {
                format!("VAT {}%", percent(*rate))
            } else {
                "VAT".to_owned()
            };
            row(&mut csv, &prefix, ["", &label, "", "", &money(*tax)]);
        }
        row(
            &mut csv,
            &prefix,
            ["", "Total", "", "", &money(totals.total)],
        );
    }
    csv.into_bytes()
}

fn row(csv: &mut String, prefix: &str, values: [&str; 5]) {
    csv.push_str(prefix);
    for value in values {
        csv.push(';');
        csv.push_str(value);
    }
    csv.push_str("\r\n");
}

fn money(cents: i64) -> String {
    format!("{},{:02}", cents / 100, cents % 100)
}

fn text(value: &str) -> String {
    let mut escaped = String::new();
    if value.trim_start().starts_with(['=', '+', '-', '@']) {
        escaped.push('\'');
    }
    escaped.push_str(value);
    if escaped.contains([';', '"', '\r', '\n']) {
        format!("\"{}\"", escaped.replace('"', "\"\""))
    } else {
        escaped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::billing::{pdf::Kind, tests::form, validate};

    #[test]
    fn quotes_separators_and_neutralizes_formulas_in_text() {
        assert_eq!(text("ACME; \"north\""), "\"ACME; \"\"north\"\"\"");
        assert_eq!(text("A\nB"), "\"A\nB\"");
        for prefix in ['=', '+', '-', '@'] {
            let input = format!("{prefix}A1");
            assert_eq!(text(&input), format!("'{input}"));
        }
        assert_eq!(text("  =A1"), "'  =A1");
    }

    #[test]
    fn invoice_rows_use_decimal_comma_and_the_pdf_totals() {
        let mut sheet = validate(form(Kind::Invoice), Kind::Invoice).unwrap();
        sheet.number = "F26-0001".into();
        let csv = String::from_utf8(render(&sheet)).unwrap();
        assert_eq!(
            csv.split("\r\n").next().unwrap(),
            format!("\u{feff}{HEADER}")
        );
        assert!(csv.contains("F26-0001;invoice;2026-12-16;2026-12-16;Ferretería Núñez;B12345678;Calle Mayor 1, Madrid;;1;Caja de tornillos;3;12,50;37,50\r\n"));
        assert!(csv.contains(";;Taxable base;;;37,50\r\n"));
        assert!(csv.contains(";;VAT;;;7,88\r\n"));
        assert!(csv.ends_with(";;Total;;;45,38\r\n"));
    }

    #[test]
    fn delivery_notes_leave_the_price_columns_empty() {
        let sheet = validate(form(Kind::DeliveryNote), Kind::DeliveryNote).unwrap();
        let csv = String::from_utf8(render(&sheet)).unwrap();
        assert!(csv.ends_with(";Calle Mayor 1, Madrid;1;Caja de tornillos;3;;\r\n"));
        assert_eq!(csv.lines().count(), 2);
    }
}
