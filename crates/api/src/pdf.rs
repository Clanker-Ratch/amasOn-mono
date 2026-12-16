//! Small PDF drawing helpers shared by the documents the API draws (delivery
//! notes, invoices, the audit log export). They use Helvetica, one of the
//! standard PDF fonts, so no font file is embedded, and WinAnsi encoding,
//! which covers Spanish letters and the euro sign.

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

pub(crate) const REGULAR: Name<'static> = Name(b"F1");
pub(crate) const BOLD: Name<'static> = Name(b"F2");

/// A4 portrait, in points.
pub(crate) const A4: (f32, f32) = (595.0, 842.0);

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

pub(crate) fn width(text: &str, size: f32) -> f32 {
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
pub(crate) fn fit(text: &str, size: f32, max: f32) -> String {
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

/// The drawing of one page.
pub(crate) struct Page(pub(crate) Content);

impl Page {
    pub(crate) fn new() -> Self {
        Self(Content::new())
    }

    pub(crate) fn text(&mut self, font: Name, size: f32, x: f32, y: f32, text: &str) {
        self.0
            .begin_text()
            .set_font(font, size)
            .next_line(x, y)
            .show(Str(&encode(text)))
            .end_text();
    }

    /// Text that ends at `x`.
    pub(crate) fn right(&mut self, font: Name, size: f32, x: f32, y: f32, text: &str) {
        self.text(font, size, x - width(text, size), y, text);
    }

    /// A thin horizontal line.
    pub(crate) fn line(&mut self, from: f32, to: f32, y: f32) {
        self.0
            .set_line_width(0.5)
            .move_to(from, y)
            .line_to(to, y)
            .stroke();
    }
}

/// Writes the pages, all of the same size, as one PDF file.
pub(crate) fn document(pages: Vec<Page>, (width, height): (f32, f32)) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let (catalog, tree, regular, bold) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4));
    // Each page takes two ids: the page and its content stream.
    let ids: Vec<(Ref, Ref)> = (0..pages.len() as i32)
        .map(|i| (Ref::new(5 + 2 * i), Ref::new(6 + 2 * i)))
        .collect();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(ids.iter().map(|(page, _)| *page))
        .count(pages.len() as i32);
    for (page, (page_id, content_id)) in pages.into_iter().zip(&ids) {
        let mut writer = pdf.page(*page_id);
        writer
            .media_box(Rect::new(0.0, 0.0, width, height))
            .parent(tree)
            .contents(*content_id);
        writer
            .resources()
            .fonts()
            .pair(REGULAR, regular)
            .pair(BOLD, bold);
        writer.finish();
        pdf.stream(*content_id, &page.0.finish());
    }
    for (id, base) in [(regular, "Helvetica"), (bold, "Helvetica-Bold")] {
        pdf.type1_font(id)
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
    }
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn writes_every_page() {
        let pages = (0..3).map(|_| Page::new()).collect();
        let bytes = document(pages, A4);
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(8).any(|w| w == b"/Count 3"));
    }
}
