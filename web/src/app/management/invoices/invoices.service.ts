import { IssuedDocuments } from '../billing/billing.service';

/** The status `v_invoice` works out. */
export type InvoiceStatus = 'pending' | 'paid' | 'overdue' | 'voided';

/** A delivery note that no invoice groups yet. */
export interface UnbilledNote {
  readonly id: number;
  readonly number: string;
  readonly order_id: number;
  readonly order_number: string;
  /** `YYYY-MM-DD`. */
  readonly delivery_date: string | null;
  readonly total_cents: number;
}

export interface InvoiceRow {
  readonly id: number;
  readonly number: string;
  readonly customer_id: number;
  readonly customer_name: string;
  readonly issue_date: string;
  readonly due_date: string;
  readonly total_cents: number;
  readonly status: InvoiceStatus;
  readonly delivery_notes: number;
}

/** `POST /api/v1/invoices/from-delivery-notes`. Dates are `YYYY-MM-DD`. */
export interface GroupedInvoice {
  readonly number: string;
  readonly date: string;
  readonly due_date?: string;
  readonly customer_id: number;
  readonly delivery_note_ids: readonly number[];
  readonly installments?: number;
  readonly notes?: string;
}

/** One invoice for several delivery notes of a customer (PED-02). */
export abstract class InvoicesService {
  abstract unbilled(customerId: number): Promise<UnbilledNote[]>;
  abstract issue(invoice: GroupedInvoice): Promise<IssuedDocuments>;
  abstract list(status?: InvoiceStatus): Promise<InvoiceRow[]>;
}
