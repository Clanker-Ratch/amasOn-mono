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
