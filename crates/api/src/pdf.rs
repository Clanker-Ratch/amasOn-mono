//! Small PDF drawing helpers shared by the documents the API draws (delivery
//! notes, invoices, the audit log export). They use Helvetica, one of the
//! standard PDF fonts, so no font file is embedded, and WinAnsi encoding,
//! which covers Spanish letters and the euro sign. Pictures are JPEG, which
//! PDF embeds as they are, without decoding them.

use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};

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

/// A baseline JPEG picture, checked enough to be embedded in a PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Jpeg {
    pub(crate) bytes: Vec<u8>,
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// 1 for grey, 3 for colour.
    components: u8,
}

impl Jpeg {
    /// Reads the size from the frame header. `None` if the bytes are not a
    /// JPEG with one or three components, which is what a browser writes.
    pub(crate) fn parse(bytes: Vec<u8>) -> Option<Self> {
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

/// The drawing of one page, and the pictures it shows.
pub(crate) struct Page(pub(crate) Content, Vec<Jpeg>);

impl Page {
    pub(crate) fn new() -> Self {
        Self(Content::new(), Vec::new())
    }

    /// Draws the picture in the box whose lower left corner is `(x, y)`.
    pub(crate) fn jpeg(&mut self, picture: &Jpeg, x: f32, y: f32, width: f32, height: f32) {
        let name = format!("Im{}", self.1.len());
        self.1.push(picture.clone());
        self.0
            .save_state()
            .transform([width, 0.0, 0.0, height, x, y])
            .x_object(Name(name.as_bytes()))
            .restore_state();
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
    // Pictures take the ids after the pages.
    let mut next_id = 5 + 2 * pages.len() as i32;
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
        let pictures: Vec<(Ref, Jpeg)> = page
            .1
            .into_iter()
            .map(|picture| {
                next_id += 1;
                (Ref::new(next_id - 1), picture)
            })
            .collect();
        let mut resources = writer.resources();
        resources.fonts().pair(REGULAR, regular).pair(BOLD, bold);
        if !pictures.is_empty() {
            let mut objects = resources.x_objects();
            for (i, (id, _)) in pictures.iter().enumerate() {
                objects.pair(Name(format!("Im{i}").as_bytes()), *id);
            }
        }
        resources.finish();
        writer.finish();
        pdf.stream(*content_id, &page.0.finish());
        for (id, picture) in pictures {
            let mut image = pdf.image_xobject(id, &picture.bytes);
            image.filter(Filter::DctDecode);
            image
                .width(i32::from(picture.width))
                .height(i32::from(picture.height))
                .bits_per_component(8);
            if picture.components == 1 {
                image.color_space().device_gray();
            } else {
                image.color_space().device_rgb();
            }
        }
    }
    for (id, base) in [(regular, "Helvetica"), (bold, "Helvetica-Bold")] {
        pdf.type1_font(id)
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
    }
    pdf.finish()
}

#[cfg(test)]
pub(crate) mod tests {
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

    /// The smallest frame header a JPEG can have: `width` x `height`, grey.
    pub(crate) fn tiny_jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00];
        bytes.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        bytes
    }

    #[test]
    fn reads_the_size_of_a_jpeg() {
        let picture = Jpeg::parse(tiny_jpeg(600, 240)).unwrap();
        assert_eq!((picture.width, picture.height), (600, 240));
        assert!(Jpeg::parse(b"\x89PNG\r\n".to_vec()).is_none());
        assert!(Jpeg::parse(vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00]).is_none());
        assert!(Jpeg::parse(tiny_jpeg(0, 240)).is_none());
    }

    #[test]
    fn embeds_pictures() {
        let mut page = Page::new();
        page.jpeg(
            &Jpeg::parse(tiny_jpeg(6, 2)).unwrap(),
            10.0,
            10.0,
            60.0,
            20.0,
        );
        let bytes = document(vec![page, Page::new()], A4);
        assert!(bytes.windows(10).any(|w| w == b"/DCTDecode"));
        assert!(bytes.windows(4).any(|w| w == b"/Im0"));
    }

    #[test]
    fn writes_every_page() {
        let pages = (0..3).map(|_| Page::new()).collect();
        let bytes = document(pages, A4);
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(8).any(|w| w == b"/Count 3"));
    }
}
