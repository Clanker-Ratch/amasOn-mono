//! `GET /api/v1/access-rules?role=ID` or `?user=ID` (#558): the file and mail
//! rules of a role or a person, so the administrator can explain and check who
//! can do what in Documents (and so in FTP, which applies the same grants) and
//! in mail.
//!
//! It lists the grants as they are stored, each with where it comes from, not
//! the inherited result per folder: a grant on a folder opens everything
//! inside it, which the path already shows.

use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;

use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/access-rules", get(rules))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Subject {
    role: Option<i32>,
    user: Option<i32>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
struct Named {
    id: i32,
    name: String,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
struct Member {
    id: i32,
    email: String,
    /// The mailbox on the mail server, or `None` without one.
    mailbox: Option<String>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Holder {
    Role {
        id: i32,
        name: String,
        /// Everyone who holds the role, with their mailbox.
        members: Vec<Member>,
    },
    User {
        id: i32,
        name: String,
        email: String,
        mailbox: Option<String>,
        roles: Vec<Named>,
        department: Option<Named>,
        /// The administrator sees every shared drive whatever the grants say.
        administrator: bool,
    },
}

/// One stored grant. `via` is where it comes from: `role` (with
/// `role_name`), `user`, `department`, `company` or `drive` (the owner of a
/// private drive).
#[derive(Serialize, Debug, PartialEq, Eq)]
struct Rule {
    id: i32,
    /// The folder's path from its drive, or the document's folder path.
    path: String,
    /// The document's name; `None` for a folder.
    name: Option<String>,
    access_level: String,
    via: String,
    role_name: Option<String>,
}

#[derive(Serialize)]
struct Rules {
    holder: Holder,
    folders: Vec<Rule>,
    documents: Vec<Rule>,
}

/// The path of every folder that is not in the trash.
const PATHS: &str = "WITH RECURSIVE paths AS (
        SELECT id, CAST(name AS CHAR(2000)) AS path FROM {prefix}folder
        WHERE parent_folder_id IS NULL AND trashed_at IS NULL
        UNION ALL
        SELECT f.id, CONCAT(p.path, '/', f.name) FROM {prefix}folder AS f
        JOIN paths AS p ON p.id = f.parent_folder_id WHERE f.trashed_at IS NULL)";

type Row = (i32, String, Option<String>, String, String, Option<String>);

async fn rules(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    subject: Result<Query<Subject>, QueryRejection>,
) -> Result<Json<Rules>, AppError> {
    let Query(subject) = subject?;
    administrator(&state.database, caller.user_id).await?;
    match (subject.role, subject.user) {
        (Some(role), None) if role > 0 => role_rules(&state, role).await,
        (None, Some(user)) if user > 0 => user_rules(&state, user).await,
        _ => Err(AppError::InvalidRequest(
            "Give either role or user, as a positive id".into(),
        )),
    }
    .map(Json)
}

/// Only an active administrator reads every role's and person's rules.
async fn administrator(database: &MySqlPool, user_id: i32) -> Result<(), AppError> {
    sqlx::query_scalar::<_, i32>(&sql(
        "SELECT id FROM {prefix}app_user WHERE id = ? AND active = 1 AND type = 'admin'",
    ))
    .bind(user_id)
    .fetch_optional(database)
    .await
    .map_err(db_error)?
    .map(|_| ())
    .ok_or(AppError::Forbidden)
}

async fn role_rules(state: &AppState, role: i32) -> Result<Rules, AppError> {
    let database = &state.database;
    let name = sqlx::query_scalar::<_, String>(&sql("SELECT name FROM {prefix}role WHERE id = ?"))
        .bind(role)
        .fetch_optional(database)
        .await
        .map_err(db_error)?
        .ok_or(AppError::NotFound("role"))?;
    let members = sqlx::query_as::<_, (i32, String)>(&sql(
        "SELECT u.id, u.email FROM {prefix}user_role AS ur
         JOIN {prefix}app_user AS u ON u.id = ur.user_id
         WHERE ur.role_id = ? AND u.active = 1 ORDER BY u.email",
    ))
    .bind(role)
    .fetch_all(database)
    .await
    .map_err(db_error)?
    .into_iter()
    .map(|(id, email)| Member {
        id,
        mailbox: state.mail.mailbox_address(&email),
        email,
    })
    .collect();
    let folders = fetch(
        database,
        &format!(
            "{PATHS} SELECT p.id, p.path, NULL, CAST(fp.access_level AS CHAR), 'role', r.name
             FROM {{prefix}}folder_permission AS fp JOIN paths AS p ON p.id = fp.folder_id
             JOIN {{prefix}}role AS r ON r.id = fp.role_id
             WHERE fp.role_id = ? ORDER BY p.path"
        ),
        &[role],
    )
    .await?;
    let documents = fetch(
        database,
        &format!(
            "{PATHS} SELECT d.id, p.path, d.name, CAST(dp.access_level AS CHAR), 'role', r.name
             FROM {{prefix}}document_permission AS dp
             JOIN {{prefix}}document AS d ON d.id = dp.document_id
             JOIN paths AS p ON p.id = d.folder_id
             JOIN {{prefix}}role AS r ON r.id = dp.role_id
             WHERE dp.role_id = ? AND d.active = 1 AND d.trashed_at IS NULL
             ORDER BY p.path, d.name"
        ),
        &[role],
    )
    .await?;
    Ok(Rules {
        holder: Holder::Role {
            id: role,
            name,
            members,
        },
        folders,
        documents,
    })
}

async fn user_rules(state: &AppState, user: i32) -> Result<Rules, AppError> {
    let database = &state.database;
    let (name, last_name, email, kind, department_id) =
        sqlx::query_as::<_, (String, Option<String>, String, String, Option<i32>)>(&sql(
            "SELECT name, last_name, email, CAST(type AS CHAR), department_id
             FROM {prefix}app_user WHERE id = ? AND type IN ('admin', 'employee')",
        ))
        .bind(user)
        .fetch_optional(database)
        .await
        .map_err(db_error)?
        .ok_or(AppError::NotFound("user"))?;
    let roles = sqlx::query_as::<_, (i32, String)>(&sql(
        "SELECT r.id, r.name FROM {prefix}user_role AS ur JOIN {prefix}role AS r ON r.id = ur.role_id
         WHERE ur.user_id = ? ORDER BY r.name",
    ))
    .bind(user)
    .fetch_all(database)
    .await
    .map_err(db_error)?
    .into_iter()
    .map(|(id, name)| Named { id, name })
    .collect();
    let department = match department_id {
        Some(id) => sqlx::query_scalar::<_, String>(&sql(
            "SELECT name FROM {prefix}department WHERE id = ?",
        ))
        .bind(id)
        .fetch_optional(database)
        .await
        .map_err(db_error)?
        .map(|name| Named { id, name }),
        None => None,
    };

    // A grant through a role, to the person, to their department or to the
    // whole company, plus the private drive they own.
    let folders = fetch(
        database,
        &format!(
            "{PATHS} SELECT * FROM (
               SELECT p.id, p.path, NULL AS item, CAST(fp.access_level AS CHAR) AS level,
                      'role' AS via, r.name AS role_name
               FROM {{prefix}}user_role AS ur
               JOIN {{prefix}}folder_permission AS fp ON fp.role_id = ur.role_id
               JOIN {{prefix}}role AS r ON r.id = ur.role_id
               JOIN paths AS p ON p.id = fp.folder_id WHERE ur.user_id = ?
               UNION ALL
               SELECT p.id, p.path, NULL, CAST(g.access_level AS CHAR), CAST(g.scope AS CHAR), NULL
               FROM {{prefix}}folder_grant AS g JOIN paths AS p ON p.id = g.folder_id
               WHERE (g.scope = 'user' AND g.user_id = ?)
                  OR (g.scope = 'department' AND g.department_id = ?) OR g.scope = 'company'
               UNION ALL
               SELECT p.id, p.path, NULL, 'owner', 'drive', NULL
               FROM {{prefix}}folder AS f JOIN paths AS p ON p.id = f.id
               WHERE f.drive_owner_id = ? AND f.parent_folder_id IS NULL
             ) AS rules ORDER BY 2, 5"
        ),
        &[user, user, department_id.unwrap_or(0), user],
    )
    .await?;
    let documents = fetch(
        database,
        &format!(
            "{PATHS} SELECT * FROM (
               SELECT d.id, p.path, d.name AS item, CAST(dp.access_level AS CHAR) AS level,
                      'role' AS via, r.name AS role_name
               FROM {{prefix}}user_role AS ur
               JOIN {{prefix}}document_permission AS dp ON dp.role_id = ur.role_id
               JOIN {{prefix}}role AS r ON r.id = ur.role_id
               JOIN {{prefix}}document AS d ON d.id = dp.document_id
               JOIN paths AS p ON p.id = d.folder_id
               WHERE ur.user_id = ? AND d.active = 1 AND d.trashed_at IS NULL
               UNION ALL
               SELECT d.id, p.path, d.name, CAST(g.access_level AS CHAR), CAST(g.scope AS CHAR), NULL
               FROM {{prefix}}document_grant AS g
               JOIN {{prefix}}document AS d ON d.id = g.document_id
               JOIN paths AS p ON p.id = d.folder_id
               WHERE d.active = 1 AND d.trashed_at IS NULL
                 AND ((g.scope = 'user' AND g.user_id = ?)
                   OR (g.scope = 'department' AND g.department_id = ?) OR g.scope = 'company')
             ) AS rules ORDER BY 2, 3, 5"
        ),
        &[user, user, department_id.unwrap_or(0)],
    )
    .await?;

    let name = match last_name {
        Some(last) if !last.is_empty() => format!("{name} {last}"),
        _ => name,
    };
    Ok(Rules {
        holder: Holder::User {
            id: user,
            name,
            mailbox: state.mail.mailbox_address(&email),
            email,
            roles,
            department,
            administrator: kind == "admin",
        },
        folders,
        documents,
    })
}

async fn fetch(database: &MySqlPool, query: &str, ids: &[i32]) -> Result<Vec<Rule>, AppError> {
    let query = sql(query);
    let mut rows = sqlx::query_as::<_, Row>(&query);
    for id in ids {
        rows = rows.bind(id);
    }
    Ok(rows
        .fetch_all(database)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|(id, path, name, access_level, via, role_name)| Rule {
            id,
            path,
            name,
            access_level,
            via,
            role_name,
        })
        .collect())
}

fn db_error(error: sqlx::Error) -> AppError {
    AppError::Internal(format!("Access rules query failed: {error}"))
}
