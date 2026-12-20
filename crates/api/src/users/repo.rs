use serde::Serialize;
use sqlx::{FromRow, MySql, Row, Transaction, mysql::MySqlRow};

use crate::{error::AppError, tables::sql};

type Tx<'a> = Transaction<'a, MySql>;

#[derive(Clone, PartialEq, Serialize)]
pub(super) struct User {
    pub id: i32,
    pub email: String,
    pub name: String,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub department_id: Option<i32>,
    pub active: bool,
}

impl FromRow<'_, MySqlRow> for User {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            email: row.try_get("email")?,
            name: row.try_get("name")?,
            last_name: row.try_get("last_name")?,
            phone: row.try_get("phone")?,
            kind: row.try_get("kind")?,
            department_id: row.try_get("department_id")?,
            active: row.try_get("active")?,
        })
    }
}

impl User {
    pub async fn lock(tx: &mut Tx<'_>, id: i32) -> Result<Self, AppError> {
        sqlx::query_as(
            &sql("SELECT id, email, name, last_name, phone, CAST(type AS CHAR) AS kind, department_id, active
             FROM {prefix}app_user WHERE id = ? FOR UPDATE"),
        )
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?
        .ok_or(AppError::NotFound("User"))
    }
}

pub(super) struct Manager {
    pub id: i32,
    pub email: String,
    /// Administrators operate across departments.
    pub department: Option<i32>,
}

impl Manager {
    pub async fn lock(tx: &mut Tx<'_>, id: i32) -> Result<Self, AppError> {
        let row: Option<(String, String, Option<i32>, bool)> = sqlx::query_as(&sql(
            "SELECT email, CAST(type AS CHAR), department_id, is_department_head FROM {prefix}app_user
             WHERE id = ? AND active = 1 AND type IN ('employee', 'admin') FOR UPDATE",
        ))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?;
        match row {
            Some((email, kind, _, _)) if kind == "admin" => Ok(Self {
                id,
                email,
                department: None,
            }),
            Some((email, _, Some(department), true)) => Ok(Self {
                id,
                email,
                department: Some(department),
            }),
            Some(_) => Err(AppError::Forbidden),
            None => Err(AppError::Unauthenticated),
        }
    }

    pub fn check_target(&self, user: &User) -> Result<(), AppError> {
        if self.department.is_some()
            && (self.department != user.department_id || user.kind != "employee")
        {
            return Err(AppError::Forbidden);
        }
        Ok(())
    }

    pub fn check_role(&self, role: &Role) -> Result<(), AppError> {
        if self.department.is_some() && self.department != role.department_id {
            return Err(AppError::Forbidden);
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(super) struct Role {
    id: i32,
    name: String,
    pub department_id: Option<i32>,
}

impl FromRow<'_, MySqlRow> for Role {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            department_id: row.try_get("department_id")?,
        })
    }
}

impl Role {
    pub async fn lock(tx: &mut Tx<'_>, id: i32) -> Result<Self, AppError> {
        sqlx::query_as(&sql(
            "SELECT id, name, department_id FROM {prefix}role WHERE id = ? FOR UPDATE",
        ))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?
        .ok_or(AppError::NotFound("Role"))
    }
}

/// A row of the user list: the user and the collaborator services of the
/// account, which the screen needs to group users into tabs.
#[derive(Serialize)]
pub(super) struct ListedUser {
    #[serde(flatten)]
    user: User,
    services: Vec<&'static str>,
}

impl FromRow<'_, MySqlRow> for ListedUser {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        let services = [
            ("driver", row.try_get::<bool, _>("is_driver")?),
            ("pickup_point", row.try_get::<bool, _>("is_pickup_point")?),
            ("seller", row.try_get::<bool, _>("is_seller")?),
        ]
        .into_iter()
        .filter_map(|(service, held)| held.then_some(service))
        .collect();
        Ok(Self {
            user: User::from_row(row)?,
            services,
        })
    }
}

/// The services come from the same sources as `credentials::account_services`
/// (`GET /auth/me`). A customer who was admitted to a service, or has an
/// agreement in force, belongs to the collaborators group even though its
/// account type stays `customer`; a pending application does not count.
pub(super) async fn list_users(
    tx: &mut Tx<'_>,
    auth_only: bool,
    department: Option<i32>,
    filters: &super::UserFilters,
) -> Result<Vec<ListedUser>, AppError> {
    let kind = filters.kind.map(super::UserType::as_str);
    let group = filters.group.map(super::UserGroup::as_str);
    // The split auth service cannot read business tables: there it uses the
    // access it projects from them, as `GET /auth/me` does.
    let (services, join) = if auth_only {
        (
            "COALESCE(a.driver, 0) AS is_driver, COALESCE(a.pickup_point, 0) AS is_pickup_point,
                  COALESCE(a.seller, 0) AS is_seller",
            "LEFT JOIN {prefix}auth_customer_access a ON a.user_id = u.id",
        )
    } else {
        (
            "EXISTS(SELECT 1 FROM {prefix}v_collaborator c
                         WHERE c.user_id = u.id AND c.active = 1 AND c.is_driver <> 0) AS is_driver,
                  EXISTS(SELECT 1 FROM {prefix}v_collaborator c
                         WHERE c.user_id = u.id AND c.active = 1 AND c.is_pickup_point <> 0)
                    OR EXISTS(SELECT 1 FROM {prefix}pickup_point p
                              WHERE p.user_id = u.id AND p.active = 1) AS is_pickup_point,
                  EXISTS(SELECT 1 FROM {prefix}v_collaborator c
                         WHERE c.user_id = u.id AND c.active = 1 AND c.is_seller <> 0) AS is_seller",
            "",
        )
    };
    sqlx::query_as(&sql(&format!(
        "SELECT * FROM (
           SELECT u.id, u.email, u.name, u.last_name, u.phone, CAST(u.type AS CHAR) AS kind,
                  u.department_id, u.active,
                  {services}
           FROM {{prefix}}app_user u {join}
           WHERE (? IS NULL OR (u.department_id = ? AND u.type = 'employee'))
             AND (? IS NULL OR u.type = ?) AND (? IS NULL OR u.department_id = ?)
             AND (? IS NULL OR u.active = ?)
         ) listed
         WHERE ? IS NULL
            OR (? = 'system' AND kind IN ('admin', 'employee', 'service'))
            OR (? = 'collaborators' AND (kind = 'collaborator'
                OR (kind = 'customer' AND (is_driver OR is_pickup_point OR is_seller))))
            OR (? = 'customers' AND kind = 'customer'
                AND NOT (is_driver OR is_pickup_point OR is_seller))
         ORDER BY id"
    )))
    .bind(department)
    .bind(department)
    .bind(kind)
    .bind(kind)
    .bind(filters.department_id)
    .bind(filters.department_id)
    .bind(filters.active)
    .bind(filters.active)
    .bind(group)
    .bind(group)
    .bind(group)
    .bind(group)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_error)
}

pub(super) async fn list_roles(
    tx: &mut Tx<'_>,
    department: Option<i32>,
) -> Result<Vec<Role>, AppError> {
    sqlx::query_as(&sql("SELECT id, name, department_id FROM {prefix}role WHERE (? IS NULL OR department_id = ?) ORDER BY id"))
        .bind(department)
        .bind(department)
        .fetch_all(&mut **tx)
        .await
        .map_err(db_error)
}

#[derive(Serialize)]
pub(super) struct Department {
    id: i32,
    name: String,
}

impl FromRow<'_, MySqlRow> for Department {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
        })
    }
}

pub(super) async fn list_departments(
    tx: &mut Tx<'_>,
    department: Option<i32>,
) -> Result<Vec<Department>, AppError> {
    sqlx::query_as(&sql(
        "SELECT id, name FROM {prefix}department WHERE (? IS NULL OR id = ?) ORDER BY name",
    ))
    .bind(department)
    .bind(department)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_error)
}

pub(super) async fn check_department(
    tx: &mut Tx<'_>,
    department: Option<i32>,
) -> Result<(), AppError> {
    if let Some(department) = department {
        let exists: bool = sqlx::query_scalar(&sql(
            "SELECT EXISTS(SELECT 1 FROM {prefix}department WHERE id = ?)",
        ))
        .bind(department)
        .fetch_one(&mut **tx)
        .await
        .map_err(db_error)?;
        if !exists {
            return Err(AppError::Unprocessable {
                code: "UNKNOWN_DEPARTMENT",
                message: "Department does not exist".into(),
            });
        }
    }
    Ok(())
}

pub(super) async fn insert_user(tx: &mut Tx<'_>, user: &User, hash: &str) -> Result<i32, AppError> {
    let result = sqlx::query(&sql("INSERT INTO {prefix}app_user
         (email, password_hash, name, last_name, phone, type, department_id, is_department_head,
          active, failed_attempts, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, 0, 1, 0, UTC_TIMESTAMP(), UTC_TIMESTAMP())"))
    .bind(&user.email)
    .bind(hash)
    .bind(&user.name)
    .bind(&user.last_name)
    .bind(&user.phone)
    .bind(&user.kind)
    .bind(user.department_id)
    .execute(&mut **tx)
    .await
    .map_err(user_write_error)?;

    i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted user ID".into()))
}

pub(super) async fn update_user(tx: &mut Tx<'_>, user: &User) -> Result<(), AppError> {
    sqlx::query(
        &sql("UPDATE {prefix}app_user SET email = ?, name = ?, last_name = ?, phone = ?, department_id = ?,
            active = ?, updated_at = UTC_TIMESTAMP() WHERE id = ?"),
    )
    .bind(&user.email)
    .bind(&user.name)
    .bind(&user.last_name)
    .bind(&user.phone)
    .bind(user.department_id)
    .bind(user.active)
    .bind(user.id)
    .execute(&mut **tx)
    .await
    .map_err(user_write_error)?;
    Ok(())
}

pub(super) async fn check_department_transfer(
    tx: &mut Tx<'_>,
    user: &User,
) -> Result<(), AppError> {
    let head: bool = sqlx::query_scalar(&sql(
        "SELECT is_department_head FROM {prefix}app_user WHERE id = ?",
    ))
    .bind(user.id)
    .fetch_one(&mut **tx)
    .await
    .map_err(db_error)?;
    if head {
        return Err(AppError::Conflict {
            code: "DEPARTMENT_HEAD_TRANSFER",
            message: "Remove the department head designation before transferring the user",
        });
    }
    let conflict: bool = sqlx::query_scalar(
        &sql("SELECT EXISTS(SELECT 1 FROM {prefix}user_role AS ur JOIN {prefix}role AS r ON r.id = ur.role_id
         WHERE ur.user_id = ? AND r.department_id IS NOT NULL AND NOT (r.department_id <=> ?))"),
    )
    .bind(user.id)
    .bind(user.department_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(db_error)?;
    if conflict {
        return Err(AppError::Conflict {
            code: "DEPARTMENT_ROLES_ASSIGNED",
            message: "Revoke incompatible department roles before transferring the user",
        });
    }
    Ok(())
}

pub(super) async fn role_ids(tx: &mut Tx<'_>, id: i32) -> Result<Vec<i32>, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT role_id FROM {prefix}user_role WHERE user_id = ? ORDER BY role_id",
    ))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_error)
}

pub(super) async fn role_grant(
    tx: &mut Tx<'_>,
    id: i32,
    role_id: i32,
) -> Result<Option<i32>, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT assigned_by FROM {prefix}user_role WHERE user_id = ? AND role_id = ? FOR UPDATE",
    ))
    .bind(id)
    .bind(role_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_error)
}

pub(super) async fn assign_role(
    tx: &mut Tx<'_>,
    actor: i32,
    id: i32,
    role_id: i32,
) -> Result<(), AppError> {
    sqlx::query(&sql("INSERT INTO {prefix}user_role (user_id, role_id, assigned_by, assigned_at) VALUES (?, ?, ?, UTC_TIMESTAMP())"))
        .bind(id)
        .bind(role_id)
        .bind(actor)
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    Ok(())
}

pub(super) async fn revoke_role(tx: &mut Tx<'_>, id: i32, role_id: i32) -> Result<(), AppError> {
    sqlx::query(&sql(
        "DELETE FROM {prefix}user_role WHERE user_id = ? AND role_id = ?",
    ))
    .bind(id)
    .bind(role_id)
    .execute(&mut **tx)
    .await
    .map_err(db_error)?;
    Ok(())
}

pub(super) fn db_error(_: sqlx::Error) -> AppError {
    AppError::Internal("User management database operation failed".into())
}

fn user_write_error(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        return AppError::Conflict {
            code: "EMAIL_ALREADY_REGISTERED",
            message: "Email is already registered",
        };
    }
    db_error(error)
}
