import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  ApplicationRequest,
  CollaboratorDetails,
  MyApplication,
  MyApplicationList,
  MyApplicationsService,
} from './my-applications.service';

const BASE = '/api/v1/collaborator-applications';

/** The customer's applications through `/api/v1/collaborator-applications` (PUB-09). */
@Injectable()
export class ApiMyApplicationsService extends MyApplicationsService {
  private readonly http = inject(HttpClient);

  async mine(): Promise<MyApplicationList> {
    const response = await apiCall(
      this.http.get<MyApplication[]>(`${BASE}/mine`, { observe: 'response' }),
    );
    const applications = response.body ?? [];
    const registered = response.headers.get('x-has-collaborator');
    return {
      applications,
      hasCollaborator: registered === null ? applications.length > 0 : registered === 'true',
    };
  }

  apply(request: ApplicationRequest): Promise<MyApplication> {
    return apiCall(this.http.post<MyApplication>(BASE, request));
  }

  details(): Promise<CollaboratorDetails> {
    return apiCall(this.http.get<CollaboratorDetails>(`${BASE}/details`));
  }
}
