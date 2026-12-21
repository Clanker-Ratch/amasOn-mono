//! Who may open a folder or a document (#406): roles, as before, and also one
//! person, everyone in a department or everyone in the company. The list of a
//! folder or a document is read and replaced as a whole, like the permissions
//! of a single document (DOC-07), so a change never leaves it half applied.

use std::collections::BTreeMap;

use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    Grant, Tx, check_role, database_error, invalid, load_document, lock_folder,
    require_folder_manager,
};
use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

/// The most grants a folder or a document can list.
const MAX_GRANTS: usize = 200;
/// The most people the search returns.
const MAX_PEOPLE: i64 = 20;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/folders/{id}/grants",
            get(list_folder_grants).put(replace_folder_grants),
        )
        .route(
            "/api/v1/documents/{id}/grants",
            get(list_document_grants).put(replace_document_grants),
        )
        .route("/api/v1/documents/people", get(search_people))
        .route("/api/v1/documents/departments", get(list_departments))
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Role,
    User,
    Department,
    Company,
}

impl Kind {
    fn scope(self) -> &'static str {
        match self {
            Kind::Role => "role",
            Kind::User => "user",
            Kind::Department => "department",
            Kind::Company => "company",
        }
    }
}

/// A grantee: a role, a person or a department by id, or the company (id 0).
type Key = (Kind, i32);
type Grants = BTreeMap<Key, Grant>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantInput {
    #[serde(rename = "type")]
    kind: Kind,
    id: Option<i32>,
    access_level: Grant,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantList {
    grants: Vec<GrantInput>,
}

#[derive(Serialize)]
struct GrantView {
    #[serde(rename = "type")]
    kind: Kind,
    /// Null for the company.
    id: Option<i32>,
    /// The role, person or department; null for the company.
    name: Option<String>,
    /// Only for a person.
    email: Option<String>,
    access_level: Grant,
}

#[derive(Clone, Copy)]
enum Target {
    Folder,
    Document,
}

impl Target {
    fn column(self) -> &'static str {
        match self {
            Target::Folder => "folder_id",
            Target::Document => "document_id",
        }
    }
    fn roles(self) -> &'static str {
        match self {
            Target::Folder => "folder_permission",
            Target::Document => "document_permission",
        }
    }
    fn others(self) -> &'static str {
        match self {
            Target::Folder => "folder_grant",
            Target::Document => "document_grant",
        }
    }
}

async fn list_folder_grants(
    state: State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Vec<GrantView>>, AppError> {
    list(state, caller, path, Target::Folder).await
}

async fn list_document_grants(
    state: State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Vec<GrantView>>, AppError> {
    list(state, caller, path, Target::Document).await
}

async fn replace_folder_grants(
    state: State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<GrantList>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    replace(state, caller, path, body, Target::Folder).await
}

async fn replace_document_grants(
    state: State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<GrantList>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    replace(state, caller, path, body, Target::Document).await
}

async fn list(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    target: Target,
) -> Result<Json<Vec<GrantView>>, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock_managed(&mut tx, caller.user_id, id, target).await?;
    let grants = load(&mut tx, id, target).await?;
    let mut views = Vec::with_capacity(grants.len());
    for (&key, &access_level) in &grants {
        views.push(view(&mut tx, key, access_level).await?);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(views))
}

/// Replaces the whole list. For a document, an empty list returns it to the
/// permissions of its folder; for a folder, only the administrator keeps it.
async fn replace(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<GrantList>, JsonRejection>,
    target: Target,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let Json(input) = body.map_err(|_| invalid("Invalid permission request"))?;
    if input.grants.len() > MAX_GRANTS {
        return Err(invalid("Too many permissions"));
    }
    let mut after = Grants::new();
    for grant in input.grants {
        let key = match (grant.kind, grant.id) {
            (Kind::Company, None | Some(0)) => (Kind::Company, 0),
            (Kind::Company, Some(_)) => return Err(invalid("The company takes no id")),
            (kind, Some(id)) if id > 0 => (kind, id),
            _ => return Err(invalid("Missing id")),
        };
        if after.insert(key, grant.access_level).is_some() {
            return Err(invalid("Each one can appear only once"));
        }
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (department, can_grant_owner) = lock_managed(&mut tx, caller.user_id, id, target).await?;
    for &(kind, grantee) in after.keys() {
        match kind {
            Kind::Role => check_role(&mut tx, grantee, department).await?,
            Kind::User => check_person(&mut tx, grantee).await?,
            Kind::Department => check_department(&mut tx, grantee).await?,
            Kind::Company => {}
        }
    }
    let before = load(&mut tx, id, target).await?;
    if !can_grant_owner
        && (before
            .iter()
            .any(|(key, level)| *level == Grant::Owner && after.get(key) != Some(level))
            || after
                .iter()
                .any(|(key, level)| *level == Grant::Owner && before.get(key) != Some(level)))
    {
        return Err(AppError::Forbidden);
    }
    if before != after {
        write(&mut tx, id, target, &after).await?;
        let action = match (before.is_empty(), after.is_empty()) {
            (true, _) => "create",
            (_, true) => "delete",
            _ => "update",
        };
        let logged = |grants: &Grants| (!grants.is_empty()).then(|| json!(recorded(grants)));
        audit::record(
            &mut tx,
            caller.user_id,
            action,
            target.others(),
            id,
            logged(&before),
            logged(&after),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PeopleQuery {
    q: String,
}

#[derive(Serialize)]
struct Person {
    id: i32,
    name: String,
    email: String,
    department: Option<String>,
}

/// Active employees whose name or email contains the text, for the grant
/// dialog. Any employee can share what they own or edit (#427), so any
/// employee can search.
async fn search_people(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    query: Result<Query<PeopleQuery>, QueryRejection>,
) -> Result<Json<Vec<Person>>, AppError> {
    let Query(query) = query.map_err(|_| invalid("Invalid search"))?;
    let text = query.q.trim();
    if text.is_empty() || text.chars().count() > 100 {
        return Err(invalid("Write between 1 and 100 characters"));
    }
    let pattern = format!("%{}%", escape_like(text));
    let _ = caller;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let rows: Vec<(i32, String, String, Option<String>)> = sqlx::query_as(&sql(
        "SELECT u.id, CONCAT_WS(' ', u.name, u.last_name) AS name, u.email, d.name AS department
         FROM {prefix}app_user u LEFT JOIN {prefix}department d ON d.id = u.department_id
         WHERE u.active = 1 AND u.type IN ('employee', 'admin')
           AND (CONCAT_WS(' ', u.name, u.last_name) LIKE ? OR u.email LIKE ?)
         ORDER BY u.name, u.last_name, u.id LIMIT ?",
    ))
    .bind(&pattern)
    .bind(&pattern)
    .bind(MAX_PEOPLE)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let people = rows
        .into_iter()
        .map(|(id, name, email, department)| Person {
            id,
            name,
            email,
            department,
        })
        .collect();
    tx.commit().await.map_err(database_error)?;
    Ok(Json(people))
}

fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Locks the folder (and the document) and returns the folder's department.
/// Whoever can edit the folder may share it, as in Google Drive (#427): the
/// owner of a private drive, its editors, and in a shared drive also the
/// administrator and the head of its department.
async fn lock_managed(
    tx: &mut Tx<'_>,
    user: i32,
    id: i32,
    target: Target,
) -> Result<(Option<i32>, bool), AppError> {
    let folder = match target {
        Target::Folder => id,
        Target::Document => load_document(tx, id).await?.0.folder_id,
    };
    let department = lock_folder(tx, folder).await?;
    let access = super::access::load(tx, user).await?;
    let private = access
        .folders
        .get(&access.root(folder))
        .is_some_and(|root| root.drive_owner.is_some());
    let level = access.level(folder);
    if level == Some(Grant::Owner) {
        return Ok((department, true));
    }
    if level == Some(Grant::Edit) {
        let can_grant_owner = if private {
            false
        } else {
            match require_folder_manager(tx, user, department).await {
                Ok(()) => true,
                Err(AppError::Forbidden) => false,
                Err(error) => return Err(error),
            }
        };
        return Ok((department, can_grant_owner));
    }
    if private {
        return Err(if access.level(folder).is_none() {
            AppError::NotFound("Folder")
        } else {
            AppError::Forbidden
        });
    }
    require_folder_manager(tx, user, department).await?;
    Ok((department, true))
}

#[derive(Serialize)]
struct DepartmentView {
    id: i32,
    name: String,
}

/// Every department, to share with one of them.
async fn list_departments(
    State(state): State<AppState>,
    _caller: EmployeeAccess,
) -> Result<Json<Vec<DepartmentView>>, AppError> {
    let rows: Vec<(i32, String)> = sqlx::query_as(&sql(
        "SELECT id, name FROM {prefix}department ORDER BY name",
    ))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name)| DepartmentView { id, name })
            .collect(),
    ))
}

async fn check_person(tx: &mut Tx<'_>, user: i32) -> Result<(), AppError> {
    let exists: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE id = ? AND active = 1
           AND type IN ('employee', 'admin') FOR UPDATE)",
    ))
    .bind(user)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if exists {
        Ok(())
    } else {
        Err(AppError::NotFound("Person"))
    }
}

async fn check_department(tx: &mut Tx<'_>, department: i32) -> Result<(), AppError> {
    let exists: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}department WHERE id = ? FOR UPDATE)",
    ))
    .bind(department)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if exists {
        Ok(())
    } else {
        Err(AppError::NotFound("Department"))
    }
}

async fn load(tx: &mut Tx<'_>, id: i32, target: Target) -> Result<Grants, AppError> {
    let level = |value: &str| {
        Grant::parse(value).ok_or_else(|| AppError::Internal("Invalid stored grant".into()))
    };
    let roles: Vec<(i32, String)> = sqlx::query_as(&sql(&format!(
        "SELECT role_id, CAST(access_level AS CHAR) FROM {{prefix}}{} WHERE {} = ?",
        target.roles(),
        target.column()
    )))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let others: Vec<(String, i32, String)> = sqlx::query_as(&sql(&format!(
        "SELECT CAST(scope AS CHAR), COALESCE(user_id, department_id, 0), CAST(access_level AS CHAR)
         FROM {{prefix}}{} WHERE {} = ?",
        target.others(),
        target.column()
    )))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let mut grants: Grants = roles
        .into_iter()
        .map(|(role, value)| Ok(((Kind::Role, role), level(&value)?)))
        .collect::<Result<_, AppError>>()?;
    for (scope, grantee, value) in others {
        let kind = match scope.as_str() {
            "user" => Kind::User,
            "department" => Kind::Department,
            _ => Kind::Company,
        };
        // Two rows for the same grantee can only come from outside the API:
        // the higher level is the one that applies.
        let entry = grants.entry((kind, grantee)).or_insert(Grant::View);
        *entry = (*entry).max(level(&value)?);
    }
    Ok(grants)
}

async fn write(tx: &mut Tx<'_>, id: i32, target: Target, grants: &Grants) -> Result<(), AppError> {
    for table in [target.roles(), target.others()] {
        sqlx::query(&sql(&format!(
            "DELETE FROM {{prefix}}{table} WHERE {} = ?",
            target.column()
        )))
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    }
    for (&(kind, grantee), access) in grants {
        let statement = match kind {
            Kind::Role => format!(
                "INSERT INTO {{prefix}}{} ({}, role_id, access_level) VALUES (?, ?, ?)",
                target.roles(),
                target.column()
            ),
            _ => format!(
                "INSERT INTO {{prefix}}{} ({}, scope, user_id, department_id, access_level)
                 VALUES (?, ?, ?, ?, ?)",
                target.others(),
                target.column()
            ),
        };
        let statement = sql(&statement);
        let query = sqlx::query(&statement).bind(id);
        let query = match kind {
            Kind::Role => query.bind(grantee),
            _ => query
                .bind(kind.scope())
                .bind((kind == Kind::User).then_some(grantee))
                .bind((kind == Kind::Department).then_some(grantee)),
        };
        query
            .bind(access.value())
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
    }
    Ok(())
}

async fn view(
    tx: &mut Tx<'_>,
    (kind, id): Key,
    access_level: Grant,
) -> Result<GrantView, AppError> {
    let (name, email): (Option<String>, Option<String>) = match kind {
        Kind::Role => (
            sqlx::query_scalar(&sql("SELECT name FROM {prefix}role WHERE id = ?"))
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(database_error)?,
            None,
        ),
        Kind::User => sqlx::query_as(&sql(
            "SELECT CONCAT_WS(' ', name, last_name), email FROM {prefix}app_user WHERE id = ?",
        ))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .map_or((None, None), |(name, email)| (Some(name), Some(email))),
        Kind::Department => (
            sqlx::query_scalar(&sql("SELECT name FROM {prefix}department WHERE id = ?"))
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(database_error)?,
            None,
        ),
        Kind::Company => (None, None),
    };
    Ok(GrantView {
        kind,
        id: (kind != Kind::Company).then_some(id),
        name,
        email,
        access_level,
    })
}

/// The list as the audit log stores it.
fn recorded(grants: &Grants) -> Vec<serde_json::Value> {
    grants
        .iter()
        .map(|(&(kind, id), access)| {
            json!({
                "type": kind.scope(),
                "id": (kind != Kind::Company).then_some(id),
                "access_level": access.value(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_the_wildcards_of_like() {
        assert_eq!(escape_like("50%_a\\b"), "50\\%\\_a\\\\b");
    }

    #[test]
    fn records_the_company_without_an_id() {
        let grants = Grants::from([
            ((Kind::Company, 0), Grant::View),
            ((Kind::User, 7), Grant::Edit),
        ]);
        assert_eq!(
            json!(recorded(&grants)),
            json!([
                {"type": "user", "id": 7, "access_level": "edit"},
                {"type": "company", "id": null, "access_level": "view"},
            ])
        );
    }
}
