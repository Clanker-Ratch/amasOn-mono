import { Injectable, inject } from '@angular/core';
import { AuthService } from '../../auth/auth.service';
import {
  DocumentNotFoundError,
  DocumentSummary,
  DocumentsService,
  Folder,
  NoPermissionError,
} from './documents.service';

// TODO(#29): replace with an implementation that calls /api/v1/folders and
// /api/v1/documents once DOC-01 is merged.

/** A folder and, per department, whether it can view (`view`) or also upload (`edit`). */
interface SampleFolder extends Omit<Folder, 'can_edit'> {
  readonly access: Readonly<Record<string, 'view' | 'edit'>>;
}

interface StoredDocument extends DocumentSummary {
  readonly content: Blob;
}

/**
 * Sample folders with the department rule of the spec: sales cannot see
 * accounting's billing documents.
 */
const FOLDERS: readonly SampleFolder[] = [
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
    return FOLDERS.filter((folder) => folder.access[department]).map(({ access, ...folder }) => ({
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
      FOLDERS.find((folder) => folder.id === document.folder_id)?.access[this.department()];
    if (!document || !access) throw new DocumentNotFoundError();
    if (access !== 'edit') throw new NoPermissionError();
    this.stored.splice(this.stored.indexOf(document), 1);
  }

  private department(): string {
    const user = this.auth.user();
    if (!user) throw new Error('Not logged in.');
    return user.department ?? '';
  }

  /** Like the API, a folder the user cannot view answers as if it did not exist. */
  private access(folderId: number): 'view' | 'edit' {
    const access = FOLDERS.find((folder) => folder.id === folderId)?.access[this.department()];
    if (!access) throw new Error('This folder does not exist.');
    return access;
  }
}
