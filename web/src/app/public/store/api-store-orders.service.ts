import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  OrderLineRequest,
  OrderReceipt,
  PlacedOrder,
  StoreOrdersService,
} from './store-orders.service';

/** Store orders through `POST /api/v1/store/orders`, which needs a customer session. */
@Injectable()
export class ApiStoreOrdersService extends StoreOrdersService {
  private readonly http = inject(HttpClient);

  place(lines: readonly OrderLineRequest[]): Promise<PlacedOrder> {
    return apiCall(this.http.post<PlacedOrder>('/api/v1/store/orders', { lines }));
  }

  async paymentLink(orderId: number): Promise<string> {
    const result = await apiCall(
      this.http.post<{ url: string }>(`/api/v1/store/orders/${orderId}/payment-link`, null),
    );
    return result.url;
  }

  receipt(orderId: number): Promise<OrderReceipt> {
    return apiCall(this.http.get<OrderReceipt>(`/api/v1/store/orders/${orderId}`));
  }
}
