//! `GET /api/v1/superadmin/activity-log/export`: every entry that matches the
//! filters, as one PDF file.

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

use super::{Criteria, Entry, Kind, Superadmin, db_error, search};
use crate::pdf::{A4, BOLD, Page, REGULAR, document, fit};
use crate::{AppState, error::AppError, tables::sql};

/// The most entries one file holds. Past it the person narrows the filters,
/// rather than the API building a file of thousands of pages.
const MAX_ENTRIES: u32 = 5_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportFilters {
    user: Option<i32>,
    block: Option<String>,
    kind: Option<Kind>,
    from: Option<String>,
    before: Option<String>,
}

pub(super) async fn export(
    State(state): State<AppState>,
    Superadmin(caller): Superadmin,
    filters: Result<Query<ExportFilters>, QueryRejection>,
) -> Result<Response, AppError> {
    let Query(filters) = filters?;
    let criteria = Criteria::new(
        filters.user,
        filters.block,
        filters.kind,
        filters.from.as_deref(),
        filters.before.as_deref(),
    )?;
    let email: String = sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id = ?"))
        .bind(caller.user_id)
        .fetch_one(&state.database)
        .await
        .map_err(db_error)?;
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
    let file = pdf(&entries, &criteria, &email, now);

    // Taking the log out of the app is itself recorded in the audit log.
    sqlx::query(&sql(
        "INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_before, data_after, occurred_at)
         VALUES (?, 'download', 'activity_log', NULL, NULL, ?, UTC_TIMESTAMP(3))",
    ))
    .bind(caller.user_id)
    .bind(
        json!({
            "format": "pdf",
            "entries": entries.len(),
            "filters": {
                "user": criteria.user,
                "block": criteria.block,
                "kind": criteria.kind.map(Kind::as_str),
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
        "activity-log-{}.pdf",
        to_madrid_string(&now)[..16].replace([':', 'T'], "")
    );
    Response::builder()
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(file))
        .map_err(|_| AppError::Internal("Activity export response could not be built".into()))
}

const LEFT: f32 = 40.0;
const RIGHT: f32 = 555.0;
const TOP: f32 = 800.0;
const BOTTOM: f32 = 50.0;
const ROW: f32 = 15.0;
/// Where each column starts, and how wide it may be. The last one is the
/// detail and runs to the right margin.
const TABLE: [(&str, f32, f32); 5] = [
    ("Date (Madrid)", LEFT, 105.0),
    ("User", 145.0, 150.0),
    ("Event", 295.0, 60.0),
    ("Block", 355.0, 75.0),
    ("Process", 430.0, RIGHT - 430.0),
];

/// "2026-12-16T12:25:03+01:00" → "2026-12-16 12:25:03".
fn local(value: &DateTime<Utc>) -> String {
    to_madrid_string(value)[..19].replace('T', " ")
}

fn pdf(entries: &[Entry], criteria: &Criteria, reader: &str, now: DateTime<Utc>) -> Vec<u8> {
    let mut filters = Vec::new();
    if let Some(user) = criteria.user {
        filters.push(format!("user #{user}"));
    }
    if let Some(block) = &criteria.block {
        filters.push(format!("block {block}"));
    }
    if let Some(kind) = criteria.kind {
        filters.push(format!("event {}", kind.as_str()));
    }
    if let Some(from) = &criteria.from {
        filters.push(format!("from {}", local(from)));
    }
    if let Some(before) = &criteria.before {
        filters.push(format!("before {}", local(before)));
    }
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
            page.text(BOLD, 18.0, LEFT + 14.0, y, "amaSón · Activity log");
            y -= 26.0;
            page.text(
                REGULAR,
                9.0,
                LEFT,
                y,
                &fit(
                    &format!("Started and abandoned processes and failures, {filters}."),
                    9.0,
                    RIGHT - LEFT,
                ),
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
                        reader,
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
        for (title, x, _) in TABLE {
            page.text(BOLD, 9.0, x + 4.0, y, title);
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
            let cells = [
                local(&entry.occurred_at),
                entry.user_email.clone(),
                entry.kind.clone(),
                entry.block.clone(),
                entry.process.clone(),
            ];
            for ((_, x, width), text) in TABLE.iter().zip(&cells) {
                page.text(REGULAR, 9.0, x + 4.0, y, &fit(text, 9.0, width - 8.0));
            }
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
        page.text(REGULAR, 8.0, LEFT, BOTTOM - 24.0, "amaSón · Activity log");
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

    fn entry(id: i64) -> Entry {
        Entry {
            id,
            user_id: 3,
            user_email: "ana@amason.com".into(),
            kind: "abandoned".into(),
            block: "shipments".into(),
            process: "Register shipment".into(),
            detail: None,
            occurred_at: Utc.with_ymd_and_hms(2026, 12, 17, 9, 0, 0).unwrap(),
        }
    }

    #[test]
    fn spreads_the_pdf_over_numbered_pages() {
        let criteria = Criteria::new(Some(3), None, Some(Kind::Abandoned), None, None).unwrap();
        let entries: Vec<Entry> = (0..120).map(entry).collect();
        let bytes = pdf(&entries, &criteria, "super@amason.com", Utc::now());
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(8).any(|w| w == b"/Count 3"));
        assert!(bytes.windows(11).any(|w| w == b"Page 3 of 3"));
    }

    #[test]
    fn an_empty_export_is_one_page() {
        let criteria = Criteria::new(None, None, None, None, None).unwrap();
        let bytes = pdf(&[], &criteria, "super@amason.com", Utc::now());
        assert!(bytes.windows(8).any(|w| w == b"/Count 1"));
    }
}
