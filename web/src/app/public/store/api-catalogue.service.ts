import { HttpClient, HttpParams } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
import { CatalogueProduct, CatalogueQuery, CatalogueService, Category } from './catalogue.service';

/** A product as the API sends it: categories do not exist in the database yet. */
type ApiProduct = Omit<CatalogueProduct, 'category'>;

/**
 * The store catalogue through the public endpoints of MKT-04, which need no
 * login: `GET /api/v1/store/products?q=` and `GET /api/v1/store/products/{id}`.
 * The database has no featured flag or categories yet, so the home shows no
 * featured products, no categories are offered and a category in the address
 * is not sent (the API rejects it).
 */
@Injectable()
export class ApiCatalogueService extends CatalogueService {
  private readonly http = inject(HttpClient);

  featured(): Promise<CatalogueProduct[]> {
    return Promise.resolve([]);
  }

  async search(query: CatalogueQuery): Promise<CatalogueProduct[]> {
    const text = query.text?.trim();
    const params = text ? new HttpParams().set('q', text) : undefined;
    const products = await apiCall(
      this.http.get<ApiProduct[]>('/api/v1/store/products', { params }),
    );
    return products.map(withoutCategory);
  }

  categories(): Promise<Category[]> {
    return Promise.resolve([]);
  }

  async product(id: number): Promise<CatalogueProduct | null> {
    try {
      return withoutCategory(
        await apiCall(this.http.get<ApiProduct>(`/api/v1/store/products/${id}`)),
      );
    } catch (error) {
      // The API answers 404 both when the product does not exist and when it is no longer for sale.
      if (hasStatus(error, 404)) return null;
      throw error;
    }
  }
}

function withoutCategory(product: ApiProduct): CatalogueProduct {
  return { ...product, category: null };
}
