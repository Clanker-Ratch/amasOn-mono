//! The documents as a file tree for the FTPS server (#548). Every operation
//! goes through the same folders, grants, trash and audit log as the
//! documents API, so a file uploaded by FTP is in the web and the other way
//! round, and FTP never lets anyone do more than the web.
//!
//! The tree starts with the top-level folders the user can reach: their own
//! drive (named after their email), the shared drives and other people's
//! drives they were given something in. A folder the user cannot open but
//! that leads to one they can is shown with only that way down. Files shared
//! on their own are in a read-only `Shared with me` folder. Two files with the
//! same name in a folder are told apart by their id (`report.pdf~42`).

use std::collections::HashMap;

use axum::body::Bytes;
use files_service::{DocumentStorage, MAX_FILE_BYTES, Storage};
use serde_json::json;
use sqlx::MySqlPool;
use uuid::Uuid;

use super::{
    DOCUMENT_COLUMNS, DocumentRow, Tx, access, database_error, document, insert_document,
    lock_folder, permissions::DOCUMENT_VISIBLE, trash,
};
use crate::{audit, error::AppError, tables::sql};

/// The folder of files shared on their own, at the top of the tree.
pub const SHARED_WITH_ME: &str = "Shared with me";

/// What the client is told when an operation fails.
#[derive(Debug, PartialEq, Eq)]
pub enum TreeError {
    /// The path does not exist for this user: they see no difference between
    /// a missing file and one they may not see, as in the web (404).
    NotFound,
    /// The path exists but the user's level does not allow the operation. It
    /// is already in the audit log as `denied`.
    Denied,
    /// A name that cannot be stored, a file too large, or a name already taken.
    Invalid(&'static str),
    Internal(String),
}

impl From<AppError> for TreeError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::NotFound(_) => Self::NotFound,
            AppError::Forbidden => Self::Denied,
            AppError::Conflict { .. } => Self::Invalid("the name is already taken"),
            AppError::InvalidRequest(_) => Self::Invalid("invalid name"),
            other => Self::Internal(format!("{other:?}")),
        }
    }
}

type Result<T> = std::result::Result<T, TreeError>;

/// One entry of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File { size: u64, modified: i64 },
}

/// Where a path leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Node {
    Root,
    SharedWithMe,
    Folder(i32),
    Document { id: i32, folder: i32 },
}

/// A document as the tree shows it.
struct FileRow {
    id: i32,
    folder: i32,
    name: String,
    size: i64,
    modified: i64,
    key: String,
}

const FILE_COLUMNS: &str = "d.id, d.folder_id, d.name, d.size_bytes,
    UNIX_TIMESTAMP(COALESCE(d.updated_at, d.created_at)), d.file_path";
type FileTuple = (i32, i32, String, i64, i64, String);

fn file_row((id, folder, name, size, modified, key): FileTuple) -> FileRow {
    FileRow {
        id,
        folder,
        name,
        size,
        modified,
        key,
    }
}

/// The documents of one employee, for one FTP session.
#[derive(Clone)]
pub struct DocumentTree {
    database: MySqlPool,
    storage: Storage,
    user: i32,
}

impl std::fmt::Debug for DocumentTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentTree")
            .field("user", &self.user)
            .finish()
    }
}

/// Splits a client path into names, resolving `.` and `..` without ever
/// leaving the root.
fn components(path: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name.to_owned()),
        }
    }
    parts
}

/// A file or folder name as the web accepts it.
fn valid_name(name: &str, max: usize) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed == name
        && name.chars().count() <= max
        && !name.chars().any(char::is_control)
        && !name.contains(['/', '\\'])
        && name != SHARED_WITH_ME
}

/// The names of the files of one folder, unique among them and its folders.
fn file_names<'a>(files: &'a [FileRow], folders: &[String]) -> Vec<(String, &'a FileRow)> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for file in files {
        *seen.entry(file.name.as_str()).or_default() += 1;
    }
    files
        .iter()
        .map(|file| {
            let taken = seen[file.name.as_str()] > 1 || folders.contains(&file.name);
            let name = if taken {
                format!("{}~{}", file.name, file.id)
            } else {
                file.name.clone()
            };
            (name, file)
        })
        .collect()
}

/// A media type from the extension, for the web's file list. The web always
/// downloads files as bytes, so an unknown one is only a label.
fn media_type(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("txt") => "text/plain",
        Some("csv") => "text/csv",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("odt") => "application/vnd.oasis.opendocument.text",
        Some("ods") => "application/vnd.oasis.opendocument.spreadsheet",
        _ => "application/octet-stream",
    }
}

impl DocumentTree {
    pub fn new(database: MySqlPool, storage: Storage, user: i32) -> Self {
        Self {
            database,
            storage,
            user,
        }
    }

    async fn begin(&self) -> Result<Tx<'static>> {
        self.database
            .begin()
            .await
            .map_err(|error| TreeError::Internal(error.to_string()))
    }

    /// A refused operation: in the audit log as `denied`, with what was tried.
    async fn deny(&self, operation: &str, path: &str) -> TreeError {
        let detail = json!({"channel": "ftp", "operation": operation, "path": path});
        if let Err(error) =
            audit::record_unnumbered(&self.database, self.user, "denied", "document", detail).await
        {
            eprintln!("refused FTP operation not audited: {error:?}");
        }
        TreeError::Denied
    }

    /// Folders the user can open, and those that only lead to one.
    fn reachable(&self, access: &access::Access) -> HashMap<i32, bool> {
        let mut reachable = HashMap::new();
        for &id in access.folders.keys() {
            if access.level(id) == 0 {
                continue;
            }
            reachable.insert(id, true);
            let mut current = access.folders.get(&id).and_then(|info| info.parent);
            let mut steps = 0;
            while let Some(parent) = current {
                reachable.entry(parent).or_insert(false);
                current = access.folders.get(&parent).and_then(|info| info.parent);
                steps += 1;
                if steps > access.folders.len() {
                    break;
                }
            }
        }
        reachable
    }

    /// The child folders of `parent` (`None` for the root) the user reaches.
    fn child_folders(
        &self,
        access: &access::Access,
        reachable: &HashMap<i32, bool>,
        parent: Option<i32>,
    ) -> Vec<(String, i32)> {
        let mut children: Vec<(String, i32)> = access
            .folders
            .iter()
            .filter(|(id, info)| info.parent == parent && reachable.contains_key(id))
            .map(|(&id, info)| (info.name.clone(), id))
            .collect();
        children.sort();
        children
    }

    /// The files of a folder the user can open.
    async fn files(&self, tx: &mut Tx<'_>, folder: i32) -> Result<Vec<FileRow>> {
        let rows: Vec<FileTuple> = sqlx::query_as(&sql(&format!(
            "SELECT {FILE_COLUMNS} FROM {{prefix}}document d
             WHERE d.folder_id = ? AND d.active = 1 AND d.trashed_at IS NULL AND {DOCUMENT_VISIBLE}
             ORDER BY d.name, d.id"
        )))
        .bind(folder)
        .bind(self.user)
        .fetch_all(&mut **tx)
        .await
        .map_err(|error| TreeError::Internal(error.to_string()))?;
        Ok(rows.into_iter().map(file_row).collect())
    }

    /// Files shared with the user on their own, whose folder they cannot open.
    async fn shared_files(&self, tx: &mut Tx<'_>, access: &access::Access) -> Result<Vec<FileRow>> {
        let rows: Vec<FileTuple> = sqlx::query_as(&sql(&format!(
            "SELECT {FILE_COLUMNS} FROM {{prefix}}document d
             JOIN {{prefix}}app_user u ON u.id = ?
             WHERE d.active = 1 AND d.trashed_at IS NULL AND ({})
             ORDER BY d.name, d.id",
            trash::SHARED_DIRECTLY
        )))
        .bind(self.user)
        .fetch_all(&mut **tx)
        .await
        .map_err(|error| TreeError::Internal(error.to_string()))?;
        Ok(rows
            .into_iter()
            .map(file_row)
            .filter(|file| access.level(file.folder) == 0 && !trash::hidden(access, file.folder))
            .collect())
    }

    /// Follows a path from the root, as far as the user can see.
    async fn resolve(&self, tx: &mut Tx<'_>, access: &access::Access, path: &str) -> Result<Node> {
        let reachable = self.reachable(access);
        let mut node = Node::Root;
        for name in components(path) {
            node = match node {
                Node::Root if name == SHARED_WITH_ME => Node::SharedWithMe,
                Node::Root => self
                    .child_folders(access, &reachable, None)
                    .into_iter()
                    .find(|(child, _)| *child == name)
                    .map(|(_, id)| Node::Folder(id))
                    .ok_or(TreeError::NotFound)?,
                Node::Folder(folder) => {
                    let folders = self.child_folders(access, &reachable, Some(folder));
                    if let Some((_, id)) = folders.iter().find(|(child, _)| *child == name) {
                        Node::Folder(*id)
                    } else if access.level(folder) > 0 {
                        let names: Vec<String> = folders.into_iter().map(|(n, _)| n).collect();
                        let files = self.files(tx, folder).await?;
                        file_names(&files, &names)
                            .into_iter()
                            .find(|(file, _)| *file == name)
                            .map(|(_, file)| Node::Document {
                                id: file.id,
                                folder,
                            })
                            .ok_or(TreeError::NotFound)?
                    } else {
                        return Err(TreeError::NotFound);
                    }
                }
                Node::SharedWithMe => {
                    let files = self.shared_files(tx, access).await?;
                    file_names(&files, &[])
                        .into_iter()
                        .find(|(file, _)| *file == name)
                        .map(|(_, file)| Node::Document {
                            id: file.id,
                            folder: file.folder,
                        })
                        .ok_or(TreeError::NotFound)?
                }
                Node::Document { .. } => return Err(TreeError::NotFound),
            };
        }
        Ok(node)
    }

    /// Splits a path into the folder it ends in and the new name.
    async fn parent_and_name(
        &self,
        tx: &mut Tx<'_>,
        access: &access::Access,
        path: &str,
    ) -> Result<(Node, String)> {
        let mut parts = components(path);
        let name = parts.pop().ok_or(TreeError::Invalid("invalid name"))?;
        let parent = self.resolve(tx, access, &parts.join("/")).await?;
        Ok((parent, name))
    }

    /// Whether the user may rename or delete an item with this owner in this
    /// folder: the owner of the folder's drive, the administrator in a shared
    /// drive, or whoever can edit the folder and owns the item (#550).
    fn may_change(&self, access: &access::Access, folder: i32, owner: Option<i32>) -> bool {
        let level = access.level(folder);
        if level >= access::OWNER {
            return true;
        }
        level >= access::EDIT && owner == Some(self.user)
    }

    async fn load(&self) -> Result<(Tx<'static>, access::Access)> {
        let mut tx = self.begin().await?;
        access::ensure_drive(&mut tx, self.user).await?;
        let access = access::load(&mut tx, self.user).await?;
        Ok((tx, access))
    }

    async fn commit(tx: Tx<'_>) -> Result<()> {
        tx.commit()
            .await
            .map_err(|error| TreeError::Internal(error.to_string()))
    }

    /// Whether the path is a folder (or the root) the user may list.
    pub async fn is_folder(&self, path: &str) -> Result<bool> {
        let (mut tx, access) = self.load().await?;
        let node = self.resolve(&mut tx, &access, path).await?;
        Self::commit(tx).await?;
        Ok(!matches!(node, Node::Document { .. }))
    }

    /// The size and change time of a file, or `None` for a folder.
    pub async fn stat(&self, path: &str) -> Result<Option<(u64, i64)>> {
        let (mut tx, access) = self.load().await?;
        let node = self.resolve(&mut tx, &access, path).await?;
        let stat = match node {
            Node::Document { id, .. } => {
                let row: FileTuple = sqlx::query_as(&sql(&format!(
                    "SELECT {FILE_COLUMNS} FROM {{prefix}}document d WHERE d.id = ?"
                )))
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|error| TreeError::Internal(error.to_string()))?;
                let file = file_row(row);
                Some((u64::try_from(file.size).unwrap_or(0), file.modified))
            }
            _ => None,
        };
        Self::commit(tx).await?;
        Ok(stat)
    }

    /// The entries of a folder, written to the audit log as a `read`.
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let (mut tx, access) = self.load().await?;
        let node = self.resolve(&mut tx, &access, path).await?;
        let reachable = self.reachable(&access);
        let mut entries = Vec::new();
        let (folder, files) = match node {
            Node::Root => {
                for (name, _) in self.child_folders(&access, &reachable, None) {
                    entries.push(Entry {
                        name,
                        kind: Kind::Folder,
                    });
                }
                entries.push(Entry {
                    name: SHARED_WITH_ME.to_owned(),
                    kind: Kind::Folder,
                });
                (None, Vec::new())
            }
            Node::SharedWithMe => (None, self.shared_files(&mut tx, &access).await?),
            Node::Folder(folder) => {
                let folders = self.child_folders(&access, &reachable, Some(folder));
                for (name, _) in &folders {
                    entries.push(Entry {
                        name: name.clone(),
                        kind: Kind::Folder,
                    });
                }
                let files = if access.level(folder) > 0 {
                    self.files(&mut tx, folder).await?
                } else {
                    Vec::new()
                };
                (Some(folder), files)
            }
            Node::Document { .. } => return Err(TreeError::NotFound),
        };
        let folder_names: Vec<String> = entries.iter().map(|entry| entry.name.clone()).collect();
        for (name, file) in file_names(&files, &folder_names) {
            entries.push(Entry {
                name,
                kind: Kind::File {
                    size: u64::try_from(file.size).unwrap_or(0),
                    modified: file.modified,
                },
            });
        }
        let detail = json!({"channel": "ftp", "operation": "list", "path": path});
        match folder {
            Some(folder) => {
                audit::record(
                    &mut tx,
                    self.user,
                    "read",
                    "folder",
                    folder,
                    None,
                    Some(detail),
                )
                .await?
            }
            None => {
                audit::record_unnumbered(&self.database, self.user, "read", "folder", detail)
                    .await?
            }
        }
        Self::commit(tx).await?;
        Ok(entries)
    }

    /// The bytes of a file, written to the audit log as a `download`.
    pub async fn read(&self, path: &str) -> Result<Vec<u8>> {
        let (mut tx, access) = self.load().await?;
        let Node::Document { id, .. } = self.resolve(&mut tx, &access, path).await? else {
            return Err(TreeError::NotFound);
        };
        let row: FileTuple = sqlx::query_as(&sql(&format!(
            "SELECT {FILE_COLUMNS} FROM {{prefix}}document d WHERE d.id = ? FOR UPDATE"
        )))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| TreeError::Internal(error.to_string()))?;
        let file = file_row(row);
        let key = Uuid::parse_str(&file.key)
            .map_err(|_| TreeError::Internal("invalid stored document key".into()))?;
        let expected = usize::try_from(file.size)
            .map_err(|_| TreeError::Internal("invalid stored document size".into()))?;
        let bytes = self
            .storage
            .read(key, expected)
            .await
            .map_err(|error| TreeError::Internal(format!("{error:?}")))?;
        audit::record(
            &mut tx,
            self.user,
            "download",
            "document",
            id,
            None,
            Some(json!({"channel": "ftp"})),
        )
        .await?;
        Self::commit(tx).await?;
        Ok(bytes)
    }

    /// Stores a new file. A file with the same name is replaced only when the
    /// user could delete it: the old one goes to the trash.
    pub async fn write(&self, path: &str, bytes: Vec<u8>) -> Result<()> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(TreeError::Invalid("files are at most 10 MiB"));
        }
        let (mut tx, access) = self.load().await?;
        let (parent, name) = self.parent_and_name(&mut tx, &access, path).await?;
        let Node::Folder(folder) = parent else {
            return Err(self.deny("upload", path).await);
        };
        if !valid_name(&name, 255) {
            return Err(TreeError::Invalid("invalid file name"));
        }
        lock_folder(&mut tx, folder).await?;
        if access.level(folder) < access::EDIT {
            return Err(self.deny("upload", path).await);
        }
        let existing = match self.resolve(&mut tx, &access, path).await {
            Ok(Node::Document { id, .. }) => Some(id),
            Ok(_) => return Err(TreeError::Invalid("a folder has that name")),
            Err(TreeError::NotFound) => None,
            Err(error) => return Err(error),
        };
        if let Some(id) = existing {
            let owner = self.owner_of_document(&mut tx, id).await?;
            if !self.may_change(&access, folder, owner) {
                return Err(self.deny("overwrite", path).await);
            }
            self.trash_document(&mut tx, id).await?;
        }
        let key = Uuid::new_v4();
        self.storage
            .store(key, &bytes)
            .await
            .map_err(|error| TreeError::Internal(format!("{error:?}")))?;
        let upload = super::Upload {
            folder_id: folder,
            name: name.clone(),
            mime_type: media_type(&name).to_owned(),
            file: Bytes::from(bytes),
        };
        if let Err(error) = insert_document(&mut tx, self.user, &upload, &key.to_string()).await {
            let _ = self.storage.remove(key).await;
            return Err(error.into());
        }
        Self::commit(tx).await
    }

    /// Creates a folder where the user can edit, as the web does.
    pub async fn create_folder(&self, path: &str) -> Result<()> {
        let (mut tx, access) = self.load().await?;
        let (parent, name) = self.parent_and_name(&mut tx, &access, path).await?;
        let Node::Folder(parent) = parent else {
            // Top-level folders are shared drives, which only the
            // administrator creates, from the web.
            return Err(self.deny("create folder", path).await);
        };
        if !valid_name(&name, 150) {
            return Err(TreeError::Invalid("invalid folder name"));
        }
        let department = lock_folder(&mut tx, parent).await?;
        if access.level(parent) < access::EDIT {
            return Err(self.deny("create folder", path).await);
        }
        let drive_owner = access
            .folders
            .get(&parent)
            .and_then(|info| info.drive_owner);
        let result = sqlx::query(&sql(
            "INSERT INTO {prefix}folder (name, parent_folder_id, department_id, owner_id, drive_owner_id, created_at)
             VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP())",
        ))
        .bind(&name)
        .bind(parent)
        .bind(department)
        .bind(self.user)
        .bind(drive_owner)
        .execute(&mut *tx)
        .await
        .map_err(super::write_error)?;
        let id = super::record_id(result.last_insert_id())?;
        audit::record(
            &mut tx,
            self.user,
            "create",
            "folder",
            id,
            None,
            Some(json!({"name": name, "parent_id": parent, "department_id": department, "channel": "ftp"})),
        )
        .await?;
        Self::commit(tx).await
    }

    async fn owner_of_document(&self, tx: &mut Tx<'_>, id: i32) -> Result<Option<i32>> {
        sqlx::query_scalar(&sql(
            "SELECT owner_id FROM {prefix}document WHERE id = ? FOR UPDATE",
        ))
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| TreeError::Internal(error.to_string()))
    }

    async fn trash_document(&self, tx: &mut Tx<'_>, id: i32) -> Result<()> {
        let row: DocumentRow = sqlx::query_as(&sql(&format!(
            "SELECT {DOCUMENT_COLUMNS} FROM {{prefix}}document d WHERE d.id = ?"
        )))
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
        let (before, _) = document(row)?;
        sqlx::query(&sql(
            "UPDATE {prefix}document SET trashed_at = UTC_TIMESTAMP(), trashed_by = ?, updated_at = UTC_TIMESTAMP()
             WHERE id = ?",
        ))
        .bind(self.user)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
        audit::record(
            tx,
            self.user,
            "delete",
            "document",
            id,
            Some(json!(before)),
            Some(json!({"trashed": true, "channel": "ftp"})),
        )
        .await?;
        Ok(())
    }

    /// Moves a file to the trash.
    pub async fn delete_file(&self, path: &str) -> Result<()> {
        let (mut tx, access) = self.load().await?;
        let Node::Document { id, folder } = self.resolve(&mut tx, &access, path).await? else {
            return Err(TreeError::NotFound);
        };
        lock_folder(&mut tx, folder).await?;
        let owner = self.owner_of_document(&mut tx, id).await?;
        if !self.may_change(&access, folder, owner) {
            return Err(self.deny("delete", path).await);
        }
        self.trash_document(&mut tx, id).await?;
        Self::commit(tx).await
    }

    async fn owner_of_folder(&self, tx: &mut Tx<'_>, id: i32) -> Result<Option<i32>> {
        sqlx::query_scalar(&sql(
            "SELECT owner_id FROM {prefix}folder WHERE id = ? FOR UPDATE",
        ))
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| TreeError::Internal(error.to_string()))
    }

    /// Moves a folder, with everything inside, to the trash. A drive itself
    /// cannot be deleted.
    pub async fn delete_folder(&self, path: &str) -> Result<()> {
        let (mut tx, access) = self.load().await?;
        let Node::Folder(id) = self.resolve(&mut tx, &access, path).await? else {
            return Err(self.deny("delete folder", path).await);
        };
        let parent = access.folders.get(&id).and_then(|info| info.parent);
        let Some(parent) = parent else {
            return Err(self.deny("delete folder", path).await);
        };
        lock_folder(&mut tx, id).await?;
        let owner = self.owner_of_folder(&mut tx, id).await?;
        if access.level(id) == 0 || !self.may_change(&access, parent, owner) {
            return Err(self.deny("delete folder", path).await);
        }
        sqlx::query(&sql(
            "UPDATE {prefix}folder SET trashed_at = UTC_TIMESTAMP(), trashed_by = ? WHERE id = ?",
        ))
        .bind(self.user)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        audit::record(
            &mut tx,
            self.user,
            "delete",
            "folder",
            id,
            Some(json!({"id": id})),
            Some(json!({"trashed": true, "channel": "ftp"})),
        )
        .await?;
        Self::commit(tx).await
    }

    /// Renames a file or folder, or moves it to another folder of the same
    /// drive and department. The user must be able to change it where it is
    /// and edit where it goes.
    pub async fn rename(&self, from: &str, to: &str) -> Result<()> {
        let (mut tx, access) = self.load().await?;
        let source = self.resolve(&mut tx, &access, from).await?;
        let (target, name) = self.parent_and_name(&mut tx, &access, to).await?;
        let Node::Folder(target) = target else {
            return Err(self.deny("rename", from).await);
        };
        if self.resolve(&mut tx, &access, to).await.is_ok() {
            return Err(TreeError::Invalid("the name is already taken"));
        }
        lock_folder(&mut tx, target).await?;
        let target_info = access.folders.get(&target).ok_or(TreeError::NotFound)?;
        match source {
            Node::Document { id, folder } => {
                if !valid_name(&name, 255) {
                    return Err(TreeError::Invalid("invalid file name"));
                }
                lock_folder(&mut tx, folder).await?;
                let owner = self.owner_of_document(&mut tx, id).await?;
                if !self.may_change(&access, folder, owner) || access.level(target) < access::EDIT {
                    return Err(self.deny("rename", from).await);
                }
                let before: (i32, String) = sqlx::query_as(&sql(
                    "SELECT folder_id, name FROM {prefix}document WHERE id = ?",
                ))
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
                sqlx::query(&sql(
                    "UPDATE {prefix}document SET folder_id = ?, name = ?, updated_at = UTC_TIMESTAMP() WHERE id = ?",
                ))
                .bind(target)
                .bind(&name)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
                audit::record(
                    &mut tx,
                    self.user,
                    "update",
                    "document",
                    id,
                    Some(json!({"folder_id": before.0, "name": before.1})),
                    Some(json!({"folder_id": target, "name": name, "channel": "ftp"})),
                )
                .await?;
            }
            Node::Folder(id) => {
                if !valid_name(&name, 150) {
                    return Err(TreeError::Invalid("invalid folder name"));
                }
                let info = access.folders.get(&id).ok_or(TreeError::NotFound)?;
                let Some(parent) = info.parent else {
                    return Err(self.deny("rename", from).await);
                };
                lock_folder(&mut tx, id).await?;
                let owner = self.owner_of_folder(&mut tx, id).await?;
                let same_place = info.department == target_info.department
                    && access.root(id) == access.root(target);
                // Never into itself or one of its folders.
                let mut ancestor = Some(target);
                let mut inside = false;
                while let Some(current) = ancestor {
                    if current == id {
                        inside = true;
                        break;
                    }
                    ancestor = access.folders.get(&current).and_then(|f| f.parent);
                }
                if access.level(id) == 0
                    || !self.may_change(&access, parent, owner)
                    || access.level(target) < access::EDIT
                    || !same_place
                    || inside
                {
                    return Err(self.deny("rename", from).await);
                }
                sqlx::query(&sql(
                    "UPDATE {prefix}folder SET parent_folder_id = ?, name = ? WHERE id = ?",
                ))
                .bind(target)
                .bind(&name)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(super::write_error)?;
                audit::record(
                    &mut tx,
                    self.user,
                    "update",
                    "folder",
                    id,
                    Some(json!({"parent_id": parent, "name": info.name})),
                    Some(json!({"parent_id": target, "name": name, "channel": "ftp"})),
                )
                .await?;
            }
            Node::Root | Node::SharedWithMe => return Err(self.deny("rename", from).await),
        }
        Self::commit(tx).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_never_leave_the_root() {
        assert_eq!(components("/a/./b/../c/"), ["a", "c"]);
        assert_eq!(components("../../etc/passwd"), ["etc", "passwd"]);
        assert!(components("/").is_empty());
    }

    #[test]
    fn names_follow_the_rules_of_the_web() {
        assert!(valid_name("report.pdf", 255));
        for bad in ["", " report", "a/b", "a\\b", "line\nbreak", SHARED_WITH_ME] {
            assert!(!valid_name(bad, 255), "{bad:?}");
        }
        assert!(!valid_name(&"x".repeat(151), 150));
    }

    #[test]
    fn files_with_the_same_name_are_told_apart() {
        let row = |id, name: &str| FileRow {
            id,
            folder: 1,
            name: name.to_owned(),
            size: 1,
            modified: 0,
            key: String::new(),
        };
        let files = [
            row(1, "a.pdf"),
            row(2, "a.pdf"),
            row(3, "b.pdf"),
            row(4, "Docs"),
        ];
        let names: Vec<String> = file_names(&files, &["Docs".to_owned()])
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["a.pdf~1", "a.pdf~2", "b.pdf", "Docs~4"]);
    }

    #[test]
    fn media_types_come_from_the_extension() {
        assert_eq!(media_type("Invoice.PDF"), "application/pdf");
        assert_eq!(media_type("notes"), "application/octet-stream");
    }
}
