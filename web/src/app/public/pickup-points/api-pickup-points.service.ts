import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { PickupPoint, PickupPointsService } from './pickup-points.service';

/**
 * Active pickup points through `GET /api/v1/public/pickup-points`, which needs
 * no login. The API already leaves out disabled points.
 */
@Injectable()
export class ApiPickupPointsService extends PickupPointsService {
  private readonly http = inject(HttpClient);

  active(): Promise<PickupPoint[]> {
    return apiCall(this.http.get<PickupPoint[]>('/api/v1/public/pickup-points'));
  }
}
