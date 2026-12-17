import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { map } from 'rxjs';
import { apiCall } from '../../api/api-error';
import { AlertList, AlertsService } from './alerts.service';

const BASE = '/api/v1/alerts';

/** The alerts through `/api/v1/alerts` (NOT-01). */
@Injectable()
export class ApiAlertsService extends AlertsService {
  private readonly http = inject(HttpClient);

  list(unread = false): Promise<AlertList> {
    const params = unread ? { unread: true } : undefined;
    return apiCall(this.http.get<AlertList>(BASE, { params }));
  }

  markRead(id: number): Promise<void> {
    return apiCall(this.http.post(`${BASE}/${id}/read`, null).pipe(map(() => undefined)));
  }
}
