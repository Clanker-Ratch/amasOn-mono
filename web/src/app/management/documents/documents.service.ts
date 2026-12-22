/**
 * Document management (DOC-01), in the shape of the `folder`,
 * `folder_permission` and `document` tables in `docs/data-model.md` and the
 * `/api/v1/folders` and `/api/v1/documents` routes in
 * `docs/specification.md`. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class DocumentsService {
  /**
   * The folders the user may view, each with what the user may do in it.
   * The API leaves out the rest, so the tree never shows them.
   */
  abstract folders(): Promise<Folder[]>;

  /** Active documents of one folder, sorted by name. */
  abstract documents(folderId: number): Promise<DocumentSummary[]>;

  /** `POST /documents` (multipart). Rejects with `NoPermissionError` without edit permission. */
  abstract upload(folderId: number, file: File): Promise<void>;

  /**
   * `GET /documents/{id}/download`. Files are only downloaded through the API,
   * which checks the folder permission and logs the access.
   */
  abstract download(documentId: number): Promise<Blob>;

  /**
   * `DELETE /documents/{id}`: the API moves it to the trash and records it in
   * the audit log. Rejects with `NoPermissionError` without edit permission
   * and with `DocumentNotFoundError` when it is already gone.
   */
  abstract delete(documentId: number): Promise<void>;

  /**
   * `POST /folders`: anyone who can edit the parent (#427). A top-level
   * folder (`parentId` null) is a shared drive, only for the administrator.
   */
  abstract createFolder(parentId: number | null, name: string): Promise<Folder>;

  /**
   * `DELETE /folders/{id}`: moves the folder, with everything inside, to the
   * trash. Needs edit access; the root of a private drive cannot be deleted.
   */
  abstract deleteFolder(folderId: number): Promise<void>;

  /**
   * `GET /documents/shared`: files shared with the user on their own, whose
   * folder the user cannot open.
   */
  abstract sharedDocuments(): Promise<DocumentSummary[]>;

  /** `GET /trash`: what the user moved to the trash or is in their drive, for 7 days. */
  abstract trash(): Promise<Trash>;

  /** `POST /trash/{folders|documents}/{id}/restore`. */
  abstract restore(kind: 'folder' | 'document', id: number): Promise<void>;

  /**
   * `PATCH /documents/{id}` or `PATCH /folders/{id}`: who may change the item;
   * the API checks it. The root of a private drive keeps its name.
   */
  abstract rename(kind: 'folder' | 'document', id: number, name: string): Promise<void>;

  /** `PATCH /documents/{id}/move`: edit access to both folders. */
  abstract moveDocument(documentId: number, folderId: number): Promise<void>;

  /**
   * `PATCH /folders/{id}/move`: edit access to both folders, within one
   * department and never into itself or a subfolder.
   */
  abstract moveFolder(folderId: number, targetId: number): Promise<void>;

  /**
   * `GET /roles`: every role for the administrator, the roles of their
   * department for a head of department. Other employees get a 403.
   */
  abstract roles(): Promise<Role[]>;

  /**
   * `PUT /folders/{id}/permissions/{role_id}`: the administrator, or a head
   * of department for a folder of their department.
   */
  abstract setPermission(folderId: number, roleId: number, access: FolderAccess): Promise<void>;

  /**
   * `GET /documents/{id}/permissions`: the document's own grants, empty when
   * it uses those of its folder. The administrator, or a head of department
   * for a document of their department.
   */
  abstract documentPermissions(documentId: number): Promise<DocumentGrant[]>;

  /**
   * `PUT /documents/{id}/permissions` with the whole list, which replaces the
   * previous one. An empty list returns the document to its folder's grants.
   */
  abstract setDocumentPermissions(documentId: number, grants: DocumentGrant[]): Promise<void>;

  /**
   * `GET /{folders|documents}/{id}/grants`: who may open it, by role, person,
   * department or the whole company (#406). In a private drive, the owner
   * and anyone who can edit; in a shared drive, the administrator or a head
   * of department for one of their department.
   */
  abstract grants(target: GrantTarget): Promise<AccessGrant[]>;

  /**
   * `PUT /{folders|documents}/{id}/grants` with the whole list. An empty
   * list returns a document to its folder's permissions.
   */
  abstract setGrants(target: GrantTarget, grants: readonly AccessGrant[]): Promise<void>;

  /** `GET /documents/people?q=`: active employees by name or email, at most 20. */
  abstract searchPeople(text: string): Promise<Person[]>;

  /** `GET /documents/departments`: every department, to share with one. */
  abstract departments(): Promise<Department[]>;
}

/** A folder or a document whose access is being changed. */
export interface GrantTarget {
  readonly kind: 'folder' | 'document';
  readonly id: number;
  readonly name: string;
}

/** Who a grant is for. `company` means every employee. */
export type GranteeType = 'role' | 'user' | 'department' | 'company';

export interface AccessGrant {
  readonly type: GranteeType;
  /** Null for the company. */
  readonly id: number | null;
  /** The role, person or department; null for the company. */
  readonly name: string | null;
  /** Only for a person. */
  readonly email?: string | null;
  readonly access_level: FolderAccess;
}

export interface Person {
  readonly id: number;
  readonly name: string;
  readonly email: string;
  readonly department: string | null;
}

export interface Department {
  readonly id: number;
  readonly name: string;
}

export type FolderAccess = 'view' | 'edit';

/** One role's access to a single document (`document_permission`). */
export interface DocumentGrant {
  readonly role_id: number;
  readonly access_level: FolderAccess;
}

export interface Role {
  readonly id: number;
  readonly name: string;
  /** Null for a role of no department. */
  readonly department_id: number | null;
}

/** How long the trash keeps what is moved to it. */
export const TRASH_DAYS = 7;

export interface Trash {
  readonly folders: readonly TrashedFolder[];
  readonly documents: readonly TrashedDocument[];
}

export interface TrashedFolder {
  readonly id: number;
  readonly name: string;
  /** ISO 8601 with the Madrid offset. */
  readonly trashed_at: string;
}

export interface TrashedDocument extends DocumentSummary {
  readonly trashed_at: string;
}

/**
 * The folders a folder can move into: those the user can edit in the same
 * drive, except the folder itself, its subfolders and its current parent.
 */
export function moveTargets(folders: readonly Folder[], folder: Folder): Folder[] {
  const inside = new Set([folder.id]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const candidate of folders) {
      if (
        candidate.parent_id !== null &&
        inside.has(candidate.parent_id) &&
        !inside.has(candidate.id)
      ) {
        inside.add(candidate.id);
        grew = true;
      }
    }
  }
  return folders
    .filter(
      (target) =>
        target.can_edit &&
        target.drive === folder.drive &&
        target.owner === folder.owner &&
        !inside.has(target.id) &&
        target.id !== folder.parent_id,
    )
    .sort((a, b) => a.name.localeCompare(b.name));
}

export interface Folder {
  readonly id: number;
  /** Null for a top-level folder. */
  readonly parent_id: number | null;
  readonly name: string;
  /** The user can edit it: upload, create folders, delete and share. */
  readonly can_edit: boolean;
  /**
   * `mine` for the user's private drive, `shared` for a shared drive of a
   * department or the company, `other` for someone else's private drive
   * that shares this folder with the user.
   */
  readonly drive: Drive;
  /** Full name of the owner of an `other` drive; null otherwise. */
  readonly owner: string | null;
}

export type Drive = 'mine' | 'shared' | 'other';

export interface DocumentSummary {
  readonly id: number;
  readonly folder_id: number;
  readonly name: string;
  readonly mime_type: string;
  /** In bytes. */
  readonly size: number;
  /** Email of who uploaded it. */
  readonly owner: string;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly created_at: string;
}

export class NoPermissionError extends Error {
  constructor() {
    super($localize`You cannot change this folder.`);
    this.name = 'NoPermissionError';
  }
}

/** The document was deleted by someone else, or the user can no longer see its folder. */
export class DocumentNotFoundError extends Error {
  constructor() {
    super($localize`This document no longer exists.`);
    this.name = 'DocumentNotFoundError';
  }
}

/** A folder with its subfolders, to draw the tree. */
export interface FolderNode extends Folder {
  readonly children: readonly FolderNode[];
}

/**
 * Builds the tree from the flat list. A folder whose parent the user cannot
 * view is shown at the top level, so it is still reachable.
 */
export function folderTree(folders: readonly Folder[]): FolderNode[] {
  const ids = new Set(folders.map((folder) => folder.id));
  const build = (parent: number | null): FolderNode[] =>
    folders
      .filter((folder) =>
        parent === null
          ? folder.parent_id === null || !ids.has(folder.parent_id)
          : folder.parent_id === parent,
      )
      .sort((a, b) => a.name.localeCompare(b.name))
      .map((folder) => ({ ...folder, children: build(folder.id) }));
  return build(null);
}

const sizeFormat = new Intl.NumberFormat('en-GB', { maximumFractionDigits: 1 });

/** 2048 → "2 KB". */
export function formatSize(bytes: number): string {
  const units = ['bytes', 'KB', 'MB', 'GB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${sizeFormat.format(value)} ${units[unit]}`;
}
