import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  CustomerAddress,
  NewAddress,
  OrderLineRequest,
  PlacedOrder,
  StoreOrdersService,
} from './store-orders.service';

/**
 * Store orders through `POST /api/v1/store/orders` and the customer's address
 * through `/api/v1/account/address`, both with a customer session.
 */
const ADDRESS = '/api/v1/account/address';

@Injectable()
export class ApiStoreOrdersService extends StoreOrdersService {
  private readonly http = inject(HttpClient);

  place(lines: readonly OrderLineRequest[]): Promise<PlacedOrder> {
    return apiCall(this.http.post<PlacedOrder>('/api/v1/store/orders', { lines }));
  }

  address(): Promise<CustomerAddress> {
    return apiCall(this.http.get<CustomerAddress>(ADDRESS));
  }

  saveAddress(address: NewAddress): Promise<CustomerAddress> {
    return apiCall(this.http.put<CustomerAddress>(ADDRESS, address));
  }
}
