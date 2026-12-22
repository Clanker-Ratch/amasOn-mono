import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { OrderRow } from '../reports/reports.service';
import {
  CustomerChoice,
  ManualOrder,
  OrdersService,
  PlacedOrder,
  ProductChoice,
} from './orders.service';

@Injectable()
export class ApiOrdersService extends OrdersService {
  private readonly http = inject(HttpClient);

  customers(query: string): Promise<CustomerChoice[]> {
    return apiCall(
      this.http.get<CustomerChoice[]>('/api/v1/orders/customers', {
        params: { q: query.trim() },
      }),
    );
  }

  /** The store catalogue: what is on sale, with its seller. */
  products(query: string): Promise<ProductChoice[]> {
    const q = query.trim();
    return apiCall(
      this.http.get<ProductChoice[]>('/api/v1/store/products', { params: q ? { q } : {} }),
    );
  }

  updatePoints(id: number, origin: number | null, destination: number | null): Promise<OrderRow> {
    return apiCall(
      this.http.patch<OrderRow>(`/api/v1/orders/${id}`, {
        origin_pickup_point_id: origin,
        destination_pickup_point_id: destination,
      }),
    );
  }

  place(order: ManualOrder): Promise<PlacedOrder> {
    return apiCall(this.http.post<PlacedOrder>('/api/v1/orders/manual', order));
  }
}
