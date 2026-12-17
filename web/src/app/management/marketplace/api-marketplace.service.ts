import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  MarketplaceProduct,
  MarketplaceService,
  ProductFilters,
  SellerWithdrawal,
} from './marketplace.service';

/** Marketplace supervision through `/api/v1/marketplace` (MKT-06). */
@Injectable()
export class ApiMarketplaceService extends MarketplaceService {
  private readonly http = inject(HttpClient);

  products(filters: ProductFilters): Promise<MarketplaceProduct[]> {
    // Only the filters that are set, so the API does not get empty ones.
    const params: Record<string, string | number | boolean> = {};
    if (filters.sellerId !== undefined) params['seller_id'] = filters.sellerId;
    if (filters.q?.trim()) params['q'] = filters.q.trim();
    if (filters.active !== undefined) params['active'] = filters.active;
    return apiCall(this.http.get<MarketplaceProduct[]>('/api/v1/marketplace/products', { params }));
  }

  withdrawProduct(id: number, reason?: string): Promise<MarketplaceProduct> {
    return apiCall(
      this.http.post<MarketplaceProduct>(
        `/api/v1/marketplace/products/${id}/withdraw`,
        reason?.trim() ? { reason: reason.trim() } : {},
      ),
    );
  }

  withdrawSeller(sellerId: number, reason: string): Promise<SellerWithdrawal> {
    return apiCall(
      this.http.post<SellerWithdrawal>(`/api/v1/marketplace/sellers/${sellerId}/withdraw`, {
        reason: reason.trim(),
      }),
    );
  }
}
