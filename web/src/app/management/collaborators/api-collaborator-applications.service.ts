import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  CollaboratorApplication,
  CollaboratorApplicationsService,
} from './collaborator-applications.service';

const BASE = '/api/v1/collaborator-applications';

/** The applications through `/api/v1/collaborator-applications` (MKT-01). */
@Injectable()
export class ApiCollaboratorApplicationsService extends CollaboratorApplicationsService {
  private readonly http = inject(HttpClient);

  list(): Promise<CollaboratorApplication[]> {
    return apiCall(this.http.get<CollaboratorApplication[]>(BASE));
  }

  idImage(id: number): Promise<Blob> {
    return apiCall(this.http.get(`${BASE}/${id}/id-image`, { responseType: 'blob' }));
  }

  approve(id: number): Promise<CollaboratorApplication> {
    return apiCall(this.http.post<CollaboratorApplication>(`${BASE}/${id}/approve`, null));
  }

  reject(id: number, reason: string): Promise<CollaboratorApplication> {
    return apiCall(this.http.post<CollaboratorApplication>(`${BASE}/${id}/reject`, { reason }));
  }

  revoke(id: number, reason: string): Promise<CollaboratorApplication> {
    return apiCall(this.http.post<CollaboratorApplication>(`${BASE}/${id}/revoke`, { reason }));
  }
}
