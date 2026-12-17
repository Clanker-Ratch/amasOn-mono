import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { CollaboratorApplication } from '../../management/collaborators/collaborator-applications.service';
import { ApplicationRequest, MyApplicationsService } from './my-applications.service';

const BASE = '/api/v1/collaborator-applications';

/** The customer's applications through `/api/v1/collaborator-applications` (PUB-09). */
@Injectable()
export class ApiMyApplicationsService extends MyApplicationsService {
  private readonly http = inject(HttpClient);

  mine(): Promise<CollaboratorApplication[]> {
    return apiCall(this.http.get<CollaboratorApplication[]>(`${BASE}/mine`));
  }

  apply(request: ApplicationRequest): Promise<CollaboratorApplication> {
    return apiCall(this.http.post<CollaboratorApplication>(BASE, request));
  }
}
