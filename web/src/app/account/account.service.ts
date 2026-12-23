/**
 * The customer's orders, invoices and details for *My account* (PUB-03).
 * Components depend on this class only; `app.config.ts` decides which
 * implementation runs.
 */
export abstract class AccountService {
  /** The customer's orders, the newest first. */
  abstract orders(): Promise<CustomerOrder[]>;

  /** The customer's invoices, the newest first. */
  abstract invoices(): Promise<CustomerInvoice[]>;

  abstract invoicePdf(id: number): Promise<Blob>;

  abstract profile(): Promise<CustomerProfile>;

  abstract saveProfile(changes: ProfileChanges): Promise<CustomerProfile>;
}

export interface CustomerOrder {
  readonly id: number;
  readonly number: string;
  readonly date: string;
  /** Only `web` orders have a receipt page. */
  readonly channel: 'web' | 'phone' | 'email';
  readonly status: string;
  readonly total_cents: number;
  readonly tracking_code: string | null;
}

export interface CustomerInvoice {
  /** The ID of the PDF, which the download takes. */
  readonly id: number;
  readonly number: string;
  readonly date: string;
  readonly due_date: string | null;
  readonly total_cents: number;
  readonly order_id: number | null;
  /** Unknown for the invoice of a manual order. */
  readonly status: 'pending' | 'paid' | 'overdue' | 'voided' | null;
}

export interface ProfileChanges {
  readonly name: string;
  readonly last_name: string | null;
  readonly phone: string | null;
}

export interface CustomerProfile extends ProfileChanges {
  readonly email: string;
  readonly tax_id: string;
  readonly type: 'individual' | 'company';
}
