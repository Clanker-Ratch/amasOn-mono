import { HttpClient, HttpParams } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  MasterDataFilters,
  MasterDataResource,
  MasterDataService,
  MasterRecord,
  PAGE_SIZE,
} from './master-data.service';

const API_URL = '/api/v1';

@Injectable()
export class ApiMasterDataService extends MasterDataService {
  private readonly http = inject(HttpClient);

  list(resource: MasterDataResource, filters: MasterDataFilters): Promise<MasterRecord[]> {
    let params = new HttpParams().set('limit', PAGE_SIZE).set('offset', filters.offset ?? 0);
    const q = filters.q?.trim();
    if (q) params = params.set('q', q);
    if (filters.includeInactive) params = params.set('include_inactive', true);
    return apiCall(this.http.get<MasterRecord[]>(`${API_URL}/${resource}`, { params }));
  }

  create(resource: MasterDataResource, fields: Record<string, unknown>): Promise<MasterRecord> {
    return apiCall(this.http.post<MasterRecord>(`${API_URL}/${resource}`, fields));
  }

  update(
    resource: MasterDataResource,
    id: number,
    fields: Record<string, unknown>,
  ): Promise<MasterRecord> {
    return apiCall(this.http.patch<MasterRecord>(`${API_URL}/${resource}/${id}`, fields));
  }

  async deactivate(resource: MasterDataResource, id: number): Promise<void> {
    await apiCall(this.http.delete<void>(`${API_URL}/${resource}/${id}`));
  }
}
