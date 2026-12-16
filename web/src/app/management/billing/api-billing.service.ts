import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { DocumentSummary } from '../documents/documents.service';
import { BillingForm, BillingKind, BillingService } from './billing.service';

const ROUTES: Record<BillingKind, string> = {
  invoice: '/api/v1/invoices',
  delivery_note: '/api/v1/delivery-notes',
};

@Injectable()
export class ApiBillingService extends BillingService {
  private readonly http = inject(HttpClient);

  issue(kind: BillingKind, form: BillingForm): Promise<DocumentSummary> {
    return apiCall(this.http.post<DocumentSummary>(ROUTES[kind], form));
  }
}
