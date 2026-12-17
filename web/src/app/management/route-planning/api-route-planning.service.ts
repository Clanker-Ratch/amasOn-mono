import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { PlannedRoute, RoutePlanningService } from './route-planning.service';

/** The routes through `/api/v1/routes` (RUT-02). */
@Injectable()
export class ApiRoutePlanningService extends RoutePlanningService {
  private readonly http = inject(HttpClient);

  routes(date: string): Promise<PlannedRoute[]> {
    return apiCall(this.http.get<PlannedRoute[]>('/api/v1/routes', { params: { date } }));
  }

  propose(date: string): Promise<PlannedRoute[]> {
    return apiCall(
      this.http.post<PlannedRoute[]>('/api/v1/routes/propose', null, { params: { date } }),
    );
  }

  reorder(routeId: number, stopIds: readonly number[]): Promise<PlannedRoute> {
    return apiCall(this.http.patch<PlannedRoute>(`/api/v1/routes/${routeId}`, { stops: stopIds }));
  }

  confirm(routeId: number): Promise<PlannedRoute> {
    return apiCall(
      this.http.patch<PlannedRoute>(`/api/v1/routes/${routeId}`, { status: 'confirmed' }),
    );
  }
}
