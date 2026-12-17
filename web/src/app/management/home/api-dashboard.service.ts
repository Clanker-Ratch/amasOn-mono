import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { Dashboard, DashboardService } from './dashboard.service';

/** The daily dashboard through `/api/v1/dashboard/today` (PAN-01). */
@Injectable()
export class ApiDashboardService extends DashboardService {
  private readonly http = inject(HttpClient);

  today(): Promise<Dashboard> {
    return apiCall(this.http.get<Dashboard>('/api/v1/dashboard/today'));
  }
}
