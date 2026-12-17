import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { OrderLineRequest, PlacedOrder, StoreOrdersService } from './store-orders.service';

/** Store orders through `POST /api/v1/store/orders`, which needs a customer session. */
@Injectable()
export class ApiStoreOrdersService extends StoreOrdersService {
  private readonly http = inject(HttpClient);

  place(lines: readonly OrderLineRequest[]): Promise<PlacedOrder> {
    return apiCall(this.http.post<PlacedOrder>('/api/v1/store/orders', { lines }));
  }
}
