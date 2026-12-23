//! What an employee may do in each folder, Google Drive style (#427).
//!
//! Every employee has a private drive: a top-level folder with
//! `drive_owner_id` set to them, where they can do everything and nobody else,
//! the administrator included, sees anything they did not share. The rest are
//! shared drives (departments and the company), where the administrator can
//! do everything. In both, a grant on a folder also applies to everything
//! inside it, and a folder in the trash hides everything inside it.

use std::collections::HashMap;

use super::{Grant, Tx, database_error};
use crate::{error::AppError, tables::sql};

/// Days an item stays in the trash before it is gone for good.
pub(super) const TRASH_DAYS: i64 = 7;

pub(super) struct FolderInfo {
    pub(super) parent: Option<i32>,
    pub(super) name: String,
    pub(super) owner: i32,
    pub(super) department: Option<i32>,
    /// Set in a private drive, to the employee who owns it.
    pub(super) drive_owner: Option<i32>,
    pub(super) trashed: bool,
}

pub(super) struct Access {
    pub(super) user: i32,
    pub(super) folders: HashMap<i32, FolderInfo>,
    pub(super) admin: bool,
    levels: HashMap<i32, Grant>,
}

impl Access {
    pub(super) fn level(&self, folder: i32) -> Option<Grant> {
        self.levels.get(&folder).copied()
    }

    pub(super) fn require_change(&self, folder: i32) -> Result<Grant, AppError> {
        let level = self.level(folder).ok_or(AppError::NotFound("Folder"))?;
        let info = self
            .folders
            .get(&folder)
            .ok_or(AppError::NotFound("Folder"))?;
        if level.can_change(self.user, info.owner) {
            Ok(level)
        } else {
            Err(AppError::Forbidden)
        }
    }

    pub(super) fn contains(&self, ancestor: i32, mut folder: i32) -> bool {
        for _ in 0..=self.folders.len() {
            if ancestor == folder {
                return true;
            }
            let Some(parent) = self.folders.get(&folder).and_then(|item| item.parent) else {
                return false;
            };
            folder = parent;
        }
        false
    }

    /// The top-level folder of the folder's drive.
    pub(super) fn root(&self, mut folder: i32) -> i32 {
        let mut steps = 0;
        while let Some(parent) = self.folders.get(&folder).and_then(|info| info.parent) {
            folder = parent;
            steps += 1;
            if steps > self.folders.len() {
                break;
            }
        }
        folder
    }
}

type FolderRow = (
    i32,
    Option<i32>,
    String,
    i32,
    Option<i32>,
    Option<i32>,
    bool,
);

/// Loads every folder and works out the caller's level in each one.
pub(super) async fn load(tx: &mut Tx<'_>, user: i32) -> Result<Access, AppError> {
    load_folders(tx, user, false).await
}

/// The current folder tree, held stable for a subtree move or deletion. A
/// locking read does not use a previous snapshot taken while resolving an FTP path.
pub(super) async fn load_locked(tx: &mut Tx<'_>, user: i32) -> Result<Access, AppError> {
    load_folders(tx, user, true).await
}

async fn load_folders(tx: &mut Tx<'_>, user: i32, lock: bool) -> Result<Access, AppError> {
    let lock = if lock { " ORDER BY id FOR UPDATE" } else { "" };
    let rows: Vec<FolderRow> = sqlx::query_as(&sql(&format!(
        "SELECT id, parent_folder_id, name, owner_id, department_id, drive_owner_id, trashed_at IS NOT NULL
         FROM {{prefix}}folder{lock}"
    )))
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let (admin, department): (bool, Option<i32>) = sqlx::query_as(&sql(
        "SELECT type = 'admin', department_id FROM {prefix}app_user WHERE id = ? AND active = 1",
    ))
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::Unauthenticated)?;
    let folders: HashMap<i32, FolderInfo> = rows
        .into_iter()
        .map(
            |(id, parent, name, owner, department, drive_owner, trashed)| {
                (
                    id,
                    FolderInfo {
                        parent,
                        name,
                        owner,
                        department,
                        drive_owner,
                        trashed,
                    },
                )
            },
        )
        .collect();

    // Grants made on each folder itself, before inheritance.
    let mut direct: HashMap<i32, i32> = HashMap::new();
    let mut raise = |folder: i32, level: i32| {
        let entry = direct.entry(folder).or_insert(0);
        *entry = (*entry).max(level);
    };
    // A role scoped to a department only counts for an employee of it, and a
    // role grant never opens a folder of another department.
    let roles: Vec<(i32, i32)> = sqlx::query_as(&sql(
        "SELECT fp.folder_id, MAX(CASE fp.access_level WHEN 'owner' THEN 3 WHEN 'edit' THEN 2 ELSE 1 END)
         FROM {prefix}folder_permission fp
         JOIN {prefix}user_role ur ON ur.role_id = fp.role_id AND ur.user_id = ?
         JOIN {prefix}role r ON r.id = fp.role_id
         WHERE r.department_id IS NULL OR r.department_id <=> ?
         GROUP BY fp.folder_id",
    ))
    .bind(user)
    .bind(department)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    for (folder, level) in roles {
        let foreign = folders
            .get(&folder)
            .and_then(|info| info.department)
            .is_some_and(|folder_department| Some(folder_department) != department);
        if !foreign {
            raise(folder, level);
        }
    }
    let grants: Vec<(i32, i32)> = sqlx::query_as(&sql(
        "SELECT folder_id, MAX(CASE access_level WHEN 'owner' THEN 3 WHEN 'edit' THEN 2 ELSE 1 END)
         FROM {prefix}folder_grant
         WHERE scope = 'company' OR (scope = 'user' AND user_id = ?)
           OR (scope = 'department' AND department_id <=> ?)
         GROUP BY folder_id",
    ))
    .bind(user)
    .bind(department)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    for (folder, level) in grants {
        raise(folder, level);
    }
    // Whoever may issue billing documents reads the shared folders `billing`
    // fills, with the same department rules as `EmployeeAccess::allows`.
    let billing: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}user_role ur JOIN {prefix}role r ON r.id = ur.role_id
           JOIN {prefix}role_permission rp ON rp.role_id = r.id
           JOIN {prefix}permission p ON p.id = rp.permission_id
           WHERE ur.user_id = ? AND p.code = 'billing.issue'
             AND (r.department_id IS NULL OR r.department_id <=> ?)
             AND (p.department_id IS NULL OR p.department_id <=> ?))",
    ))
    .bind(user)
    .bind(department)
    .bind(department)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if billing {
        for (&id, info) in &folders {
            if info.parent.is_none()
                && info.department.is_none()
                && info.drive_owner.is_none()
                && matches!(info.name.as_str(), "Delivery notes" | "Invoices")
            {
                raise(id, 1);
            }
        }
    }

    let mut levels = HashMap::new();
    for &id in folders.keys() {
        let mut level = 0;
        let mut current = Some(id);
        let mut steps = 0;
        let mut hidden = false;
        let mut drive_owner = None;
        while let Some(folder) = current {
            let Some(info) = folders.get(&folder) else {
                break;
            };
            hidden |= info.trashed;
            level = level.max(direct.get(&folder).copied().unwrap_or(0));
            drive_owner = info.drive_owner.or(drive_owner);
            current = info.parent;
            steps += 1;
            if steps > folders.len() {
                break;
            }
        }
        if hidden {
            continue;
        }
        let level = if domain::documents::controls_drive(user, admin, drive_owner) {
            Some(Grant::Owner)
        } else {
            Grant::from_rank(level)
        };
        if let Some(level) = level {
            levels.insert(id, level);
        }
    }
    Ok(Access {
        user,
        folders,
        admin,
        levels,
    })
}

/// The caller's private drive, created the first time they need it. It is
/// named after their email, which is unique, because top-level folder names
/// must be.
pub(super) async fn ensure_drive(tx: &mut Tx<'_>, user: i32) -> Result<i32, AppError> {
    let email: String = sqlx::query_scalar(&sql(
        "SELECT email FROM {prefix}app_user WHERE id = ? AND active = 1 FOR UPDATE",
    ))
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::Unauthenticated)?;
    let existing: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}folder WHERE parent_folder_id IS NULL AND drive_owner_id = ?
         ORDER BY id LIMIT 1",
    ))
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}folder (name, parent_folder_id, department_id, owner_id, drive_owner_id, created_at)
         VALUES (?, NULL, NULL, ?, ?, UTC_TIMESTAMP())",
    ))
    .bind(&email)
    .bind(user)
    .bind(user)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted ID".into()))
}

/// Gives the private drive of an employee who leaves to the head of their
/// department, as a folder named after them inside the head's drive (#427).
/// Without an active head the drive stays where it is.
pub(crate) async fn hand_over_drive(
    tx: &mut Tx<'_>,
    actor: i32,
    user: i32,
) -> Result<(), AppError> {
    let root: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}folder WHERE parent_folder_id IS NULL AND drive_owner_id = ?
         ORDER BY id LIMIT 1 FOR UPDATE",
    ))
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    let Some(root) = root else {
        return Ok(());
    };
    let head: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT h.id FROM {prefix}app_user u JOIN {prefix}app_user h
           ON h.department_id = u.department_id AND h.is_department_head = 1 AND h.active = 1
           AND h.id <> u.id
         WHERE u.id = ? ORDER BY h.id LIMIT 1",
    ))
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    let Some(head) = head else {
        return Ok(());
    };
    let head_root = ensure_drive(tx, head).await?;
    let (name, email): (String, String) = sqlx::query_as(&sql(
        "SELECT CONCAT_WS(' ', name, last_name), email FROM {prefix}app_user WHERE id = ?",
    ))
    .bind(user)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    let taken: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}folder WHERE parent_folder_id = ? AND name = ?)",
    ))
    .bind(head_root)
    .bind(&name)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    let name = if taken {
        format!("{name} ({email})")
    } else {
        name
    };
    sqlx::query(&sql(
        "UPDATE {prefix}folder SET parent_folder_id = ?, name = ? WHERE id = ?",
    ))
    .bind(head_root)
    .bind(&name)
    .bind(root)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    sqlx::query(&sql(
        "UPDATE {prefix}folder SET drive_owner_id = ? WHERE drive_owner_id = ?",
    ))
    .bind(head)
    .bind(user)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    crate::audit::record(
        tx,
        actor,
        "update",
        "folder",
        root,
        Some(serde_json::json!({"drive_owner_id": user, "parent_id": null})),
        Some(serde_json::json!({"drive_owner_id": head, "parent_id": head_root, "name": name})),
    )
    .await
}
