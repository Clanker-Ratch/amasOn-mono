import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../api/api-error';
import {
  PayoutFilters,
  Sale,
  SaleFilters,
  SellerAgreement,
  SellerPanelService,
  SellerPayouts,
} from './seller-panel.service';

const BASE = '/api/v1/seller';

/** The seller's sales, payouts and agreement through `/api/v1/seller/*` (SEL-02). */
@Injectable()
export class ApiSellerPanelService extends SellerPanelService {
  private readonly http = inject(HttpClient);

  sales(filters: SaleFilters): Promise<Sale[]> {
    return apiCall(this.http.get<Sale[]>(`${BASE}/sales`, { params: query(filters) }));
  }

  payouts(filters: PayoutFilters): Promise<SellerPayouts> {
    return apiCall(this.http.get<SellerPayouts>(`${BASE}/payouts`, { params: query(filters) }));
  }

  agreement(): Promise<SellerAgreement> {
    return apiCall(this.http.get<SellerAgreement>(`${BASE}/agreement`));
  }
}

/** Only the filters that are set, so the API does not get empty ones. */
function query(filters: SaleFilters | PayoutFilters): Record<string, string | number> {
  const params: Record<string, string | number> = {
    limit: filters.limit,
    offset: filters.offset,
  };
  if (filters.from) params['from'] = filters.from;
  if (filters.before) params['before'] = filters.before;
  return params;
}
