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
}
