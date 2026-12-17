//! Effective permissions for employee profiles and access tokens.

use domain::{jwt::AccessGrant, tables::sql};
use sqlx::MySqlPool;

/// Returns the current department and permission codes for an active employee.
/// Administrators pass all permission checks. Other employees receive global
/// grants and grants scoped to their department.
pub async fn employee_grant(
    database: &MySqlPool,
    user_id: i32,
) -> Result<Option<AccessGrant>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (Option<i32>, Option<String>)>(&sql(
        "SELECT DISTINCT employee.department_id, p.code
         FROM {prefix}app_user AS employee
         LEFT JOIN {prefix}permission AS p
           ON employee.type = 'admin' OR (
                (p.department_id IS NULL OR p.department_id = employee.department_id)
                AND EXISTS (
                    SELECT 1 FROM {prefix}user_role AS ur
                    JOIN {prefix}role AS r ON r.id = ur.role_id
                    JOIN {prefix}role_permission AS rp ON rp.role_id = r.id
                    WHERE ur.user_id = employee.id AND rp.permission_id = p.id
                        AND (r.department_id IS NULL OR r.department_id = employee.department_id)
                )
           )
         WHERE employee.id = ? AND employee.active = 1 AND employee.type IN ('employee', 'admin')
         ORDER BY p.code",
    ))
    .bind(user_id)
    .fetch_all(database)
    .await?;

    let Some(&(department_id, _)) = rows.first() else {
        return Ok(None);
    };
    Ok(Some(AccessGrant {
        department_id,
        permissions: rows.into_iter().filter_map(|(_, code)| code).collect(),
    }))
}

pub struct Profile {
    pub id: i32,
    pub email: String,
    pub name: String,
    pub department: Option<String>,
    pub is_department_head: bool,
    pub kind: String,
}

pub async fn profile(database: &MySqlPool, user_id: i32) -> Result<Option<Profile>, sqlx::Error> {
    let profile = sqlx::query_as::<_, (i32, String, String, Option<String>, bool, String)>(&sql(
        "SELECT u.id, u.email, u.name, d.name AS department, u.is_department_head, CAST(u.type AS CHAR) AS kind
         FROM {prefix}app_user AS u
         LEFT JOIN {prefix}department AS d ON d.id = u.department_id
         WHERE u.id = ? AND u.active = 1 AND u.type IN ('employee', 'admin', 'customer', 'collaborator')",
    ))
    .bind(user_id)
    .fetch_optional(database)
    .await?;
    Ok(profile.map(
        |(id, email, name, department, is_department_head, kind)| Profile {
            id,
            email,
            name,
            department,
            is_department_head,
            kind,
        },
    ))
}
