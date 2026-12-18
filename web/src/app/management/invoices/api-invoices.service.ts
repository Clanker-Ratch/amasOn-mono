import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { IssuedDocuments } from '../billing/billing.service';
import {
  GroupedInvoice,
  InvoiceRow,
  InvoiceStatus,
  InvoicesService,
  UnbilledNote,
} from './invoices.service';

@Injectable()
export class ApiInvoicesService extends InvoicesService {
  private readonly http = inject(HttpClient);

  unbilled(customerId: number): Promise<UnbilledNote[]> {
    return apiCall(
      this.http.get<UnbilledNote[]>('/api/v1/delivery-notes/unbilled', {
        params: { customer_id: customerId },
      }),
    );
  }

  issue(invoice: GroupedInvoice): Promise<IssuedDocuments> {
    return apiCall(
      this.http.post<IssuedDocuments>('/api/v1/invoices/from-delivery-notes', invoice),
    );
  }

  list(status?: InvoiceStatus): Promise<InvoiceRow[]> {
    return apiCall(
      this.http.get<InvoiceRow[]>('/api/v1/invoices', { params: status ? { status } : {} }),
    );
  }
}
