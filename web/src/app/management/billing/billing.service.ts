import { DocumentSummary } from '../documents/documents.service';

/** Which document is issued. */
export type BillingKind = 'invoice' | 'delivery_note';

export interface BillingLine {
  readonly description: string;
  readonly quantity: number;
  /** Invoices only. */
  readonly unit_price_cents?: number;
}

/**
 * The form of `POST /api/v1/invoices` and `POST /api/v1/delivery-notes`,
 * filled in by hand. Dates are `YYYY-MM-DD`.
 */
export interface BillingForm {
  /** Delivery notes only: the API numbers invoices itself (F26-0000, F26-0001...). */
  readonly number?: string;
  readonly date: string;
  /** Invoices only; the issue date when missing. */
  readonly due_date?: string;
  readonly customer: { readonly name: string; readonly tax_id: string; readonly address: string };
  /** Delivery notes only: the order it delivers, of the same customer (PED-01). */
  readonly order_id?: number;
  /** Delivery notes only; the customer's address when missing. */
  readonly delivery_address?: string;
  readonly lines: readonly BillingLine[];
  /** VAT percentage, invoices only. */
  readonly tax_rate?: number;
  readonly notes?: string;
}

export interface IssuedDocuments extends DocumentSummary {
  /** Absent when the web is connected to an older API. */
  readonly csv?: DocumentSummary;
}

/** Issues a PDF and CSV in the same billing folder. */
export abstract class BillingService {
  abstract issue(kind: BillingKind, form: BillingForm): Promise<IssuedDocuments>;

  /**
   * The orders a delivery note of the customer with this tax ID can name: not
   * cancelled and without one yet. Empty when no customer has that tax ID.
   */
  abstract ordersOf(taxId: string): Promise<BillableOrder[]>;
}

export interface BillableOrder {
  readonly id: number;
  readonly number: string;
  /** `YYYY-MM-DD`. */
  readonly order_date: string;
  readonly total_cents: number;
}
