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
use models::{Customer, Item, PickupPoint, Supplier, Vehicle};

type Tx<'a> = Transaction<'a, MySql>;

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
        .merge(routes_for::<PickupPoint>(
            "/api/v1/pickup-points",
            "/api/v1/pickup-points/{id}",
        ))
        .merge(routes_for::<Supplier>(
            "/api/v1/suppliers",
            "/api/v1/suppliers/{id}",
        ))
        .merge(routes_for::<Item>("/api/v1/items", "/api/v1/items/{id}"))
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
    const ENTITY: &'static str;
    const PERMISSION: &'static str;
    const COLUMNS: &'static [&'static str];
    const SEARCH: &'static str;
    const SEARCH_PREFIX: Option<&'static str> = None;
    const SUPPLIER_LINK: bool = false;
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
    authorize::<M>(&state, &caller, false).await?;
    let Query(filters) = filters?;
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
        if let Some(column) = M::SEARCH_PREFIX {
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
    Ok(Json(
        rows.into_iter()
            .map(decode::<M>)
            .collect::<Result<Vec<_>, _>>()?,
    ))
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
    if M::SUPPLIER_LINK {
        check_supplier(&mut tx, &fields["supplier_id"]).await?;
    }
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
        bind(&mut query, &fields[M::field_name(column)])?;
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
        .map_err(write_error)?;
    let id = i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted ID".into()))?;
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
    let mut merged = before.fields.clone();
    merged.extend(patch);
    let fields = validated_fields::<M>(
        serde_json::from_value(Value::Object(merged))
            .map_err(|_| invalid("Invalid master-data fields"))?,
    )?;
    if M::SUPPLIER_LINK && fields["supplier_id"] != before.fields["supplier_id"] {
        check_supplier(&mut tx, &fields["supplier_id"]).await?;
    }

    if fields == before.fields && active.unwrap_or(before.active) == before.active {
        tx.commit().await.map_err(database_error)?;
        return Ok(Json(before));
    }
    let mut query = QueryBuilder::<MySql>::new(sql(&format!("UPDATE {{prefix}}{} SET ", M::TABLE)));
    for (index, column) in M::COLUMNS.iter().enumerate() {
        if index > 0 {
            query.push(",");
        }
        query.push(*column).push("=");
        bind(&mut query, &fields[M::field_name(column)])?;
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
        .map_err(write_error)?;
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

fn select<M: MasterData>() -> String {
    // Both identifiers and the projection are fixed by the Rust model.
    let fields = M::COLUMNS
        .iter()
        .map(|column| format!("'{}',{column}", M::field_name(column)))
        .collect::<Vec<_>>()
        .join(",");
    sql(&format!(
        "SELECT id, ({}) AS active, JSON_OBJECT({fields}) FROM {{prefix}}{}",
        M::ACTIVE,
        M::TABLE
    ))
}

async fn lock<M: MasterData>(tx: &mut Tx<'_>, id: i32) -> Result<Record, AppError> {
    let row = sqlx::query_as(&format!("{} WHERE id=? FOR UPDATE", select::<M>()))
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
    Ok(Record { id, active, fields })
}

async fn check_supplier(tx: &mut Tx<'_>, value: &Value) -> Result<(), AppError> {
    if let Some(id) = value.as_i64() {
        let supplier: Option<i32> = sqlx::query_scalar(&sql(
            "SELECT id FROM {prefix}supplier WHERE id=? AND active=1 FOR UPDATE",
        ))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?;
        if supplier.is_none() {
            return Err(AppError::Unprocessable {
                code: "INVALID_SUPPLIER",
                message: "Select an active supplier".into(),
            });
        }
    }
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

fn write_error(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        return AppError::Conflict {
            code: "DUPLICATE_MASTER_DATA",
            message: "A record with the same identifier already exists",
        };
    }
    database_error(error)
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}
