import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  MarkPaidRequest,
  Payout,
  PayoutFilters,
  PayoutsService,
  PendingPayout,
} from './payouts.service';

/** Seller payouts through `/api/v1/seller-payouts` (PAG-04). */
@Injectable()
export class ApiPayoutsService extends PayoutsService {
  private readonly http = inject(HttpClient);

  pending(): Promise<PendingPayout[]> {
    return apiCall(this.http.get<PendingPayout[]>('/api/v1/seller-payouts/pending'));
  }

  markPaid(request: MarkPaidRequest): Promise<Payout> {
    return apiCall(this.http.post<Payout>('/api/v1/seller-payouts', request));
  }

  history(filters: PayoutFilters): Promise<Payout[]> {
    // Only the filters that are set, so the API does not get empty ones.
    const params: Record<string, string | number> = {
      limit: filters.limit,
      offset: filters.offset,
    };
    if (filters.collaborator !== undefined) params['collaborator'] = filters.collaborator;
    if (filters.from) params['from'] = filters.from;
    if (filters.before) params['before'] = filters.before;
    return apiCall(this.http.get<Payout[]>('/api/v1/seller-payouts', { params }));
  }
}
