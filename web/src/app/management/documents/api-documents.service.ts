import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
import {
  DocumentNotFoundError,
  DocumentSummary,
  DocumentsService,
  Folder,
  NoPermissionError,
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
}
