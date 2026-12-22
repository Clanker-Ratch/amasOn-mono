import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  BillableOrder,
  BillingForm,
  BillingKind,
  BillingService,
  IssuedDocuments,
} from './billing.service';

const ROUTES: Record<BillingKind, string> = {
  invoice: '/api/v1/invoices',
  delivery_note: '/api/v1/delivery-notes',
};

@Injectable()
export class ApiBillingService extends BillingService {
  private readonly http = inject(HttpClient);

  issue(kind: BillingKind, form: BillingForm): Promise<IssuedDocuments> {
    return apiCall(this.http.post<IssuedDocuments>(ROUTES[kind], form));
  }

  // Both lists need `orders.manage`, which administration holds with `billing.issue`.
  async ordersOf(taxId: string): Promise<BillableOrder[]> {
    const wanted = taxId.trim().toUpperCase();
    const customers = await apiCall(
      this.http.get<{ id: number; tax_id: string }[]>('/api/v1/orders/customers', {
        params: { q: wanted },
      }),
    );
    const customer = customers.find((found) => found.tax_id.toUpperCase() === wanted);
    if (!customer) return [];
    const orders = await apiCall(
      this.http.get<(BillableOrder & { status: string; delivery_note_id: number | null })[]>(
        '/api/v1/orders',
        { params: { customer_id: customer.id, limit: 100 } },
      ),
    );
    return orders.filter(
      (order) => order.status !== 'cancelled' && order.delivery_note_id === null,
    );
  }
}
