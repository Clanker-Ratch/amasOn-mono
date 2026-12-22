import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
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

const API_URL = '/api/v1';

/** Documents through `/api/v1/folders` and `/api/v1/documents` (DOC-01). */
@Injectable()
export class ApiDocumentsService extends DocumentsService {
  private readonly http = inject(HttpClient);

  folders(): Promise<Folder[]> {
    return apiCall(this.http.get<Folder[]>(`${API_URL}/folders`));
  }

  async documents(folderId: number): Promise<DocumentSummary[]> {
    const documents = await apiCall(
      this.http.get<DocumentSummary[]>(`${API_URL}/folders/${folderId}/documents`),
    );
    return documents.sort((a, b) => a.name.localeCompare(b.name));
  }

  async upload(folderId: number, file: File): Promise<void> {
    const form = new FormData();
    form.append('folder_id', String(folderId));
    form.append('file', file, file.name);
    try {
      await apiCall(this.http.post(`${API_URL}/documents`, form));
    } catch (error) {
      if (hasStatus(error, 403)) throw new NoPermissionError();
      throw error;
    }
  }

  download(documentId: number): Promise<Blob> {
    return apiCall(
      this.http.get(`${API_URL}/documents/${documentId}/download`, { responseType: 'blob' }),
    );
  }

  async delete(documentId: number): Promise<void> {
    try {
      await apiCall(this.http.delete(`${API_URL}/documents/${documentId}`));
    } catch (error) {
      if (hasStatus(error, 403)) throw new NoPermissionError();
      if (hasStatus(error, 404)) throw new DocumentNotFoundError();
      throw error;
    }
  }

  createFolder(parentId: number | null, name: string): Promise<Folder> {
    const body = { parent_id: parentId, name };
    return withPermission(apiCall(this.http.post<Folder>(`${API_URL}/folders`, body)));
  }

  async deleteFolder(folderId: number): Promise<void> {
    await withPermission(apiCall(this.http.delete(`${API_URL}/folders/${folderId}`)));
  }

  async sharedDocuments(): Promise<DocumentSummary[]> {
    const documents = await apiCall(
      this.http.get<DocumentSummary[]>(`${API_URL}/documents/shared`),
    );
    return documents.sort((a, b) => a.name.localeCompare(b.name));
  }

  trash(): Promise<Trash> {
    return apiCall(this.http.get<Trash>(`${API_URL}/trash`));
  }

  async restore(kind: 'folder' | 'document', id: number): Promise<void> {
    const url = `${API_URL}/trash/${kind === 'folder' ? 'folders' : 'documents'}/${id}/restore`;
    await withDocument(apiCall(this.http.post(url, null)));
  }

  async rename(kind: 'folder' | 'document', id: number, name: string): Promise<void> {
    const url = `${API_URL}/${kind === 'folder' ? 'folders' : 'documents'}/${id}`;
    await withPermission(apiCall(this.http.patch(url, { name })));
  }

  async moveDocument(documentId: number, folderId: number): Promise<void> {
    const body = { folder_id: folderId };
    await withPermission(apiCall(this.http.patch(`${API_URL}/documents/${documentId}/move`, body)));
  }

  async moveFolder(folderId: number, targetId: number): Promise<void> {
    const body = { folder_id: targetId };
    await withPermission(apiCall(this.http.patch(`${API_URL}/folders/${folderId}/move`, body)));
  }

  roles(): Promise<Role[]> {
    return withPermission(apiCall(this.http.get<Role[]>(`${API_URL}/roles`)));
  }

  async setPermission(folderId: number, roleId: number, access: FolderAccess): Promise<void> {
    const url = `${API_URL}/folders/${folderId}/permissions/${roleId}`;
    await withPermission(apiCall(this.http.put(url, { access_level: access })));
  }

  documentPermissions(documentId: number): Promise<DocumentGrant[]> {
    const url = `${API_URL}/documents/${documentId}/permissions`;
    return withDocument(apiCall(this.http.get<DocumentGrant[]>(url)));
  }

  async setDocumentPermissions(documentId: number, grants: DocumentGrant[]): Promise<void> {
    const url = `${API_URL}/documents/${documentId}/permissions`;
    await withDocument(apiCall(this.http.put(url, { permissions: grants })));
  }

  grants(target: GrantTarget): Promise<AccessGrant[]> {
    return withDocument(apiCall(this.http.get<AccessGrant[]>(grantsUrl(target))));
  }

  async setGrants(target: GrantTarget, grants: readonly AccessGrant[]): Promise<void> {
    const body = {
      grants: grants.map(({ type, id, access_level }) => ({ type, id, access_level })),
    };
    await withDocument(apiCall(this.http.put(grantsUrl(target), body)));
  }

  searchPeople(text: string): Promise<Person[]> {
    const params = { q: text };
    return withPermission(
      apiCall(this.http.get<Person[]>(`${API_URL}/documents/people`, { params })),
    );
  }

  departments(): Promise<Department[]> {
    return withPermission(apiCall(this.http.get<Department[]>(`${API_URL}/documents/departments`)));
  }
}

function grantsUrl(target: GrantTarget): string {
  return `${API_URL}/${target.kind === 'folder' ? 'folders' : 'documents'}/${target.id}/grants`;
}

/** Like `withPermission`, and a 404 means the document is gone. */
async function withDocument<T>(call: Promise<T>): Promise<T> {
  try {
    return await withPermission(call);
  } catch (error) {
    if (hasStatus(error, 404)) throw new DocumentNotFoundError();
    throw error;
  }
}

/** A 403 becomes `NoPermissionError`; the other errors keep the API's message. */
async function withPermission<T>(call: Promise<T>): Promise<T> {
  try {
    return await call;
  } catch (error) {
    if (hasStatus(error, 403)) throw new NoPermissionError();
    throw error;
  }
}
