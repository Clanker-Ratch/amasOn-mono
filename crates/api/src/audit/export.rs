//! `GET /api/v1/audit-log/export`: every entry that matches the filters, as a
//! CSV or a PDF file, so the administrator can keep or hand over the log.

use axum::{
    body::Body,
    extract::{Query, State, rejection::QueryRejection},
    http::header,
    response::Response,
};
use chrono::{DateTime, Utc};
use domain::time::to_madrid_string;
use serde::Deserialize;
use serde_json::json;

use super::{Criteria, Entry, Outcome, Reader, db_error, reader, search};
use crate::documents::csv_text;
use crate::pdf::{A4, BOLD, Page, REGULAR, document, fit};
use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

/// The most entries one file holds. Past it the person narrows the filters,
/// rather than the API building a file of thousands of pages.
const MAX_ENTRIES: u32 = 5_000;

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Format {
    Csv,
    Pdf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportFilters {
    format: Format,
    user: Option<i32>,
    entity: Option<String>,
    action: Option<String>,
    result: Option<Outcome>,
    from: Option<String>,
    before: Option<String>,
}

pub(super) async fn export(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    filters: Result<Query<ExportFilters>, QueryRejection>,
) -> Result<Response, AppError> {
    let Query(filters) = filters?;
    let criteria = Criteria::new(
        filters.user,
        filters.entity,
        filters.action,
        filters.result,
        filters.from.as_deref(),
        filters.before.as_deref(),
    )?;
    let reader = reader(&state, &caller).await?;
    // One more than the cap tells a full file from a cut one.
    let entries = search(&state, &criteria, MAX_ENTRIES + 1, 0).await?;
    if entries.len() > MAX_ENTRIES as usize {
        return Err(AppError::Unprocessable {
            code: "EXPORT_TOO_LARGE",
            message: format!(
                "More than {MAX_ENTRIES} entries match. Narrow the filters to export them."
            ),
        });
    }

    let now = Utc::now();
    let (file, mime, extension) = match filters.format {
        Format::Csv => (csv(&entries), "text/csv; charset=utf-8", "csv"),
        Format::Pdf => (
            pdf(&entries, &criteria, &reader, now),
            "application/pdf",
            "pdf",
        ),
    };

    // Taking the log out of the app is itself recorded.
    sqlx::query(&sql(
        "INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_before, data_after, occurred_at)
         VALUES (?, 'download', 'audit_log', NULL, NULL, ?, UTC_TIMESTAMP(3))",
    ))
    .bind(caller.user_id)
    .bind(
        json!({
            "format": extension,
            "entries": entries.len(),
            "filters": {
                "user": criteria.user,
                "entity": criteria.entity,
                "action": criteria.action,
                "result": criteria.result.map(Outcome::as_str),
                "from": criteria.from.as_ref().map(to_madrid_string),
                "before": criteria.before.as_ref().map(to_madrid_string),
            },
        })
        .to_string(),
    )
    .execute(&state.database)
    .await
    .map_err(db_error)?;

    let name = format!(
        "audit-log-{}.{extension}",
        to_madrid_string(&now)[..16].replace([':', 'T'], "")
    );
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(file))
        .map_err(|_| AppError::Internal("Audit export response could not be built".into()))
}

/// The columns of the page, for Spanish-locale spreadsheets (`;` separator,
/// with a BOM so they read it as UTF-8), like the billing CSV.
const CSV_HEADER: &str = "id;date;user_id;user_email;action;entity;record_id;process";

fn csv(entries: &[Entry]) -> Vec<u8> {
    let mut file = format!("\u{feff}{CSV_HEADER}\r\n");
    for entry in entries {
        let cells = [
            entry.id.to_string(),
            to_madrid_string(&entry.occurred_at),
            entry.user_id.to_string(),
            csv_text(&entry.user_email),
            csv_text(&entry.action),
            csv_text(&entry.entity),
            entry.entity_id.map(|id| id.to_string()).unwrap_or_default(),
            entry.process.as_deref().map(csv_text).unwrap_or_default(),
        ];
        file.push_str(&cells.join(";"));
        file.push_str("\r\n");
    }
    file.into_bytes()
}

const LEFT: f32 = 40.0;
const RIGHT: f32 = 555.0;
const TOP: f32 = 800.0;
const BOTTOM: f32 = 50.0;
const ROW: f32 = 15.0;
/// Where each column starts, and how wide it may be.
const TABLE: [(&str, f32, f32); 5] = [
    ("Date (Madrid)", LEFT, 105.0),
    ("User", 145.0, 150.0),
    ("Action", 295.0, 60.0),
    ("Entity", 355.0, 80.0),
    ("Record", RIGHT, 120.0),
];

/// "2026-12-16T12:25:03+01:00" → "2026-12-16 12:25:03".
fn local(value: &DateTime<Utc>) -> String {
    to_madrid_string(value)[..19].replace('T', " ")
}

fn pdf(entries: &[Entry], criteria: &Criteria, reader: &Reader, now: DateTime<Utc>) -> Vec<u8> {
    let mut filters = Vec::new();
    if let Some(user) = criteria.user {
        filters.push(format!("user #{user}"));
    }
    if let Some(entity) = &criteria.entity {
        filters.push(format!("entity {entity}"));
    }
    if let Some(action) = &criteria.action {
        filters.push(format!("action {action}"));
    }
    if let Some(result) = criteria.result {
        filters.push(format!("result {}", result.as_str()));
    }
    if let Some(from) = &criteria.from {
        filters.push(format!("from {}", local(from)));
    }
    if let Some(before) = &criteria.before {
        filters.push(format!("before {}", local(before)));
    }
    let scope = "Activity of everyone except customers";
    let filters = if filters.is_empty() {
        "no filters".to_owned()
    } else {
        filters.join(", ")
    };

    let mut pages = Vec::new();
    let mut rows = entries.iter().peekable();
    loop {
        let mut page = Page::new();
        let mut y = TOP;
        if pages.is_empty() {
            page.0.set_fill_rgb(0.95, 0.55, 0.1);
            page.0.rect(LEFT, y - 12.0, 6.0, 30.0).fill_nonzero();
            page.0.set_fill_gray(0.0);
            page.text(BOLD, 18.0, LEFT + 14.0, y, "amaSón · Audit log");
            y -= 26.0;
            page.text(
                REGULAR,
                9.0,
                LEFT,
                y,
                &fit(&format!("{scope}, {filters}."), 9.0, RIGHT - LEFT),
            );
            y -= 13.0;
            page.text(
                REGULAR,
                9.0,
                LEFT,
                y,
                &fit(
                    &format!(
                        "Exported {} by {} · {} entries, newest first.",
                        local(&now),
                        reader.email,
                        entries.len()
                    ),
                    9.0,
                    RIGHT - LEFT,
                ),
            );
            y -= 24.0;
        }

        page.0.set_fill_gray(0.92);
        page.0
            .rect(LEFT, y - 5.0, RIGHT - LEFT, ROW + 2.0)
            .fill_nonzero();
        page.0.set_fill_gray(0.0);
        for (index, (title, x, _)) in TABLE.iter().enumerate() {
            if index == TABLE.len() - 1 {
                page.right(BOLD, 9.0, *x - 4.0, y, title);
            } else {
                page.text(BOLD, 9.0, *x + 4.0, y, title);
            }
        }
        y -= ROW + 2.0;

        if entries.is_empty() {
            page.text(
                REGULAR,
                9.0,
                LEFT + 4.0,
                y,
                "No activity matches these filters.",
            );
        }
        while y > BOTTOM + ROW {
            let Some(entry) = rows.next() else { break };
            // A record id, or the process for started, abandoned and failed ones.
            let record = entry
                .entity_id
                .map(|id| id.to_string())
                .or_else(|| entry.process.clone())
                .unwrap_or("—".into());
            let cells = [
                local(&entry.occurred_at),
                entry.user_email.clone(),
                entry.action.clone(),
                entry.entity.clone(),
            ];
            for ((_, x, width), text) in TABLE.iter().zip(&cells) {
                page.text(REGULAR, 9.0, x + 4.0, y, &fit(text, 9.0, width - 8.0));
            }
            page.right(
                REGULAR,
                9.0,
                RIGHT - 4.0,
                y,
                &fit(&record, 9.0, 120.0 - 8.0),
            );
            y -= ROW;
        }
        pages.push(page);
        if rows.peek().is_none() {
            break;
        }
    }

    let total = pages.len();
    for (number, page) in pages.iter_mut().enumerate() {
        page.line(LEFT, RIGHT, BOTTOM - 10.0);
        page.text(REGULAR, 8.0, LEFT, BOTTOM - 24.0, "amaSón · Audit log");
        page.right(
            REGULAR,
            8.0,
            RIGHT,
            BOTTOM - 24.0,
            &format!("Page {} of {total}", number + 1),
        );
    }
    document(pages, A4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn entry(id: i64, email: &str) -> Entry {
        Entry {
            id,
            user_id: 3,
            user_email: email.into(),
            action: "download".into(),
            entity: "document".into(),
            entity_id: Some(41),
            process: None,
            occurred_at: Utc.with_ymd_and_hms(2026, 12, 16, 11, 25, 3).unwrap(),
        }
    }

    fn reader() -> Reader {
        Reader {
            email: "admin@amason.com".into(),
        }
    }

    #[test]
    fn spreads_the_pdf_over_numbered_pages() {
        let criteria =
            Criteria::new(Some(3), Some("document".into()), None, None, None, None).unwrap();
        let entries: Vec<Entry> = (0..120).map(|id| entry(id, "ana@amason.com")).collect();
        let bytes = pdf(&entries, &criteria, &reader(), Utc::now());
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(8).any(|w| w == b"/Count 3"));
        assert!(bytes.windows(11).any(|w| w == b"Page 3 of 3"));
    }

    #[test]
    fn the_csv_has_one_row_per_entry_and_no_formulas() {
        let mut process = entry(7, "=cmd@amason.com");
        process.entity_id = None;
        process.process = Some("Send; parcel".into());
        let file = String::from_utf8(csv(&[entry(8, "ana@amason.com"), process])).unwrap();
        let lines: Vec<&str> = file.split("\r\n").collect();
        assert_eq!(lines[0], format!("\u{feff}{CSV_HEADER}"));
        assert_eq!(
            lines[1],
            "8;2026-12-16T12:25:03+01:00;3;ana@amason.com;download;document;41;"
        );
        assert_eq!(
            lines[2],
            "7;2026-12-16T12:25:03+01:00;3;'=cmd@amason.com;download;document;;\"Send; parcel\""
        );
        assert_eq!(lines[3], "");
    }

    #[test]
    fn an_empty_csv_is_only_the_header() {
        assert_eq!(csv(&[]), format!("\u{feff}{CSV_HEADER}\r\n").into_bytes());
    }

    #[test]
    fn an_empty_export_is_one_page() {
        let criteria = Criteria::new(None, None, None, None, None, None).unwrap();
        let bytes = pdf(&[], &criteria, &reader(), Utc::now());
        assert!(bytes.windows(8).any(|w| w == b"/Count 1"));
    }
}
