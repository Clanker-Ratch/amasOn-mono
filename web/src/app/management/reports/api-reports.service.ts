import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { OrderFilters, OrderRow, ReportsService } from './reports.service';

/** The orders of the report through `/api/v1/orders` (INF-04). */
@Injectable()
export class ApiReportsService extends ReportsService {
  private readonly http = inject(HttpClient);

  orders(filters: OrderFilters): Promise<OrderRow[]> {
    // Only the filters that are set, so the API does not get empty ones.
    const params: Record<string, string | number> = {
      limit: filters.limit,
      offset: filters.offset,
    };
    if (filters.customer_id !== undefined) params['customer_id'] = filters.customer_id;
    if (filters.from) params['from'] = filters.from;
    if (filters.before) params['before'] = filters.before;
    return apiCall(this.http.get<OrderRow[]>('/api/v1/orders', { params }));
  }
}
