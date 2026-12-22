import { Injectable, inject } from '@angular/core';
import { AuthService } from '../../auth/auth.service';
import {
  AccessGrant,
  Department,
  DocumentGrant,
  DocumentNotFoundError,
  DocumentSummary,
  DocumentsService,
  Folder,
  FolderAccess,
  GrantTarget,
  NoPermissionError,
  Person,
  Role,
  Trash,
} from './documents.service';

// TODO(#29): replace with an implementation that calls /api/v1/folders and
// /api/v1/documents once DOC-01 is merged.

/**
 * A folder and, per department, whether it can view (`view`) or also upload
 * (`edit`). Access is inherited by the folders inside, as in the API (#427).
 */
interface SampleFolder extends Omit<Folder, 'can_edit' | 'drive' | 'owner'> {
  readonly access: Record<string, FolderAccess>;
  /** Email of the owner of a private drive; absent in a shared drive. */
  readonly drive_owner?: string;
  readonly trashed_at?: string;
  readonly trashed_by?: string;
}

interface StoredDocument extends DocumentSummary {
  readonly content: Blob;
  readonly trashed_at?: string;
  readonly trashed_by?: string;
}

/** Names of the owners of the sample private drives. */
const OWNER_NAMES: Record<string, string> = { 'accounting@amason.com': 'Marta Sanz' };

/**
 * Sample folders with the department rule of the spec: sales cannot see
 * accounting's billing documents.
 */
const FOLDERS: readonly Readonly<SampleFolder>[] = [
  {
    id: 1,
    parent_id: null,
    name: 'Company',
    access: {
      purchasing: 'view',
      sales: 'view',
      accounting: 'view',
      administration: 'edit',
      logistics: 'view',
    },
  },
  { id: 2, parent_id: null, name: 'Customers', access: { sales: 'edit', administration: 'edit' } },
  {
    id: 3,
    parent_id: 2,
    name: 'Ferretería López',
    access: { sales: 'edit', administration: 'edit' },
  },
  { id: 4, parent_id: 2, name: 'Bodegas Jerez', access: { sales: 'edit', administration: 'edit' } },
  {
    id: 5,
    parent_id: null,
    name: 'Accounting',
    access: { accounting: 'edit', administration: 'view' },
  },
  { id: 6, parent_id: 5, name: 'Invoices', access: { accounting: 'edit', administration: 'view' } },
  {
    id: 7,
    parent_id: null,
    name: 'Logistics',
    access: { logistics: 'edit', administration: 'view' },
  },
  // The private drive of the accounting employee, with one folder shared
  // with everyone.
  {
    id: 8,
    parent_id: null,
    name: 'accounting@amason.com',
    access: {},
    drive_owner: 'accounting@amason.com',
  },
  {
    id: 9,
    parent_id: 8,
    name: 'Budget 2027',
    access: Object.fromEntries(
      ['purchasing', 'sales', 'administration', 'logistics'].map((name) => [name, 'view']),
    ),
    drive_owner: 'accounting@amason.com',
  },
];

/** One sample role per department, named after it, as the API lists them. */
const ROLES: readonly Role[] = [
  'purchasing',
  'sales',
  'accounting',
  'administration',
  'logistics',
  'delivery',
].map((department, index) => ({ id: index + 1, name: department, department_id: index + 1 }));

function sample(
  id: number,
  folder_id: number,
  name: string,
  owner: string,
  created_at: string,
  text: string,
): StoredDocument {
  const content = new Blob([text], { type: 'text/plain' });
  return {
    id,
    folder_id,
    name,
    mime_type: 'text/plain',
    size: content.size,
    owner,
    created_at,
    content,
  };
}

/**
 * Documents kept in memory for as long as the page is open: files can be large
 * for session storage, and nothing has to survive a reload for a demo.
 */
@Injectable()
export class FakeDocumentsService extends DocumentsService {
  private readonly auth = inject(AuthService);
  /** A copy per page, so created, moved and deleted folders stay in this tab only. */
  private readonly sampleFolders: SampleFolder[] = FOLDERS.map((folder) => ({
    ...folder,
    access: { ...folder.access },
  }));
  /** Documents with grants of their own; the others use their folder's. */
  private readonly documentGrants = new Map<number, DocumentGrant[]>();
  /** Grants to people, departments and the company, by `folder:1` or `document:2`. */
  private readonly otherGrants = new Map<string, AccessGrant[]>();
  private readonly stored: StoredDocument[] = [
    sample(
      1,
      1,
      'Holiday calendar 2027.txt',
      'administration@amason.com',
      '2026-12-10T09:00:00+01:00',
      'Holidays: 1 January, 6 January, 28 February...',
    ),
    sample(
      2,
      3,
      'Framework agreement.txt',
      'sales@amason.com',
      '2026-12-11T12:15:00+01:00',
      'Agreement between amaSón and Ferretería López.',
    ),
    sample(
      3,
      6,
      'Invoice 2026-0042.txt',
      'accounting@amason.com',
      '2026-12-12T10:05:00+01:00',
      'Invoice 2026-0042, total 1,250.00 EUR.',
    ),
    sample(
      4,
      7,
      'Van 3 service report.txt',
      'logistics@amason.com',
      '2026-12-11T17:40:00+01:00',
      'Van 3: brakes replaced.',
    ),
    sample(
      5,
      8,
      'Expense policy.txt',
      'accounting@amason.com',
      '2026-12-14T08:30:00+01:00',
      'Keep every receipt.',
    ),
    sample(
      6,
      9,
      'Budget draft.txt',
      'accounting@amason.com',
      '2026-12-15T16:00:00+01:00',
      'Draft budget for 2027.',
    ),
  ];

  constructor() {
    super();
    // The expense policy is shared with sales on its own, without its folder.
    this.documentGrants.set(5, [{ role_id: 2, access_level: 'view' }]);
  }

  async folders(): Promise<Folder[]> {
    this.ensureDrive();
    const me = this.auth.user()!.email;
    return this.sampleFolders.flatMap((folder) => {
      const level = this.level(folder.id);
      if (!level) return [];
      const owner = this.root(folder).drive_owner;
      return [
        {
          id: folder.id,
          parent_id: folder.parent_id,
          name: folder.name,
          can_edit: level === 'edit',
          drive: !owner ? 'shared' : owner === me ? 'mine' : 'other',
          owner: owner && owner !== me ? (OWNER_NAMES[owner] ?? owner) : null,
        } satisfies Folder,
      ];
    });
  }

  async documents(folderId: number): Promise<DocumentSummary[]> {
    this.access(folderId);
    return this.stored
      .filter((document) => document.folder_id === folderId && !document.trashed_at)
      .sort((a, b) => a.name.localeCompare(b.name))
      .map(summary);
  }

  async sharedDocuments(): Promise<DocumentSummary[]> {
    const department = this.department();
    return this.stored
      .filter(
        (document) =>
          !document.trashed_at &&
          !this.level(document.folder_id) &&
          (this.documentGrants.get(document.id) ?? []).some(
            (grant) => ROLES.find((role) => role.id === grant.role_id)?.name === department,
          ),
      )
      .map(summary);
  }

  async trash(): Promise<Trash> {
    const me = this.auth.user()!.email;
    const mine = (folderId: number, by?: string) =>
      by === me || this.root(this.folder(folderId)).drive_owner === me;
    return {
      folders: this.sampleFolders
        .filter((folder) => folder.trashed_at && mine(folder.id, folder.trashed_by))
        .map((folder) => ({ id: folder.id, name: folder.name, trashed_at: folder.trashed_at! })),
      documents: this.stored
        .filter((document) => document.trashed_at && mine(document.folder_id, document.trashed_by))
        .map((document) => ({ ...summary(document), trashed_at: document.trashed_at! })),
    };
  }

  async restore(kind: 'folder' | 'document', id: number): Promise<void> {
    const listed = await this.trash();
    if (kind === 'folder') {
      if (!listed.folders.some((folder) => folder.id === id)) throw new DocumentNotFoundError();
      const index = this.sampleFolders.indexOf(this.folder(id));
      const { trashed_at: _at, trashed_by: _by, ...folder } = this.sampleFolders[index];
      this.sampleFolders[index] = folder;
    } else {
      if (!listed.documents.some((document) => document.id === id)) {
        throw new DocumentNotFoundError();
      }
      const index = this.stored.findIndex((document) => document.id === id);
      const { trashed_at: _at, trashed_by: _by, ...document } = this.stored[index];
      this.stored[index] = document;
    }
  }

  async upload(folderId: number, file: File): Promise<void> {
    if (this.access(folderId) !== 'edit') throw new NoPermissionError();
    this.stored.push({
      id: Math.max(0, ...this.stored.map((document) => document.id)) + 1,
      folder_id: folderId,
      name: file.name,
      mime_type: file.type || 'application/octet-stream',
      size: file.size,
      owner: this.auth.user()!.email,
      created_at: new Date().toISOString(),
      content: file,
    });
  }

  async download(documentId: number): Promise<Blob> {
    const document = this.stored.find((candidate) => candidate.id === documentId);
    if (!document || document.trashed_at) throw new Error('This document does not exist.');
    const shared = (await this.sharedDocuments()).some((item) => item.id === documentId);
    if (!shared) this.access(document.folder_id);
    return document.content;
  }

  async delete(documentId: number): Promise<void> {
    const document = this.stored.find((candidate) => candidate.id === documentId);
    // Like the API, a document in a folder the user cannot view does not exist for them.
    const access = document && !document.trashed_at && this.level(document.folder_id);
    if (!document || !access) throw new DocumentNotFoundError();
    if (access !== 'edit') throw new NoPermissionError();
    this.stored[this.stored.indexOf(document)] = { ...document, ...this.trashMark() };
  }

  async createFolder(parentId: number | null, name: string): Promise<Folder> {
    // Like the API, only the administrator creates top-level folders.
    if (parentId === null) {
      if (this.auth.user()?.type !== 'admin') throw new NoPermissionError();
    } else if (this.access(parentId) !== 'edit') {
      throw new NoPermissionError();
    }
    const parent = parentId === null ? null : this.folder(parentId);
    if (
      this.sampleFolders.some(
        (folder) => folder.parent_id === parentId && folder.name === name.trim(),
      )
    ) {
      throw new Error('A folder with this name already exists here.');
    }
    const folder: SampleFolder = {
      id: Math.max(0, ...this.sampleFolders.map((candidate) => candidate.id)) + 1,
      parent_id: parentId,
      name: name.trim(),
      access: {},
      ...(parent?.drive_owner ? { drive_owner: parent.drive_owner } : {}),
    };
    this.sampleFolders.push(folder);
    return (await this.folders()).find((candidate) => candidate.id === folder.id)!;
  }

  async deleteFolder(folderId: number): Promise<void> {
    const folder = this.folder(folderId);
    if (this.access(folderId) !== 'edit') throw new NoPermissionError();
    if (folder.parent_id === null && folder.drive_owner) throw new NoPermissionError();
    this.sampleFolders[this.sampleFolders.indexOf(folder)] = { ...folder, ...this.trashMark() };
  }

  async rename(kind: 'folder' | 'document', id: number, name: string): Promise<void> {
    if (kind === 'folder') {
      const folder = this.folder(id);
      if (this.access(id) !== 'edit') throw new NoPermissionError();
      if (folder.parent_id === null && folder.drive_owner) throw new NoPermissionError();
      this.sampleFolders[this.sampleFolders.indexOf(folder)] = { ...folder, name };
      return;
    }
    const index = this.stored.findIndex((document) => document.id === id);
    if (index < 0) throw new DocumentNotFoundError();
    if (this.access(this.stored[index].folder_id) !== 'edit') throw new NoPermissionError();
    this.stored[index] = { ...this.stored[index], name };
  }

  async moveDocument(documentId: number, folderId: number): Promise<void> {
    const index = this.stored.findIndex((document) => document.id === documentId);
    if (index < 0) throw new DocumentNotFoundError();
    const document = this.stored[index];
    if (this.access(document.folder_id) !== 'edit' || this.access(folderId) !== 'edit') {
      throw new NoPermissionError();
    }
    this.stored[index] = { ...document, folder_id: folderId };
  }

  async moveFolder(folderId: number, targetId: number): Promise<void> {
    if (this.access(folderId) !== 'edit' || this.access(targetId) !== 'edit') {
      throw new NoPermissionError();
    }
    const drive = (id: number) => this.root(this.folder(id)).drive_owner;
    if (drive(folderId) !== drive(targetId)) {
      throw new Error('A folder can only move within its drive.');
    }
    for (let id: number | null = targetId; id !== null; id = this.folder(id).parent_id) {
      if (id === folderId) throw new Error('A folder cannot be moved into itself or a subfolder.');
    }
    const index = this.sampleFolders.indexOf(this.folder(folderId));
    this.sampleFolders[index] = { ...this.sampleFolders[index], parent_id: targetId };
  }

  async roles(): Promise<Role[]> {
    this.requireManager();
    const user = this.auth.user()!;
    return user.type === 'admin'
      ? [...ROLES]
      : ROLES.filter((role) => role.name === user.department);
  }

  async setPermission(folderId: number, roleId: number, access: FolderAccess): Promise<void> {
    this.requireManager();
    const role = ROLES.find((candidate) => candidate.id === roleId);
    if (!role) throw new Error('That role does not exist.');
    this.folder(folderId).access[role.name] = access;
  }

  async documentPermissions(documentId: number): Promise<DocumentGrant[]> {
    this.requireManager();
    this.visibleDocument(documentId);
    return [...(this.documentGrants.get(documentId) ?? [])];
  }

  async setDocumentPermissions(documentId: number, grants: DocumentGrant[]): Promise<void> {
    this.requireManager();
    this.visibleDocument(documentId);
    const roles = grants.map((grant) => grant.role_id);
    if (new Set(roles).size !== roles.length) throw new Error('A role can appear only once.');
    if (roles.some((id) => !ROLES.some((role) => role.id === id))) {
      throw new Error('That role does not exist.');
    }
    if (grants.length) this.documentGrants.set(documentId, [...grants]);
    else this.documentGrants.delete(documentId);
  }

  async grants(target: GrantTarget): Promise<AccessGrant[]> {
    this.requireSharer(target);
    const roles: AccessGrant[] =
      target.kind === 'document'
        ? (this.documentGrants.get(target.id) ?? []).map((grant) => ({
            type: 'role',
            id: grant.role_id,
            name: ROLES.find((role) => role.id === grant.role_id)?.name ?? null,
            access_level: grant.access_level,
          }))
        : Object.entries(this.folder(target.id).access).map(([name, access]) => ({
            type: 'role',
            id: ROLES.find((role) => role.name === name)?.id ?? null,
            name,
            access_level: access,
          }));
    return [...roles, ...(this.otherGrants.get(`${target.kind}:${target.id}`) ?? [])];
  }

  async setGrants(target: GrantTarget, grants: readonly AccessGrant[]): Promise<void> {
    this.requireSharer(target);
    const keys = grants.map((grant) => `${grant.type}:${grant.id}`);
    if (new Set(keys).size !== keys.length) throw new Error('Each one can appear only once.');
    const roles = grants.filter((grant) => grant.type === 'role');
    const others = grants.filter((grant) => grant.type !== 'role');
    if (target.kind === 'document') {
      const own = roles.map((grant) => ({ role_id: grant.id!, access_level: grant.access_level }));
      if (own.length) this.documentGrants.set(target.id, own);
      else this.documentGrants.delete(target.id);
    } else {
      const folder = this.folder(target.id);
      const access: Record<string, FolderAccess> = {};
      for (const grant of roles) access[grant.name ?? ''] = grant.access_level;
      const index = this.sampleFolders.indexOf(folder);
      this.sampleFolders[index] = { ...folder, access };
    }
    this.otherGrants.set(`${target.kind}:${target.id}`, [...others]);
  }

  async searchPeople(text: string): Promise<Person[]> {
    const query = text.trim().toLowerCase();
    return PEOPLE.filter(
      (person) =>
        person.name.toLowerCase().includes(query) || person.email.toLowerCase().includes(query),
    );
  }

  async departments(): Promise<Department[]> {
    return [...DEPARTMENTS];
  }

  private department(): string {
    const user = this.auth.user();
    if (!user) throw new Error('Not logged in.');
    return user.department ?? '';
  }

  /** Like the API, a folder the user cannot view answers as if it did not exist. */
  private access(folderId: number): 'view' | 'edit' {
    const access = this.level(folderId);
    if (!access) throw new Error('This folder does not exist.');
    return access;
  }

  /**
   * The user's access to a folder: its own grant or the best one of the
   * folders above it; everything in the owner's private drive; nothing in a
   * folder in the trash or inside one.
   */
  private level(folderId: number): FolderAccess | null {
    const me = this.auth.user()?.email;
    const department = this.department();
    let best: FolderAccess | null = null;
    for (
      let folder: SampleFolder | undefined = this.folder(folderId);
      folder;
      folder = this.sampleFolders.find((candidate) => candidate.id === folder!.parent_id)
    ) {
      if (folder.trashed_at) return null;
      if (folder.drive_owner === me) best = 'edit';
      const own = folder.access[department];
      if (own === 'edit' || (own === 'view' && best === null)) best = own;
    }
    return best;
  }

  private root(folder: SampleFolder): SampleFolder {
    let root = folder;
    while (root.parent_id !== null) root = this.folder(root.parent_id);
    return root;
  }

  /** Creates the user's private drive the first time, like the API. */
  private ensureDrive(): void {
    const me = this.auth.user()!.email;
    if (
      this.sampleFolders.some((folder) => folder.parent_id === null && folder.drive_owner === me)
    ) {
      return;
    }
    this.sampleFolders.push({
      id: Math.max(0, ...this.sampleFolders.map((candidate) => candidate.id)) + 1,
      parent_id: null,
      name: me,
      access: {},
      drive_owner: me,
    });
  }

  private trashMark(): { trashed_at: string; trashed_by: string } {
    return { trashed_at: new Date().toISOString(), trashed_by: this.auth.user()!.email };
  }

  /**
   * In a private drive, anyone who can edit shares; in a shared drive, the
   * administrator and heads of department.
   */
  private requireSharer(target: GrantTarget): void {
    const folderId =
      target.kind === 'document' ? this.visibleDocument(target.id).folder_id : target.id;
    const level = this.access(folderId);
    if (this.root(this.folder(folderId)).drive_owner) {
      if (level !== 'edit') throw new NoPermissionError();
    } else {
      this.requireManager();
    }
  }

  /** Like the API, a document in a folder the user cannot view does not exist for them. */
  private visibleDocument(documentId: number): StoredDocument {
    const document = this.stored.find((candidate) => candidate.id === documentId);
    const visible =
      document &&
      !document.trashed_at &&
      (this.auth.user()?.type === 'admin' || this.level(document.folder_id));
    if (!document || !visible) throw new DocumentNotFoundError();
    return document;
  }

  private folder(folderId: number): SampleFolder {
    const folder = this.sampleFolders.find((candidate) => candidate.id === folderId);
    if (!folder) throw new Error('This folder does not exist.');
    return folder;
  }

  private requireManager(): void {
    const user = this.auth.user();
    if (!user || (user.type !== 'admin' && !user.is_department_head)) throw new NoPermissionError();
  }
}

const PEOPLE: readonly Person[] = [
  { id: 21, name: 'Ana Ruiz', email: 'ana.ruiz@amason.com', department: 'administration' },
  { id: 22, name: 'Luis Gómez', email: 'luis.gomez@amason.com', department: 'logistics' },
  { id: 23, name: 'Marta Sanz', email: 'marta.sanz@amason.com', department: 'accounting' },
];

const DEPARTMENTS: readonly Department[] = [
  { id: 1, name: 'accounting' },
  { id: 2, name: 'administration' },
  { id: 3, name: 'logistics' },
];

function summary({
  content: _content,
  trashed_at: _at,
  trashed_by: _by,
  ...document
}: StoredDocument): DocumentSummary {
  return document;
}
