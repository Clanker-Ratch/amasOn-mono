import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../api/api-error';
import {
  AccountService,
  CustomerInvoice,
  CustomerOrder,
  CustomerProfile,
  ProfileChanges,
} from './account.service';

const URL = '/api/v1/account';

/** The account through the API; every route needs a customer session. */
@Injectable()
export class ApiAccountService extends AccountService {
  private readonly http = inject(HttpClient);

  orders(): Promise<CustomerOrder[]> {
    return apiCall(this.http.get<CustomerOrder[]>(`${URL}/orders`));
  }

  invoices(): Promise<CustomerInvoice[]> {
    return apiCall(this.http.get<CustomerInvoice[]>(`${URL}/invoices`));
  }

  invoicePdf(id: number): Promise<Blob> {
    return apiCall(this.http.get(`${URL}/invoices/${id}/pdf`, { responseType: 'blob' }));
  }

  profile(): Promise<CustomerProfile> {
    return apiCall(this.http.get<CustomerProfile>(`${URL}/profile`));
  }

  saveProfile(changes: ProfileChanges): Promise<CustomerProfile> {
    return apiCall(this.http.put<CustomerProfile>(`${URL}/profile`, changes));
  }
}
