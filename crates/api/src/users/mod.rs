use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
    routing::get,
};
use domain::events::DomainEvent;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;

use crate::{
    AppState,
    applications::{NewCollaborator, insert_collaborator},
    auth::EmployeeAccess,
    credentials::{acceptable_new_password, hash_password},
    error::AppError,
};

mod repo;
use repo::{Department, ListedUser, Manager, Role, User};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/users", get(list_users).post(create_user))
        .route(
            "/api/v1/users/{id}",
            get(get_user).patch(edit_user).delete(deactivate_user),
        )
        .route(
            "/api/v1/users/{id}/roles/{role_id}",
            axum::routing::put(assign_role).delete(revoke_role),
        )
        .route(
            "/api/v1/users/{id}/mail-password",
            axum::routing::put(reset_mail_password),
        )
        .route("/api/v1/roles", get(list_roles))
        .route("/api/v1/departments", get(list_departments))
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UserType {
    Admin,
    #[default]
    Employee,
    Collaborator,
    Customer,
    Service,
}

impl UserType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Employee => "employee",
            Self::Collaborator => "collaborator",
            Self::Customer => "customer",
            Self::Service => "service",
        }
    }
}

/// The tabs of the users screen: staff of the system, collaborators (outside
/// drivers, pickup points and sellers) and accounts that are only customers.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UserGroup {
    System,
    Collaborators,
    Customers,
}

impl UserGroup {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Collaborators => "collaborators",
            Self::Customers => "customers",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewUser {
    email: String,
    name: String,
    last_name: Option<String>,
    phone: Option<String>,
    department_id: Option<i32>,
    #[serde(default, rename = "type")]
    kind: UserType,
    password: String,
    /// The collaborator record of a `collaborator` user, which the accounts
    /// of this type need to show in the collaborator lists. Refused for any
    /// other type.
    collaborator: Option<NewCollaborator>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserPatch {
    email: Option<String>,
    name: Option<String>,
    #[serde(default, deserialize_with = "explicit_null")]
    last_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "explicit_null")]
    phone: Option<Option<String>>,
    #[serde(default, deserialize_with = "explicit_null")]
    department_id: Option<Option<i32>>,
    active: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserFilters {
    #[serde(rename = "type")]
    kind: Option<UserType>,
    group: Option<UserGroup>,
    department_id: Option<i32>,
    active: Option<bool>,
}

fn explicit_null<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

#[derive(Serialize)]
struct UserWithRoles {
    #[serde(flatten)]
    user: User,
    role_ids: Vec<i32>,
}

async fn list_users(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    query: Result<Query<UserFilters>, QueryRejection>,
) -> Result<Json<Vec<ListedUser>>, AppError> {
    let Query(filters) =
        query.map_err(|_| AppError::InvalidRequest("Invalid user filters".into()))?;
    if filters.department_id.is_some_and(|id| id <= 0) {
        return Err(AppError::InvalidRequest("Invalid user filters".into()));
    }
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    let result = repo::list_users(&mut tx, state.auth_only, actor.department, &filters).await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(result))
}

async fn get_user(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
) -> Result<Json<UserWithRoles>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    let user = User::lock(&mut tx, id).await?;
    actor.check_target(&user)?;
    let role_ids = repo::role_ids(&mut tx, id).await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(UserWithRoles { user, role_ids }))
}

async fn list_roles(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Vec<Role>>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    let roles = repo::list_roles(&mut tx, actor.department).await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(roles))
}

/// The departments a manager can pick in the users screen: every one for the
/// administrator, only their own for a head of department.
async fn list_departments(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Vec<Department>>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    let departments = repo::list_departments(&mut tx, actor.department).await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(departments))
}

async fn create_user(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<NewUser>, JsonRejection>,
) -> Result<(StatusCode, Json<User>), AppError> {
    let Json(input) = body.map_err(|_| AppError::InvalidRequest("Invalid user request".into()))?;
    if matches!(input.kind, UserType::Service) {
        return Err(AppError::InvalidRequest("Invalid user request".into()));
    }
    let mut user = User {
        id: 0,
        email: input.email.trim().to_ascii_lowercase(),
        name: input.name.trim().to_owned(),
        last_name: input.last_name,
        phone: input.phone,
        kind: input.kind.as_str().into(),
        department_id: input.department_id,
        active: true,
    };
    validate(&user)?;
    let collaborator = match (input.kind, input.collaborator) {
        (UserType::Collaborator, Some(data)) => Some(data.validate()?),
        (UserType::Collaborator, None) => {
            return Err(AppError::InvalidRequest(
                "A collaborator needs its tax ID, type and legal name".into(),
            ));
        }
        (_, Some(_)) => {
            return Err(AppError::InvalidRequest(
                "Only a collaborator user takes collaborator details".into(),
            ));
        }
        (_, None) => None,
    };
    if !acceptable_new_password(&input.password) {
        return Err(AppError::InvalidRequest(
            "The password needs at least 10 characters".into(),
        ));
    }

    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    actor.check_target(&user)?;
    repo::check_department(&mut tx, user.department_id).await?;
    let hash = hash_password(input.password)
        .await
        .map_err(|_| AppError::Internal("Password hashing failed".into()))?;

    user.id = repo::insert_user(&mut tx, &user, &hash).await?;
    if let Some(mut data) = collaborator {
        // The account's email is the contact one unless another is given.
        data.default_email(&user.email);
        insert_collaborator(&mut tx, user.id, &data).await?;
    }
    crate::audit::record_auth(
        &state,
        &mut tx,
        actor.id,
        "create",
        "user",
        user.id,
        (None, Some(json!(user))),
    )
    .await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok((StatusCode::CREATED, Json(user)))
}

async fn edit_user(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
    body: Result<Json<UserPatch>, JsonRejection>,
) -> Result<Json<User>, AppError> {
    let Json(patch) = body.map_err(|_| AppError::InvalidRequest("Invalid user request".into()))?;
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    let previous = User::lock(&mut tx, id).await?;
    actor.check_target(&previous)?;
    let user = User {
        email: patch.email.map_or_else(
            || previous.email.clone(),
            |email| email.trim().to_ascii_lowercase(),
        ),
        name: patch
            .name
            .map_or_else(|| previous.name.clone(), |name| name.trim().to_owned()),
        last_name: patch
            .last_name
            .unwrap_or_else(|| previous.last_name.clone()),
        phone: patch.phone.unwrap_or_else(|| previous.phone.clone()),
        department_id: patch.department_id.unwrap_or(previous.department_id),
        active: patch.active.unwrap_or(previous.active),
        ..previous.clone()
    };
    actor.check_target(&user)?;
    validate(&user)?;
    let mut invalidation = None;
    if user != previous {
        if user.department_id != previous.department_id {
            repo::check_department(&mut tx, user.department_id).await?;
            repo::check_department_transfer(&mut tx, &user).await?;
        }
        repo::update_user(&mut tx, &user).await?;
        if previous.active && !user.active {
            // Their private drive goes to the head of their department (#427).
            crate::documents::hand_over_drive(&mut tx, actor.id, id).await?;
        }
        let event = if previous.active && !user.active {
            Some(DomainEvent::UserDisabled { user_id: id })
        } else if user.department_id != previous.department_id || user.active != previous.active {
            Some(DomainEvent::PermissionsChanged { user_id: id })
        } else {
            None
        };
        if let Some(event) = event {
            invalidation = Some(
                state
                    .events
                    .stage(&mut *tx, Some(&actor.email), event)
                    .await?,
            );
        }
        crate::audit::record_auth(
            &state,
            &mut tx,
            actor.id,
            "update",
            "user",
            id,
            (Some(json!(previous)), Some(json!(user))),
        )
        .await?;
    }
    tx.commit().await.map_err(repo::db_error)?;
    if let Some(event) = invalidation {
        state.events.dispatch(event);
    }
    Ok(Json(user))
}

async fn deactivate_user(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
) -> Result<StatusCode, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    let mut user = User::lock(&mut tx, id).await?;
    actor.check_target(&user)?;
    let invalidation = if user.active {
        let before = json!(user);
        user.active = false;
        repo::update_user(&mut tx, &user).await?;
        // Their private drive goes to the head of their department (#427).
        crate::documents::hand_over_drive(&mut tx, actor.id, id).await?;
        crate::audit::record_auth(
            &state,
            &mut tx,
            actor.id,
            "delete",
            "user",
            id,
            (Some(before), Some(json!(user))),
        )
        .await?;
        Some(
            state
                .events
                .stage(
                    &mut *tx,
                    Some(&actor.email),
                    DomainEvent::UserDisabled { user_id: id },
                )
                .await?,
        )
    } else {
        None
    };
    tx.commit().await.map_err(repo::db_error)?;
    if let Some(event) = invalidation {
        state.events.dispatch(event);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// What a standard mail client needs, with the password shown only here.
#[derive(Serialize)]
struct MailClientAccess {
    mailbox: String,
    password: String,
    host: String,
    /// Implicit TLS on both ports; SMTP also takes STARTTLS on 587.
    imap_port: u16,
    smtp_port: u16,
}

/// `PUT /api/v1/users/{id}/mail-password`: the administrator gives an
/// employee a new password for a standard mail client (IMAP and SMTP).
/// Any earlier one stops working; the web mail is not affected.
async fn reset_mail_password(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
) -> Result<Json<MailClientAccess>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller.user_id).await?;
    // Mailbox credentials are the administrator's alone, not a head's.
    if actor.department.is_some() {
        return Err(AppError::Forbidden);
    }
    let email: Option<String> = sqlx::query_scalar(&crate::tables::sql(
        "SELECT email FROM {prefix}app_user
         WHERE id = ? AND active = 1 AND type IN ('employee', 'admin')",
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(repo::db_error)?;
    let Some(email) = email else {
        return Err(AppError::Unprocessable {
            code: "NO_MAILBOX",
            message: "Only an active employee or administrator has a mailbox".into(),
        });
    };
    let (mailbox, access) = state.mail.client_password(&email).await?;
    // The password never reaches the log.
    crate::audit::record_auth(
        &state,
        &mut tx,
        actor.id,
        "update",
        "mail_client_password",
        id,
        (None, Some(json!({ "mailbox": mailbox }))),
    )
    .await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(MailClientAccess {
        mailbox,
        password: access.password,
        host: access.host,
        imap_port: 993,
        smtp_port: 465,
    }))
}

async fn assign_role(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path((id, role_id)): Path<(i32, i32)>,
) -> Result<StatusCode, AppError> {
    change_role(&state, caller.user_id, id, role_id, true).await
}

async fn revoke_role(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path((id, role_id)): Path<(i32, i32)>,
) -> Result<StatusCode, AppError> {
    change_role(&state, caller.user_id, id, role_id, false).await
}

async fn change_role(
    state: &AppState,
    caller_id: i32,
    id: i32,
    role_id: i32,
    assign: bool,
) -> Result<StatusCode, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = Manager::lock(&mut tx, caller_id).await?;
    let user = User::lock(&mut tx, id).await?;
    actor.check_target(&user)?;
    let role = Role::lock(&mut tx, role_id).await?;
    actor.check_role(&role)?;
    if assign
        && (!user.active
            || role.department_id.is_some() && user.department_id != role.department_id)
    {
        return Err(AppError::Unprocessable {
            code: "INVALID_ROLE_ASSIGNMENT",
            message: "The user must be active and eligible for the role's department".into(),
        });
    }
    let before = repo::role_grant(&mut tx, id, role_id).await?;
    let changed = if assign && before.is_none() {
        repo::assign_role(&mut tx, actor.id, id, role_id).await?;
        crate::audit::record_auth(
            state,
            &mut tx,
            actor.id,
            "create",
            "user_role",
            id,
            (
                None,
                Some(json!({"role_id": role_id, "assigned_by": actor.id})),
            ),
        )
        .await?;
        true
    } else if !assign && let Some(previous_actor) = before {
        repo::revoke_role(&mut tx, id, role_id).await?;
        crate::audit::record_auth(
            state,
            &mut tx,
            actor.id,
            "delete",
            "user_role",
            id,
            (
                Some(json!({"role_id": role_id, "assigned_by": previous_actor})),
                None,
            ),
        )
        .await?;
        true
    } else {
        false
    };
    let invalidation = if changed {
        Some(
            state
                .events
                .stage(
                    &mut *tx,
                    Some(&actor.email),
                    DomainEvent::PermissionsChanged { user_id: id },
                )
                .await?,
        )
    } else {
        None
    };
    tx.commit().await.map_err(repo::db_error)?;
    if let Some(event) = invalidation {
        state.events.dispatch(event);
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate(user: &User) -> Result<(), AppError> {
    let valid_email = user.email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    });
    if !valid_email
        || user.email.chars().count() > 150
        || user
            .email
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
        || user.name.is_empty()
        || user.name.chars().count() > 80
        || user
            .last_name
            .as_ref()
            .is_some_and(|value| value.chars().count() > 120)
        || user
            .phone
            .as_ref()
            .is_some_and(|value| value.chars().count() > 20)
        || user.department_id.is_some_and(|id| id <= 0)
    {
        return Err(AppError::InvalidRequest("Invalid user details".into()));
    }
    Ok(())
}
