//! Collaborator applications (MKT-01): a customer applies to work with
//! amaSón as a driver or a pickup point, and logistics approves, rejects or
//! later revokes the application (specification, "Marketplace and
//! collaborators"). Seller applications have a separate admission queue.

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, Query, Request, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{HeaderMap, HeaderValue, StatusCode},
    routing::{get, post},
};
use domain::events::DomainEvent;
use files_service::DocumentStorage;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{MySql, Row, Transaction, mysql::MySqlRow};

use crate::{
    AppState, audit,
    auth::{CustomerAccess, RequirePermission, RoutePermission},
    error::AppError,
    master_data::{opening_hours, save_opening_hours},
    tables::sql,
};

mod id_image;

struct ApproveCollaborators;

impl RoutePermission for ApproveCollaborators {
    const CODE: &'static str = "logistics.collaborators.approve";
}

type Tx<'a> = Transaction<'a, MySql>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/collaborator-applications",
            get(list).post(apply).layer(DefaultBodyLimit::max(
                files_service::MAX_FILE_BYTES + 1024 * 1024,
            )),
        )
        .route(
            "/api/v1/collaborator-applications/{id}/id-image",
            get(id_image::view),
        )
        .route("/api/v1/collaborator-applications/mine", get(mine))
        .route("/api/v1/collaborator-applications/details", get(details))
        .route(
            "/api/v1/collaborator-applications/{id}/approve",
            post(approve),
        )
        .route(
            "/api/v1/collaborator-applications/{id}/reject",
            post(reject),
        )
        .route(
            "/api/v1/collaborator-applications/{id}/revoke",
            post(revoke),
        )
}

const REASON_MAX: usize = 255;
const SERVICES: [&str; 2] = ["driver", "pickup_point"];
const STATUSES: [&str; 4] = ["pending", "approved", "rejected", "revoked"];

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Collaborator application database operation failed".into())
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
}

/// Trims optional text; an empty one is the same as none.
fn clean(text: Option<String>, max: usize, name: &str) -> Result<Option<String>, AppError> {
    let Some(text) = text else { return Ok(None) };
    let text = text.trim();
    if text.chars().count() > max {
        return Err(AppError::InvalidRequest(format!(
            "{name} is at most {max} characters"
        )));
    }
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

fn required(text: String, max: usize, name: &str) -> Result<String, AppError> {
    clean(Some(text), max, name)?
        .ok_or_else(|| AppError::InvalidRequest(format!("{name} is required")))
}

/// The person or company behind a first application. The columns and their
/// sizes are those of `collaborator` in docs/data-model.md.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewCollaborator {
    #[serde(rename = "type")]
    kind: String,
    tax_id: Option<String>,
    legal_name: String,
    trade_name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    postal_code: Option<String>,
    city: Option<String>,
}

pub(crate) struct ValidCollaborator {
    kind: &'static str,
    tax_id: Option<String>,
    legal_name: String,
    trade_name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    postal_code: Option<String>,
    city: Option<String>,
}

impl ValidCollaborator {
    /// Uses `email` as the contact email when none was given.
    pub(crate) fn default_email(&mut self, email: &str) {
        self.email.get_or_insert_with(|| email.to_owned());
    }
}

impl NewCollaborator {
    pub(crate) fn validate(self) -> Result<ValidCollaborator, AppError> {
        let kind = match self.kind.as_str() {
            "individual" => "individual",
            "company" => "company",
            _ => return Err(invalid("The type is individual or company")),
        };
        // Spanish tax IDs are letters and digits; spaces and dashes people
        // type are dropped so the unique key sees one spelling.
        // A blank one is no tax ID: it is stored as NULL.
        let tax_id = self
            .tax_id
            .map(|value| {
                value
                    .chars()
                    .filter(|c| !c.is_whitespace() && *c != '-')
                    .collect::<String>()
                    .to_uppercase()
            })
            .filter(|value| !value.is_empty());
        if tax_id.as_deref().is_some_and(|value| {
            value.chars().count() > 15 || !value.chars().all(|c| c.is_ascii_alphanumeric())
        }) {
            return Err(invalid("The tax ID has up to 15 letters and digits"));
        }
        let email = clean(self.email, 150, "The email")?;
        if email
            .as_deref()
            .is_some_and(|email| !email.contains('@') || email.contains(char::is_whitespace))
        {
            return Err(invalid("The email is not valid"));
        }
        let postal_code = clean(self.postal_code, 5, "The postal code")?;
        if postal_code
            .as_deref()
            .is_some_and(|code| code.len() != 5 || !code.chars().all(|c| c.is_ascii_digit()))
        {
            return Err(invalid("The postal code has five digits"));
        }
        Ok(ValidCollaborator {
            kind,
            tax_id,
            legal_name: required(self.legal_name, 150, "The legal name")?,
            trade_name: clean(self.trade_name, 150, "The trade name")?,
            email,
            phone: clean(self.phone, 20, "The phone")?,
            address: clean(self.address, 200, "The address")?,
            postal_code,
            city: clean(self.city, 80, "The city")?,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Application {
    service: String,
    /// Required on the first application, when the customer is not a
    /// collaborator yet; refused afterwards, because the collaborator's data
    /// is not changed through an application.
    collaborator: Option<NewCollaborator>,
    /// Where the point will be: required for a pickup point, because logistics
    /// does not approve one without knowing it (PO decision), and refused for
    /// the other services.
    pickup_point: Option<NewPickupPoint>,
}

/// The location of a pickup point, with the limits of `pickup_point` in
/// docs/data-model.md.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewPickupPoint {
    address: String,
    postal_code: String,
    city: String,
    latitude: f64,
    longitude: f64,
    opening_hours: Option<String>,
}

struct ValidPickupPoint {
    address: String,
    postal_code: String,
    city: String,
    latitude: f64,
    longitude: f64,
    /// Normalized, as the master data saves it.
    opening_hours: Option<String>,
}

impl NewPickupPoint {
    fn validate(self) -> Result<ValidPickupPoint, AppError> {
        let postal_code = self.postal_code.trim().to_owned();
        if postal_code.len() != 5 || !postal_code.chars().all(|c| c.is_ascii_digit()) {
            return Err(invalid("The postal code has five digits"));
        }
        if !(-90.0..=90.0).contains(&self.latitude) || !(-180.0..=180.0).contains(&self.longitude) {
            return Err(invalid("Mark the point on the map"));
        }
        let opening_hours = clean(self.opening_hours, 255, "The opening hours")?
            .map(|text| {
                opening_hours::parse(&text)
                    .map(|slots| opening_hours::display(&slots))
                    .ok_or_else(|| {
                        invalid("Write the opening hours as Mon-Fri 9:00-20:00, Sat 10:00-14:00")
                    })
            })
            .transpose()?;
        Ok(ValidPickupPoint {
            address: required(self.address, 200, "The address")?,
            postal_code,
            city: required(self.city, 80, "The city")?,
            latitude: self.latitude,
            longitude: self.longitude,
            opening_hours,
        })
    }
}

/// Where a pickup-point application says the point will be.
#[derive(Serialize)]
struct PickupLocation {
    address: String,
    postal_code: String,
    city: String,
    latitude: f64,
    longitude: f64,
}

fn service(value: &str) -> Result<&'static str, AppError> {
    SERVICES
        .into_iter()
        .find(|service| *service == value)
        .ok_or_else(|| invalid("The service is driver or pickup_point"))
}

#[derive(Serialize)]
struct ApplicationRow {
    id: i32,
    collaborator_id: i32,
    collaborator_name: String,
    service: String,
    status: String,
    requested_at: String,
    reviewed_by: Option<i32>,
    reviewed_at: Option<String>,
    reason: Option<String>,
    /// The point of a pickup-point application; null for the other services
    /// and for applications sent before the location was asked.
    pickup_point: Option<PickupLocation>,
}

impl ApplicationRow {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            collaborator_id: row.try_get("collaborator_id")?,
            collaborator_name: row.try_get("collaborator_name")?,
            service: row.try_get("service")?,
            status: row.try_get("status")?,
            requested_at: row.try_get("requested_at")?,
            reviewed_by: row.try_get("reviewed_by")?,
            reviewed_at: row.try_get("reviewed_at")?,
            reason: row.try_get("reason")?,
            pickup_point: match row.try_get::<Option<String>, _>("point_address")? {
                Some(address) => Some(PickupLocation {
                    address,
                    postal_code: row.try_get("point_postal_code")?,
                    city: row.try_get("point_city")?,
                    latitude: row.try_get("point_latitude")?,
                    longitude: row.try_get("point_longitude")?,
                }),
                None => None,
            },
        })
    }
}

const APPLICATION_SELECT: &str = "SELECT a.id, a.collaborator_id,
    COALESCE(c.trade_name, c.legal_name) AS collaborator_name,
    CAST(a.service AS CHAR) AS service, CAST(a.status AS CHAR) AS status,
    CAST(a.requested_at AS CHAR) AS requested_at, a.reviewed_by,
    CAST(a.reviewed_at AS CHAR) AS reviewed_at, a.reason,
    p.address AS point_address, p.postal_code AS point_postal_code, p.city AS point_city,
    CAST(p.latitude AS DOUBLE) AS point_latitude, CAST(p.longitude AS DOUBLE) AS point_longitude
  FROM {prefix}logistics_application a JOIN {prefix}collaborator c ON c.id = a.collaborator_id
  LEFT JOIN {prefix}pickup_point p ON a.service = 'pickup_point' AND p.id = (
    SELECT MAX(id) FROM {prefix}pickup_point WHERE collaborator_id = a.collaborator_id)";

const SELLER_SELECT: &str = "SELECT a.id, a.collaborator_id,
    COALESCE(c.trade_name, c.legal_name) AS collaborator_name,
    'seller' AS service, CAST(a.status AS CHAR) AS status,
    CAST(a.requested_at AS CHAR) AS requested_at, a.reviewed_by,
    CAST(a.reviewed_at AS CHAR) AS reviewed_at, a.reason,
    NULL AS point_address, NULL AS point_postal_code, NULL AS point_city,
    NULL AS point_latitude, NULL AS point_longitude
  FROM {prefix}seller_application a JOIN {prefix}collaborator c ON c.id = a.collaborator_id";

async fn seller_applications_available(database: &sqlx::MySqlPool) -> Result<bool, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM information_schema.TABLES
         WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{prefix}seller_application')",
    ))
    .fetch_one(database)
    .await
    .map_err(database_error)
}

async fn fetch(tx: &mut Tx<'_>, id: i32) -> Result<ApplicationRow, AppError> {
    fetch_application(tx, id, APPLICATION_SELECT).await
}

async fn fetch_application(
    tx: &mut Tx<'_>,
    id: i32,
    select: &str,
) -> Result<ApplicationRow, AppError> {
    let row = sqlx::query(&sql(&format!("{select} WHERE a.id = ?")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Application"))?;
    ApplicationRow::from_row(&row).map_err(database_error)
}

/// A customer applies for a logistics service or to sell in the marketplace. The first application also
/// registers the customer as a collaborator.
async fn apply(
    State(state): State<AppState>,
    customer: CustomerAccess,
    request: Request,
) -> Result<(StatusCode, Json<ApplicationRow>), AppError> {
    let (input, image) = id_image::read_request(request, &state).await?;
    let service = if input.service == "seller" {
        if !seller_applications_available(&state.database).await? {
            return Err(AppError::Unavailable {
                code: "SELLER_APPLICATIONS_UNAVAILABLE",
                message: "Seller applications are temporarily unavailable",
            });
        }
        "seller"
    } else {
        service(&input.service)?
    };
    let new_collaborator = input
        .collaborator
        .map(NewCollaborator::validate)
        .transpose()?;
    let point = match (service, input.pickup_point) {
        ("pickup_point", Some(point)) => Some(point.validate()?),
        ("pickup_point", None) => {
            return Err(invalid("A pickup point needs its location"));
        }
        (_, Some(_)) => return Err(invalid("Only a pickup point has a location")),
        (_, None) => None,
    };
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let email: String = sqlx::query_scalar(&sql(
        "SELECT email FROM {prefix}app_user WHERE id = ? AND active = 1 FOR UPDATE",
    ))
    .bind(customer.user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::Unauthenticated)?;
    let existing: Option<(i32, bool)> = sqlx::query_as(&sql(
        "SELECT id, active = 1 FROM {prefix}collaborator WHERE user_id = ? FOR UPDATE",
    ))
    .bind(customer.user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let collaborator_id = match (existing, new_collaborator) {
        (Some((_, false)), _) => {
            return Err(AppError::Conflict {
                code: "COLLABORATOR_INACTIVE",
                message: "This collaborator account is deactivated and cannot apply",
            });
        }
        (Some(_), Some(_)) => {
            return Err(invalid(
                "You are already a collaborator: send only the service",
            ));
        }
        (Some((id, true)), None) => {
            if image.is_some() {
                return Err(invalid(
                    "The ID image is only required on the first application",
                ));
            }
            id
        }
        (None, None) => {
            return Err(invalid(
                "The first application needs the collaborator's details",
            ));
        }
        (None, Some(data)) => {
            insert_collaborator(&mut tx, customer.user_id, &data).await?
        }
    };
    let (result, select) = if service == "seller" {
        let result = sqlx::query(&sql(
            "INSERT INTO {prefix}seller_application (collaborator_id) VALUES (?)",
        ))
        .bind(collaborator_id)
        .execute(&mut *tx)
        .await;
        (result, SELLER_SELECT)
    } else {
        let result = sqlx::query(&sql(
            "INSERT INTO {prefix}logistics_application (collaborator_id, service) VALUES (?, ?)",
        ))
        .bind(collaborator_id)
        .bind(service)
        .execute(&mut *tx)
        .await;
        (result, APPLICATION_SELECT)
    };
    let id = result
        .map_err(|error| {
            if is_unique_violation(&error) {
                AppError::Conflict {
                    code: "APPLICATION_ALREADY_OPEN",
                    message: "There is already a pending or approved application for this service",
                }
            } else {
                database_error(error)
            }
        })?
        .last_insert_id() as i32;
    if let Some(point) = &point {
        insert_pickup_point(&mut tx, collaborator_id, customer.user_id, point).await?;
    }
    let row = fetch_application(&mut tx, id, select).await?;
    let event = if service == "seller" {
        None
    } else {
        Some(
            state
                .events
                .stage(
                    &mut *tx,
                    Some(&email),
                    DomainEvent::LogisticsApplicationSubmitted {
                        application_id: id as u64,
                        collaborator_id: collaborator_id as u64,
                        service: service.to_owned(),
                    },
                )
                .await?,
        )
    };
    // Store after all fallible database work; a failed write rolls back the application.
    // Keep the object if COMMIT is ambiguous, as the database may have committed it.
    if let Some(image) = image {
        let created_at: String = sqlx::query_scalar(&sql(
            "SELECT CAST(created_at AS CHAR) FROM {prefix}collaborator WHERE id = ?",
        ))
        .bind(collaborator_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        state
            .document_storage
            .store(id_image::storage_key(collaborator_id, &created_at), &image)
            .await?;
    }
    tx.commit().await.map_err(database_error)?;
    if let Some(event) = event {
        state.events.dispatch(event);
    }
    Ok((StatusCode::CREATED, Json(row)))
}

/// Saves the location as an external point of the collaborator, inactive until
/// logistics approves the application. It takes the collaborator's name; its
/// tax ID and contact are the collaborator's (`pickup_point_chk2`). The
/// commission is agreed later and edited in the master data.
async fn insert_pickup_point(
    tx: &mut Tx<'_>,
    collaborator_id: i32,
    user_id: i32,
    point: &ValidPickupPoint,
) -> Result<(), AppError> {
    let id = sqlx::query(&sql("INSERT INTO {prefix}pickup_point
           (name, type, code, address, postal_code, city, latitude, longitude, collaborator_id, active,
            created_by)
         SELECT COALESCE(trade_name, legal_name), 'external', ?, ?, ?, ?, ?, ?, id, 0, ?
         FROM {prefix}collaborator WHERE id = ?"))
    .bind(crate::master_data::generate_code("P"))
    .bind(&point.address)
    .bind(&point.postal_code)
    .bind(&point.city)
    .bind(point.latitude)
    .bind(point.longitude)
    .bind(user_id)
    .bind(collaborator_id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?
    .last_insert_id() as i32;
    save_opening_hours(tx, id, &json!(point.opening_hours)).await
}

pub(crate) async fn insert_collaborator(
    tx: &mut Tx<'_>,
    user_id: i32,
    data: &ValidCollaborator,
) -> Result<i32, AppError> {
    let result = sqlx::query(&sql("INSERT INTO {prefix}collaborator
           (type, tax_id, legal_name, trade_name, email, phone, address, postal_code, city, user_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"))
    .bind(data.kind)
    .bind(&data.tax_id)
    .bind(&data.legal_name)
    .bind(&data.trade_name)
    .bind(&data.email)
    .bind(&data.phone)
    .bind(&data.address)
    .bind(&data.postal_code)
    .bind(&data.city)
    .bind(user_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| {
        // The user is locked above, so only the tax ID can collide here.
        if is_unique_violation(&error) {
            AppError::Conflict {
                code: "TAX_ID_TAKEN",
                message: "Another collaborator is already registered with this tax ID",
            }
        } else {
            database_error(error)
        }
    })?;
    Ok(result.last_insert_id() as i32)
}

/// The caller's own applications, newest first. A customer who never applied
/// gets an empty list.
async fn mine(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<(HeaderMap, Json<Vec<ApplicationRow>>), AppError> {
    let mut rows = applications_of(&state.database, customer.user_id, APPLICATION_SELECT).await?;
    if seller_applications_available(&state.database).await? {
        rows.extend(applications_of(&state.database, customer.user_id, SELLER_SELECT).await?);
    }
    rows.sort_unstable_by(|a, b| {
        b.requested_at
            .cmp(&a.requested_at)
            .then_with(|| b.id.cmp(&a.id))
            .then_with(|| a.service.cmp(&b.service))
    });

    // A customer can already be a collaborator without any applications,
    // such as an imported seller. Keep the existing array response and tell
    // the form whether it needs the customer's registration details.
    let registered: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}collaborator WHERE user_id = ?)",
    ))
    .bind(customer.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-has-collaborator",
        HeaderValue::from_static(if registered { "true" } else { "false" }),
    );
    Ok((headers, Json(rows)))
}

/// What is saved of the caller as a collaborator, so a later application
/// shows it for the customer to confirm instead of asking again.
#[derive(Serialize)]
struct CollaboratorDetails {
    #[serde(rename = "type")]
    kind: String,
    tax_id: Option<String>,
    legal_name: String,
    trade_name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    postal_code: Option<String>,
    city: Option<String>,
}

async fn details(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<Json<CollaboratorDetails>, AppError> {
    let row = sqlx::query(&sql(
        "SELECT CAST(type AS CHAR) AS type, tax_id, legal_name, trade_name, email, phone,
                address, postal_code, city
         FROM {prefix}collaborator WHERE user_id = ?",
    ))
    .bind(customer.user_id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Collaborator"))?;
    let read = || -> Result<CollaboratorDetails, sqlx::Error> {
        Ok(CollaboratorDetails {
            kind: row.try_get("type")?,
            tax_id: row.try_get("tax_id")?,
            legal_name: row.try_get("legal_name")?,
            trade_name: row.try_get("trade_name")?,
            email: row.try_get("email")?,
            phone: row.try_get("phone")?,
            address: row.try_get("address")?,
            postal_code: row.try_get("postal_code")?,
            city: row.try_get("city")?,
        })
    };
    read().map(Json).map_err(database_error)
}

async fn applications_of(
    database: &sqlx::MySqlPool,
    user_id: i32,
    select: &str,
) -> Result<Vec<ApplicationRow>, AppError> {
    sqlx::query(&sql(&format!("{select} WHERE c.user_id = ?")))
        .bind(user_id)
        .fetch_all(database)
        .await
        .map_err(database_error)?
        .iter()
        .map(ApplicationRow::from_row)
        .collect::<Result<Vec<_>, _>>()
        .map_err(database_error)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    status: Option<String>,
    service: Option<String>,
}

/// Applications for logistics to review; pending ones first, oldest first,
/// so the queue is worked in order.
async fn list(
    State(state): State<AppState>,
    _access: RequirePermission<ApproveCollaborators>,
    query: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<ApplicationRow>>, AppError> {
    let Query(filters) = query?;
    if filters
        .status
        .as_deref()
        .is_some_and(|status| !STATUSES.contains(&status))
    {
        return Err(invalid("Unknown application status"));
    }
    if let Some(value) = filters.service.as_deref() {
        service(value)?;
    }
    let rows = sqlx::query(&sql(&format!(
        "{APPLICATION_SELECT}
         WHERE (? IS NULL OR a.status = ?) AND (? IS NULL OR a.service = ?)
         ORDER BY a.status = 'pending' DESC, a.requested_at, a.id"
    )))
    .bind(&filters.status)
    .bind(&filters.status)
    .bind(&filters.service)
    .bind(&filters.service)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(ApplicationRow::from_row)
    .collect::<Result<Vec<_>, _>>()
    .map_err(database_error)?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reason {
    reason: String,
}

/// A reason is mandatory to reject or revoke (`logistics_application_chk2`).
fn reason(text: String) -> Result<String, AppError> {
    clean(Some(text), REASON_MAX, "The reason")?.ok_or_else(|| invalid("A reason is required"))
}

async fn approve(
    state: State<AppState>,
    access: RequirePermission<ApproveCollaborators>,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<ApplicationRow>, AppError> {
    decide(state, access, path, "approved", "pending", None).await
}

async fn reject(
    state: State<AppState>,
    access: RequirePermission<ApproveCollaborators>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Reason>, JsonRejection>,
) -> Result<Json<ApplicationRow>, AppError> {
    let Json(input) = body?;
    let reason = reason(input.reason)?;
    decide(state, access, path, "rejected", "pending", Some(reason)).await
}

/// Withdraws an approved service. The collaborator may apply again later.
async fn revoke(
    state: State<AppState>,
    access: RequirePermission<ApproveCollaborators>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Reason>, JsonRejection>,
) -> Result<Json<ApplicationRow>, AppError> {
    let Json(input) = body?;
    let reason = reason(input.reason)?;
    decide(state, access, path, "revoked", "approved", Some(reason)).await
}

/// Moves an application from one status to the next. The reviewer and the
/// date are those of the last decision: a revocation replaces the approval's,
/// and the audit log keeps both.
async fn decide(
    State(state): State<AppState>,
    access: RequirePermission<ApproveCollaborators>,
    path: Result<Path<i32>, PathRejection>,
    to: &'static str,
    from: &'static str,
    reason: Option<String>,
) -> Result<Json<ApplicationRow>, AppError> {
    let Path(id) = path?;
    let user = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Locked so two reviewers cannot decide the same application at once.
    let before: String = sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}logistics_application WHERE id = ? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Application"))?;
    if before != from {
        return Err(AppError::Conflict {
            code: "APPLICATION_STATUS",
            message: "The application is not in a status that allows this action",
        });
    }
    let points = pickup_point_change(&mut tx, id, to).await?;
    sqlx::query(&sql("UPDATE {prefix}logistics_application
         SET status = ?, reviewed_by = ?, reviewed_at = UTC_TIMESTAMP(), reason = ?,
             row_version = row_version + 1
         WHERE id = ?"))
    .bind(to)
    .bind(user)
    .bind(&reason)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    let row = fetch(&mut tx, id).await?;
    audit::record(
        &mut tx,
        user,
        "update",
        "logistics_application",
        id,
        Some(json!({"status": before})),
        Some(json!({"status": to, "service": row.service,
                    "collaborator_id": row.collaborator_id, "reason": reason,
                    "pickup_points": points})),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(row))
}

/// Approving a pickup point puts its point in service and revoking takes
/// the collaborator's points out of it. Returns the points it changed.
async fn pickup_point_change(tx: &mut Tx<'_>, id: i32, to: &str) -> Result<Vec<i32>, AppError> {
    let (collaborator, service): (i32, String) = sqlx::query_as(&sql(
        "SELECT collaborator_id, CAST(service AS CHAR) FROM {prefix}logistics_application WHERE id = ?",
    ))
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if service != "pickup_point" {
        return Ok(Vec::new());
    }
    let points: Vec<i32> = match to {
        "approved" => sqlx::query_scalar(&sql(
            "SELECT MAX(id) FROM {prefix}pickup_point WHERE collaborator_id = ? HAVING MAX(id) IS NOT NULL",
        ))
        .bind(collaborator)
        .fetch_all(&mut **tx)
        .await
        .map_err(database_error)?,
        "revoked" => sqlx::query_scalar(&sql(
            "SELECT id FROM {prefix}pickup_point WHERE collaborator_id = ? AND active = 1 FOR UPDATE",
        ))
        .bind(collaborator)
        .fetch_all(&mut **tx)
        .await
        .map_err(database_error)?,
        _ => return Ok(Vec::new()),
    };
    if to == "approved" && points.is_empty() {
        return Err(AppError::Conflict {
            code: "PICKUP_POINT_LOCATION_MISSING",
            message: "The application has no location for the pickup point",
        });
    }
    for point in &points {
        sqlx::query(&sql(
            "UPDATE {prefix}pickup_point SET active = ?, row_version = row_version + 1 WHERE id = ?",
        ))
        .bind(to == "approved")
        .bind(point)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collaborator(tax_id: &str) -> NewCollaborator {
        NewCollaborator {
            kind: "company".into(),
            tax_id: tax_id.into(),
            legal_name: " Bar Pepe SL ".into(),
            trade_name: Some("  ".into()),
            email: None,
            phone: None,
            address: None,
            postal_code: Some("28001".into()),
            city: None,
        }
    }

    #[test]
    fn normalizes_collaborator_details() {
        let valid = collaborator("b-1234 5678").validate().unwrap();
        assert_eq!(valid.tax_id, "B12345678");
        assert_eq!(valid.legal_name, "Bar Pepe SL");
        assert_eq!(valid.trade_name, None);
        assert_eq!(valid.kind, "company");
    }

    #[test]
    fn an_admin_created_collaborator_uses_the_account_email_unless_it_has_one() {
        let mut valid = collaborator("B12345678").validate().unwrap();
        valid.default_email("ana@example.com");
        assert_eq!(valid.email.as_deref(), Some("ana@example.com"));
        let mut own = collaborator("B12345678");
        own.email = Some("shop@example.com".into());
        let mut valid = own.validate().unwrap();
        valid.default_email("ana@example.com");
        assert_eq!(valid.email.as_deref(), Some("shop@example.com"));
    }

    #[test]
    fn rejects_bad_collaborator_details() {
        assert!(collaborator("").validate().is_err());
        assert!(collaborator("B1234567890123456").validate().is_err());
        assert!(collaborator("B12.345").validate().is_err());
        let mut kind = collaborator("B12345678");
        kind.kind = "shop".into();
        assert!(kind.validate().is_err());
        let mut postal = collaborator("B12345678");
        postal.postal_code = Some("2800".into());
        assert!(postal.validate().is_err());
        let mut email = collaborator("B12345678");
        email.email = Some("not-an-email".into());
        assert!(email.validate().is_err());
        let mut name = collaborator("B12345678");
        name.legal_name = "   ".into();
        assert!(name.validate().is_err());
    }

    #[test]
    fn only_logistics_services_and_known_fields() {
        assert_eq!(service("driver").unwrap(), "driver");
        assert!(service("seller").is_err());
        let body = r#"{"service":"pickup_point","pickup_point":{"address":"Calle Mayor 1",
            "postal_code":"28013","city":"Madrid","latitude":40.4,"longitude":-3.7}}"#;
        assert!(serde_json::from_str::<Application>(body).is_ok());
        let extra = r#"{"service":"driver","status":"approved"}"#;
        assert!(serde_json::from_str::<Application>(extra).is_err());
    }

    fn location() -> NewPickupPoint {
        NewPickupPoint {
            address: " Calle Mayor 1 ".into(),
            postal_code: "28013".into(),
            city: "Madrid".into(),
            latitude: 40.4168,
            longitude: -3.7038,
            opening_hours: Some("Mon-Fri 9:00-14:00".into()),
        }
    }

    #[test]
    fn checks_the_location_of_a_pickup_point() {
        let valid = location().validate().unwrap();
        assert_eq!(valid.address, "Calle Mayor 1");
        assert!(valid.opening_hours.is_some());
        let mut postal = location();
        postal.postal_code = "2801".into();
        assert!(postal.validate().is_err());
        let mut far = location();
        far.latitude = 91.0;
        assert!(far.validate().is_err());
        let mut hours = location();
        hours.opening_hours = Some("mornings".into());
        assert!(hours.validate().is_err());
        let mut address = location();
        address.address = "  ".into();
        assert!(address.validate().is_err());
    }

    #[test]
    fn a_reason_is_required() {
        assert!(reason("  ".into()).is_err());
        assert_eq!(reason(" no licence ".into()).unwrap(), "no licence");
        assert!(reason("x".repeat(REASON_MAX + 1)).is_err());
    }
}
