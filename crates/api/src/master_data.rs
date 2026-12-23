use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use sqlx::{MySql, QueryBuilder, Transaction};

use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

mod models;
pub(crate) mod opening_hours;
use models::{Customer, PickupPoint, Vehicle, Warehouse};

type Tx<'a> = Transaction<'a, MySql>;

/// Rows for `opening_hours::from_rows`. `id` is the one of the pickup point.
const OPENING_HOURS: &str = "SELECT GROUP_CONCAT(CONCAT_WS(' ',weekday,
    TIME_TO_SEC(opens_at) DIV 60,TIME_TO_SEC(closes_at) DIV 60) ORDER BY weekday,opens_at)
    FROM {prefix}pickup_point_hours WHERE pickup_point_id=id";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .merge(routes_for::<Customer>(
            "/api/v1/customers",
            "/api/v1/customers/{id}",
        ))
        .merge(routes_for::<Vehicle>(
            "/api/v1/vehicles",
            "/api/v1/vehicles/{id}",
        ))
        .merge(routes_for::<Warehouse>(
            "/api/v1/warehouses",
            "/api/v1/warehouses/{id}",
        ))
        .merge(routes_for::<PickupPoint>(
            "/api/v1/pickup-points",
            "/api/v1/pickup-points/{id}",
        ))
        .route("/api/v1/public/pickup-points", get(public_pickup_points))
}

#[derive(Serialize)]
struct PublicPickupPoint {
    id: i32,
    name: String,
    address: String,
    postal_code: String,
    city: String,
    latitude: f64,
    longitude: f64,
    opening_hours: Option<String>,
}

async fn public_pickup_points(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicPickupPoint>>, AppError> {
    let rows = sqlx::query_as::<
        _,
        (
            i32,
            String,
            String,
            String,
            String,
            f64,
            f64,
            Option<String>,
        ),
    >(&sql(&format!(
        "SELECT id, name, address, postal_code, city, CAST(latitude AS DOUBLE),
                CAST(longitude AS DOUBLE), ({OPENING_HOURS})
         FROM {{prefix}}pickup_point WHERE active = 1 ORDER BY name, id"
    )))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    let points = rows
        .into_iter()
        .map(
            |(id, name, address, postal_code, city, latitude, longitude, hours)| {
                Ok(PublicPickupPoint {
                    id,
                    name,
                    address,
                    postal_code,
                    city,
                    latitude,
                    longitude,
                    opening_hours: hours.as_deref().map(display_opening_hours).transpose()?,
                })
            },
        )
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(Json(points))
}

fn routes_for<M: MasterData>(collection: &str, item: &str) -> Router<AppState> {
    Router::new()
        .route(collection, get(list::<M>).post(create::<M>))
        .route(
            item,
            get(get_one::<M>).patch(edit::<M>).delete(deactivate::<M>),
        )
}

trait MasterData: Serialize + DeserializeOwned + Send + 'static {
    /// Without the prefix of the environment.
    const TABLE: &'static str;
    /// What is read: the table, or its view when that adds fields to it.
    const SOURCE: &'static str = Self::TABLE;
    const ENTITY: &'static str;
    const PERMISSION: &'static str;
    /// Permissions that may list the active records without `PERMISSION`.
    const LIST_PERMISSIONS: &'static [&'static str] = &[];
    /// Fields those callers get besides `id` and `active`.
    const LIST_FIELDS: &'static [&'static str] = &[];
    const COLUMNS: &'static [&'static str];
    /// Fields of `SOURCE` the database works out, so nobody can write them.
    const READ_ONLY: &'static [&'static str] = &[];
    const SEARCH: &'static str;
    const SEARCH_PREFIX: Option<&'static str> = None;
    const MODEL_LINK: bool = false;
    const OPENING_HOURS: bool = false;
    const BOOLEAN_FIELDS: &'static [&'static str] = &[];
    const ACTIVE: &'static str = "active";
    const DEACTIVATE: &'static str = "active = 0";
    const ADMIN_CONTROLS_AVAILABILITY: bool = false;
    const CREATED_BY: bool = false;
    const UPDATED_AT: bool = false;
    const DATE_STAMP: bool = true;

    fn validate(&mut self) -> Result<(), AppError>;

    fn field_name(column: &'static str) -> &'static str {
        column
    }

    /// SQL that reads the value of a column.
    fn read(column: &'static str) -> &'static str {
        column
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    q: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
    #[serde(default)]
    include_inactive: bool,
}

#[derive(Serialize)]
struct Record {
    id: i32,
    active: bool,
    #[serde(flatten)]
    fields: Map<String, Value>,
}

async fn list<M: MasterData>(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    filters: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<Record>>, AppError> {
    let full_access = authorize_list::<M>(&state, &caller).await?;
    let Query(mut filters) = filters?;
    if !full_access {
        // Read-only callers get a minimal view of the active records only.
        filters.include_inactive = false;
    }
    let limit = filters.limit.unwrap_or(50);
    let keyword = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if limit == 0 || limit > 100 || keyword.is_some_and(|value| value.chars().count() > 150) {
        return Err(invalid("Invalid master-data filters"));
    }
    let mut query = QueryBuilder::<MySql>::new(select::<M>());
    query.push(" WHERE 1=1");
    if !filters.include_inactive {
        query.push(" AND (").push(M::ACTIVE).push(")");
    }
    if let Some(keyword) = keyword {
        let literal = keyword
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_");
        query
            .push(" AND (")
            .push(M::SEARCH)
            .push(" LIKE ")
            .push_bind(format!("%{literal}%"))
            .push(" ESCAPE '!'");
        // The prefix column holds a sensitive field such as the tax id.
        if let Some(column) = M::SEARCH_PREFIX.filter(|_| full_access) {
            query
                .push(" OR ")
                .push(column)
                .push(" LIKE ")
                .push_bind(format!("{literal}%"))
                .push(" ESCAPE '!'");
        }
        query.push(")");
    }
    query
        .push(" ORDER BY ")
        .push(M::SEARCH)
        .push(", id LIMIT ")
        .push_bind(u32::from(limit))
        .push(" OFFSET ")
        .push_bind(filters.offset.unwrap_or_default());
    let rows = query
        .build_query_as::<(i32, bool, String)>()
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;
    let mut records = rows
        .into_iter()
        .map(decode::<M>)
        .collect::<Result<Vec<_>, _>>()?;
    if !full_access {
        for record in &mut records {
            record
                .fields
                .retain(|name, _| M::LIST_FIELDS.contains(&name.as_str()));
        }
    }
    Ok(Json(records))
}

async fn get_one<M: MasterData>(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Record>, AppError> {
    authorize::<M>(&state, &caller, false).await?;
    let Path(id) = path?;
    let row = sqlx::query_as(&format!("{} WHERE id=?", select::<M>()))
        .bind(id)
        .fetch_optional(&state.database)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound(M::ENTITY))?;
    Ok(Json(decode::<M>(row)?))
}

async fn create<M: MasterData>(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<M>, JsonRejection>,
) -> Result<(StatusCode, Json<Record>), AppError> {
    authorize::<M>(&state, &caller, M::ADMIN_CONTROLS_AVAILABILITY).await?;
    let Json(input) = body.map_err(|_| invalid("Invalid master-data request"))?;
    let fields = validated_fields(input)?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let stored = stored_fields::<M>(&mut tx, &fields).await?;
    let mut query = QueryBuilder::<MySql>::new(sql(&format!(
        "INSERT INTO {{prefix}}{} ({}",
        M::TABLE,
        M::COLUMNS.join(",")
    )));
    if M::CREATED_BY {
        query.push(",created_by");
    }
    if M::DATE_STAMP {
        query.push(",created_at");
    }
    if M::UPDATED_AT {
        query.push(",updated_at");
    }
    if M::ACTIVE == "active" {
        query.push(",active");
    }
    query.push(") VALUES (");
    for (index, column) in M::COLUMNS.iter().enumerate() {
        if index > 0 {
            query.push(",");
        }
        bind(&mut query, &stored[M::field_name(column)])?;
    }
    if M::CREATED_BY {
        query.push(",").push_bind(caller.user_id);
    }
    if M::DATE_STAMP {
        query.push(",UTC_TIMESTAMP()");
    }
    if M::UPDATED_AT {
        query.push(",UTC_TIMESTAMP()");
    }
    if M::ACTIVE == "active" {
        query.push(",1");
    }
    let result = query
        .push(")")
        .build()
        .execute(&mut *tx)
        .await
        .map_err(write_error::<M>)?;
    let id = i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted ID".into()))?;
    if M::OPENING_HOURS {
        save_opening_hours(&mut tx, id, &fields["opening_hours"]).await?;
    }
    let after = lock::<M>(&mut tx, id).await?;
    audit::record(
        &mut tx,
        caller.user_id,
        "create",
        M::ENTITY,
        id,
        None,
        Some(json!(after)),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(after)))
}

async fn edit<M: MasterData>(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Map<String, Value>>, JsonRejection>,
) -> Result<Json<Record>, AppError> {
    let Path(id) = path?;
    let Json(mut patch) = body.map_err(|_| invalid("Invalid master-data update"))?;
    let active = match patch.remove("active") {
        Some(Value::Bool(value)) if M::ACTIVE == "active" => Some(value),
        Some(_) => return Err(invalid("Invalid active flag; use status for vehicles")),
        None => None,
    };
    authorize::<M>(
        &state,
        &caller,
        M::ADMIN_CONTROLS_AVAILABILITY && active.is_some(),
    )
    .await?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let before = lock::<M>(&mut tx, id).await?;
    let mut current = before.fields.clone();
    current.retain(|field, _| !M::READ_ONLY.contains(&field.as_str()));
    let mut merged = current.clone();
    merged.extend(patch);
    let fields = validated_fields::<M>(
        serde_json::from_value(Value::Object(merged))
            .map_err(|_| invalid("Invalid master-data fields"))?,
    )?;

    if fields == current && active.unwrap_or(before.active) == before.active {
        tx.commit().await.map_err(database_error)?;
        return Ok(Json(before));
    }
    if before.active
        && (active == Some(false) || M::TABLE == "vehicle" && fields["status"] == "decommissioned")
    {
        ensure_can_deactivate::<M>(&mut tx, id).await?;
    }
    if M::OPENING_HOURS && fields["opening_hours"] != current["opening_hours"] {
        save_opening_hours(&mut tx, id, &fields["opening_hours"]).await?;
    }
    let stored = stored_fields::<M>(&mut tx, &fields).await?;
    let mut query = QueryBuilder::<MySql>::new(sql(&format!("UPDATE {{prefix}}{} SET ", M::TABLE)));
    for (index, column) in M::COLUMNS.iter().enumerate() {
        if index > 0 {
            query.push(",");
        }
        query.push(*column).push("=");
        bind(&mut query, &stored[M::field_name(column)])?;
    }
    if let Some(active) = active {
        query.push(",active=").push_bind(active);
    }
    if M::UPDATED_AT {
        query.push(",updated_at=UTC_TIMESTAMP()");
    }
    query
        .push(" WHERE id=")
        .push_bind(id)
        .build()
        .execute(&mut *tx)
        .await
        .map_err(write_error::<M>)?;
    let after = lock::<M>(&mut tx, id).await?;
    audit::record(
        &mut tx,
        caller.user_id,
        "update",
        M::ENTITY,
        id,
        Some(json!(before)),
        Some(json!(after)),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(after))
}

async fn deactivate<M: MasterData>(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<StatusCode, AppError> {
    authorize::<M>(&state, &caller, M::ADMIN_CONTROLS_AVAILABILITY).await?;
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let before = lock::<M>(&mut tx, id).await?;
    if before.active {
        ensure_can_deactivate::<M>(&mut tx, id).await?;
        let touch = if M::UPDATED_AT {
            ",updated_at=UTC_TIMESTAMP()"
        } else {
            ""
        };
        sqlx::query(&sql(&format!(
            "UPDATE {{prefix}}{} SET {}{touch} WHERE id=?",
            M::TABLE,
            M::DEACTIVATE
        )))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        let after = lock::<M>(&mut tx, id).await?;
        audit::record(
            &mut tx,
            caller.user_id,
            "delete",
            M::ENTITY,
            id,
            Some(json!(before)),
            Some(json!(after)),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn authorize<M: MasterData>(
    state: &AppState,
    caller: &EmployeeAccess,
    only_admin: bool,
) -> Result<(), AppError> {
    let admin: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE id=? AND active=1 AND type='admin')",
    ))
    .bind(caller.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    if admin || (!only_admin && caller.allows(&state.database, M::PERMISSION).await?) {
        return Ok(());
    }
    Err(AppError::Forbidden)
}

/// Whether the caller sees the full records (`true`) or only `LIST_FIELDS`.
async fn authorize_list<M: MasterData>(
    state: &AppState,
    caller: &EmployeeAccess,
) -> Result<bool, AppError> {
    match authorize::<M>(state, caller, false).await {
        Ok(()) => return Ok(true),
        Err(AppError::Forbidden) => {}
        Err(error) => return Err(error),
    }
    for permission in M::LIST_PERMISSIONS {
        if caller.allows(&state.database, permission).await? {
            return Ok(false);
        }
    }
    Err(AppError::Forbidden)
}

fn select<M: MasterData>() -> String {
    // Both identifiers and the projection are fixed by the Rust model.
    let mut fields: Vec<String> = M::COLUMNS
        .iter()
        .map(|column| format!("'{}',{}", M::field_name(column), M::read(column)))
        .chain(
            M::READ_ONLY
                .iter()
                .map(|field| format!("'{field}',{}", M::read(field))),
        )
        .collect();
    if M::OPENING_HOURS {
        fields.push(format!("'opening_hours',({OPENING_HOURS})"));
    }
    let fields = fields.join(",");
    sql(&format!(
        "SELECT id, ({}) AS active, JSON_OBJECT({fields}) FROM {{prefix}}{}",
        M::ACTIVE,
        M::SOURCE
    ))
}

async fn lock<M: MasterData>(tx: &mut Tx<'_>, id: i32) -> Result<Record, AppError> {
    // FOR UPDATE on a view would also lock the rows it joins, such as the
    // province, and make unrelated edits wait for each other.
    let _: i32 = sqlx::query_scalar(&sql(&format!(
        "SELECT id FROM {{prefix}}{} WHERE id=? FOR UPDATE",
        M::TABLE
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound(M::ENTITY))?;
    let row = sqlx::query_as(&format!("{} WHERE id=? LOCK IN SHARE MODE", select::<M>()))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound(M::ENTITY))?;
    decode::<M>(row)
}

fn decode<M: MasterData>((id, active, fields): (i32, bool, String)) -> Result<Record, AppError> {
    let mut fields: Map<String, Value> = serde_json::from_str(&fields)
        .map_err(|_| AppError::Internal("Invalid master-data record".into()))?;
    for field in M::BOOLEAN_FIELDS {
        if let Some(value) = fields.get_mut(*field) {
            *value = Value::Bool(
                value
                    .as_bool()
                    .unwrap_or_else(|| value.as_i64().is_some_and(|number| number != 0)),
            );
        }
    }
    if M::OPENING_HOURS
        && let Some(Value::String(rows)) = fields.get_mut("opening_hours")
    {
        *rows = display_opening_hours(rows)?;
    }
    Ok(Record { id, active, fields })
}

fn display_opening_hours(rows: &str) -> Result<String, AppError> {
    opening_hours::from_rows(rows)
        .map(|slots| opening_hours::display(&slots))
        .ok_or_else(|| AppError::Internal("Invalid stored opening hours".into()))
}

/// The fields with the values of the columns they are stored in.
async fn stored_fields<M: MasterData>(
    tx: &mut Tx<'_>,
    fields: &Map<String, Value>,
) -> Result<Map<String, Value>, AppError> {
    let mut stored = fields.clone();
    if M::TABLE == "vehicle" {
        let warehouse_id = fields["warehouse_id"].as_i64();
        let active: Option<bool> = sqlx::query_scalar(&sql(
            "SELECT active FROM {prefix}warehouse WHERE id=? LOCK IN SHARE MODE",
        ))
        .bind(warehouse_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?;
        if active.is_none() || active == Some(false) && fields["status"] != "decommissioned" {
            return Err(AppError::Unprocessable {
                code: "INVALID_VEHICLE_BASE",
                message: "Choose an existing active vehicle base".into(),
            });
        }
    }
    if M::TABLE == "pickup_point" && stored["code"].is_null() {
        stored["code"] = json!(generate_code("P"));
    }
    if M::MODEL_LINK
        && let Some(Value::String(name)) = fields.get("make_model")
    {
        stored["make_model"] = json!(vehicle_model(tx, name).await?);
    }
    Ok(stored)
}

/// Finds the model of a vehicle or adds it.
async fn vehicle_model(tx: &mut Tx<'_>, name: &str) -> Result<i64, AppError> {
    let known: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}vehicle_model WHERE TRIM(CONCAT(make,' ',model))=?
         ORDER BY id LIMIT 1 LOCK IN SHARE MODE",
    ))
    .bind(name)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    if let Some(id) = known {
        return Ok(id.into());
    }
    // The first word is the make, as when the database was normalised.
    // Another request may add the same model first: then its row is used.
    let (make, model) = name.split_once(' ').unwrap_or((name, ""));
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}vehicle_model (make,model) VALUES (?,?)
         ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)",
    ))
    .bind(make)
    .bind(model)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    i64::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted ID".into()))
}

pub(crate) async fn save_opening_hours(
    tx: &mut Tx<'_>,
    id: i32,
    hours: &Value,
) -> Result<(), AppError> {
    sqlx::query(&sql(
        "DELETE FROM {prefix}pickup_point_hours WHERE pickup_point_id=?",
    ))
    .bind(id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    let Some(hours) = hours.as_str() else {
        return Ok(());
    };
    let slots = opening_hours::parse(hours)
        .ok_or_else(|| AppError::Internal("Invalid validated opening hours".into()))?;
    let mut query = QueryBuilder::<MySql>::new(sql(
        "INSERT INTO {prefix}pickup_point_hours (pickup_point_id,weekday,opens_at,closes_at) ",
    ));
    query.push_values(slots, |mut row, slot| {
        row.push_bind(id)
            .push_bind(slot.weekday)
            .push_bind(opening_hours::clock(slot.opens))
            .push_bind(opening_hours::clock(slot.closes));
    });
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    Ok(())
}

fn validated_fields<M: MasterData>(mut data: M) -> Result<Map<String, Value>, AppError> {
    data.validate()?;
    match serde_json::to_value(data) {
        Ok(Value::Object(fields)) => Ok(fields),
        _ => Err(AppError::Internal("Invalid master-data model".into())),
    }
}

fn bind(query: &mut QueryBuilder<'_, MySql>, value: &Value) -> Result<(), AppError> {
    match value {
        Value::Null => {
            query.push_bind(Option::<String>::None);
        }
        Value::String(value) => {
            query.push_bind(value.clone());
        }
        Value::Bool(value) => {
            query.push_bind(*value);
        }
        Value::Number(value) if value.is_i64() => {
            query.push_bind(value.as_i64());
        }
        Value::Number(value) => {
            query.push_bind(value.as_f64());
        }
        _ => return Err(AppError::Internal("Invalid master-data field type".into())),
    }
    Ok(())
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Master-data database operation failed".into())
}

fn write_error<M: MasterData>(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        if M::TABLE == "pickup_point"
            && error
                .as_database_error()
                .is_some_and(|e| e.message().contains("uq_pickup_point_code"))
        {
            return AppError::Conflict {
                code: "DUPLICATE_PICKUP_POINT_CODE",
                message: "A pickup point with that code already exists",
            };
        }
        if M::TABLE == "warehouse" {
            return AppError::Conflict {
                code: "DUPLICATE_WAREHOUSE_NAME",
                message: "A base with that name already exists",
            };
        }
        return AppError::Conflict {
            code: "DUPLICATE_MASTER_DATA",
            message: "A record with the same identifier already exists",
        };
    }
    database_error(error)
}

/// Reuse one format for codes created automatically by the API.
pub(crate) fn generate_code(prefix: &str) -> String {
    format!(
        "{prefix}-{}",
        uuid::Uuid::new_v4().simple().to_string()[..24].to_ascii_uppercase()
    )
}

pub(crate) fn validate_code(code: &str) -> Result<String, AppError> {
    let code = code.trim().to_ascii_uppercase();
    if code.is_empty() || code.chars().count() > 32 || code.chars().any(char::is_control) {
        return Err(AppError::Unprocessable {
            code: "INVALID_CODE",
            message: "Enter a code between 1 and 32 characters".into(),
        });
    }
    Ok(code)
}

/// The master-data row has already been locked by the caller. A deactivation
/// must pass the same rules whether it came from DELETE or PATCH.
async fn ensure_can_deactivate<M: MasterData>(tx: &mut Tx<'_>, id: i32) -> Result<(), AppError> {
    let checks: &[(&str, &str, &str)] = match M::TABLE {
        "warehouse" => &[(
            "SELECT id FROM {prefix}vehicle WHERE warehouse_id=? AND status<>'decommissioned' LIMIT 1 LOCK IN SHARE MODE",
            "BASE_HAS_VEHICLES",
            "The base still has active vehicles",
        )],
        "pickup_point" => &[
            (
                "SELECT id FROM {prefix}v_shipment WHERE pickup_point_id=? AND COALESCE(status,'registered') NOT IN ('delivered','cancelled') LIMIT 1 LOCK IN SHARE MODE",
                "POINT_HAS_SHIPMENTS",
                "The pickup point still has pending shipments",
            ),
            (
                "SELECT id FROM {prefix}v_shipment WHERE drop_off_pickup_point_id=? AND COALESCE(status,'registered') IN ('registered','paid') LIMIT 1 LOCK IN SHARE MODE",
                "POINT_HAS_SHIPMENTS",
                "The pickup point still has pending shipments",
            ),
            (
                "SELECT id FROM {prefix}customer_order WHERE ? IN (origin_pickup_point_id,destination_pickup_point_id) AND status NOT IN ('delivered','received','cancelled','returned') LIMIT 1 LOCK IN SHARE MODE",
                "POINT_HAS_ORDERS",
                "The pickup point still has pending orders",
            ),
            (
                "SELECT id FROM {prefix}route_stop WHERE pickup_point_id=? AND status='pending' LIMIT 1 LOCK IN SHARE MODE",
                "POINT_HAS_ROUTE_STOPS",
                "The pickup point still has pending route stops",
            ),
        ],
        "vehicle" => &[
            (
                "SELECT id FROM {prefix}v_shipment WHERE suggested_vehicle_id=? AND COALESCE(status,'registered') NOT IN ('delivered','cancelled','at_pickup_point') LIMIT 1 LOCK IN SHARE MODE",
                "VEHICLE_HAS_SHIPMENTS",
                "The vehicle still has pending shipments",
            ),
            (
                "SELECT r.id FROM {prefix}route r JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id WHERE a.vehicle_id=? AND r.status<>'closed' LIMIT 1 LOCK IN SHARE MODE",
                "VEHICLE_HAS_ROUTES",
                "The vehicle still has open routes",
            ),
        ],
        _ => &[],
    };
    for (query, code, message) in checks {
        let statement = sql(query);
        let query = sqlx::query_scalar::<_, i32>(&statement).bind(id);
        if query
            .fetch_optional(&mut **tx)
            .await
            .map_err(database_error)?
            .is_some()
        {
            return Err(AppError::Conflict { code, message });
        }
    }
    Ok(())
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}
