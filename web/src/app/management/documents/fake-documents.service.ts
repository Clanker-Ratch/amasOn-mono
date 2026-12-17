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
  FolderNotEmptyError,
  GrantTarget,
  NoPermissionError,
  Person,
  Role,
} from './documents.service';

// TODO(#29): replace with an implementation that calls /api/v1/folders and
// /api/v1/documents once DOC-01 is merged.

/** A folder and, per department, whether it can view (`view`) or also upload (`edit`). */
interface SampleFolder extends Omit<Folder, 'can_edit'> {
  readonly access: Record<string, FolderAccess>;
}

interface StoredDocument extends DocumentSummary {
  readonly content: Blob;
}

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
  ];

  async folders(): Promise<Folder[]> {
    const department = this.department();
    return this.sampleFolders
      .filter((folder) => folder.access[department])
      .map(({ access, ...folder }) => ({
        ...folder,
        can_edit: access[department] === 'edit',
      }));
  }

  async documents(folderId: number): Promise<DocumentSummary[]> {
    this.access(folderId);
    return this.stored
      .filter((document) => document.folder_id === folderId)
      .sort((a, b) => a.name.localeCompare(b.name))
      .map(({ content: _content, ...document }) => document);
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
    if (!document) throw new Error('This document does not exist.');
    this.access(document.folder_id);
    return document.content;
  }

  async delete(documentId: number): Promise<void> {
    const document = this.stored.find((candidate) => candidate.id === documentId);
    // Like the API, a document in a folder the user cannot view does not exist for them.
    const access =
      document &&
      this.sampleFolders.find((folder) => folder.id === document.folder_id)?.access[
        this.department()
      ];
    if (!document || !access) throw new DocumentNotFoundError();
    if (access !== 'edit') throw new NoPermissionError();
    this.stored.splice(this.stored.indexOf(document), 1);
  }

  async createFolder(parentId: number | null, name: string, editorRoleId: number): Promise<Folder> {
    if (!this.auth.hasPermission('folders.manage')) throw new NoPermissionError();
    const role = ROLES.find((candidate) => candidate.id === editorRoleId);
    if (!role) throw new Error('That role does not exist.');
    // Like the API, only the administrator creates top-level folders.
    if (parentId === null) {
      if (this.auth.user()?.type !== 'admin') throw new NoPermissionError();
    } else if (this.access(parentId) !== 'edit') {
      throw new NoPermissionError();
    }
    const folder: SampleFolder = {
      id: Math.max(0, ...this.sampleFolders.map((candidate) => candidate.id)) + 1,
      parent_id: parentId,
      name: name.trim(),
      access: { [this.department()]: 'edit', [role.name]: 'edit' },
    };
    this.sampleFolders.push(folder);
    return { id: folder.id, parent_id: folder.parent_id, name: folder.name, can_edit: true };
  }

  async deleteFolder(folderId: number): Promise<void> {
    if (!this.auth.hasPermission('folders.manage')) throw new NoPermissionError();
    if (this.access(folderId) !== 'edit') throw new NoPermissionError();
    const occupied =
      this.stored.some((document) => document.folder_id === folderId) ||
      this.sampleFolders.some((folder) => folder.parent_id === folderId);
    if (occupied) throw new FolderNotEmptyError();
    this.sampleFolders.splice(this.sampleFolders.indexOf(this.folder(folderId)), 1);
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
    this.requireManager();
    if (target.kind === 'document') this.visibleDocument(target.id);
    else this.folder(target.id);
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
    this.requireManager();
    const keys = grants.map((grant) => `${grant.type}:${grant.id}`);
    if (new Set(keys).size !== keys.length) throw new Error('Each one can appear only once.');
    const roles = grants.filter((grant) => grant.type === 'role');
    const others = grants.filter((grant) => grant.type !== 'role');
    if (target.kind === 'document') {
      await this.setDocumentPermissions(
        target.id,
        roles.map((grant) => ({ role_id: grant.id!, access_level: grant.access_level })),
      );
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
    this.requireManager();
    const query = text.trim().toLowerCase();
    return PEOPLE.filter(
      (person) =>
        person.name.toLowerCase().includes(query) || person.email.toLowerCase().includes(query),
    );
  }

  async departments(): Promise<Department[]> {
    this.requireManager();
    const user = this.auth.user()!;
    return DEPARTMENTS.filter(
      (department) => user.type === 'admin' || department.name === user.department,
    );
  }

  private department(): string {
    const user = this.auth.user();
    if (!user) throw new Error('Not logged in.');
    return user.department ?? '';
  }

  /** Like the API, a folder the user cannot view answers as if it did not exist. */
  private access(folderId: number): 'view' | 'edit' {
    const access = this.folder(folderId).access[this.department()];
    if (!access) throw new Error('This folder does not exist.');
    return access;
  }

  /** Like the API, a document in a folder the user cannot view does not exist for them. */
  private visibleDocument(documentId: number): StoredDocument {
    const document = this.stored.find((candidate) => candidate.id === documentId);
    const visible =
      document &&
      (this.auth.user()?.type === 'admin' ||
        this.sampleFolders.find((folder) => folder.id === document.folder_id)?.access[
          this.department()
        ]);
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
