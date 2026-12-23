import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
import {
  CustomerShipment,
  PrepaidParcel,
  PrepaidRequest,
  PrepaidShipmentsService,
  Prepayment,
  Quote,
  Receipt,
} from './prepaid-shipments.service';

const URL = '/api/v1/shipments/prepaid';

/** Prepaid shipments through the API; every route needs a customer session. */
@Injectable()
export class ApiPrepaidShipmentsService extends PrepaidShipmentsService {
  private readonly http = inject(HttpClient);

  quote(parcel: PrepaidParcel): Promise<Quote> {
    return apiCall(this.http.post<Quote>(`${URL}/quote`, parcel));
  }

  prepay(request: PrepaidRequest): Promise<Prepayment> {
    return apiCall(this.http.post<Prepayment>(URL, request));
  }

  mine(): Promise<CustomerShipment[]> {
    return apiCall(this.http.get<CustomerShipment[]>('/api/v1/account/shipments'));
  }

  async receipt(trackingCode: string): Promise<Receipt | null> {
    try {
      return await apiCall(
        this.http.get<Receipt>(`${URL}/${encodeURIComponent(trackingCode)}/receipt`),
      );
    } catch (error) {
      if (hasStatus(error, 409)) return null;
      throw error;
    }
  }
}
