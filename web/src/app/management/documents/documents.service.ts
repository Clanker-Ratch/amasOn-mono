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
   * `DELETE /documents/{id}`: the API deactivates it and records it in the
   * audit log. Rejects with `NoPermissionError` without edit permission and
   * with `DocumentNotFoundError` when it is already gone.
   */
  abstract delete(documentId: number): Promise<void>;
}

export interface Folder {
  readonly id: number;
  /** Null for a top-level folder. */
  readonly parent_id: number | null;
  readonly name: string;
  /** `folder_permission.can_edit` for one of the user's roles: upload and delete are allowed. */
  readonly can_edit: boolean;
}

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
    super('You cannot change this folder.');
    this.name = 'NoPermissionError';
  }
}

/** The document was deleted by someone else, or the user can no longer see its folder. */
export class DocumentNotFoundError extends Error {
  constructor() {
    super('This document no longer exists.');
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
