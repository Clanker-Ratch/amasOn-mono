import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../api/api-error';
import {
  NewProduct,
  ProductChanges,
  SellerProduct,
  SellerProductsService,
} from './seller-products.service';

const BASE = '/api/v1/seller/products';

/** The seller's products through `/api/v1/seller/products` (SEL-01). */
@Injectable()
export class ApiSellerProductsService extends SellerProductsService {
  private readonly http = inject(HttpClient);

  list(): Promise<SellerProduct[]> {
    return apiCall(this.http.get<SellerProduct[]>(BASE));
  }

  create(product: NewProduct): Promise<SellerProduct> {
    return apiCall(this.http.post<SellerProduct>(BASE, product));
  }

  update(id: number, changes: ProductChanges): Promise<SellerProduct> {
    return apiCall(this.http.patch<SellerProduct>(`${BASE}/${id}`, changes));
  }
}
