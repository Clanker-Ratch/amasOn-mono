/**
 * Seller payouts (PAG-04, PAG-05), in the shape of `/api/v1/seller-payouts`
 * in `docs/specification.md`. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class PayoutsService {
  /** One row per seller with sales that can be paid, sale minus commission. */
  abstract pending(): Promise<PendingPayout[]>;

  /**
   * Records that every pending sale of the seller was paid by bank transfer.
   * `amount_cents` is the amount the screen showed: the API answers 409 if it
   * changed in the meantime (`PAYOUT_AMOUNT_CHANGED`), so nobody pays an amount
   * they did not see.
   */
  abstract markPaid(request: MarkPaidRequest): Promise<Payout>;

  /** One page of the payout history, newest first. */
  abstract history(filters: PayoutFilters): Promise<Payout[]>;
}

/** What a seller is owed and for which sales. Amounts are in cents. */
interface PayoutAmounts {
  readonly collaborator_id: number;
  readonly legal_name: string;
  readonly trade_name: string;
  readonly tax_id: string | null;
  readonly sales_count: number;
  readonly sales_cents: number;
  readonly commission_cents: number;
  /** What the seller receives: sales minus commission. */
  readonly amount_cents: number;
  /** `YYYY-MM-DD`. */
  readonly first_sale_date: string;
  readonly last_sale_date: string;
}

export interface PendingPayout extends PayoutAmounts {
  /** Last four digits of the IBAN, when the seller gave one. */
  readonly iban_last4: string | null;
  /** Day of the month of the agreement in force, when it sets one. */
  readonly payout_day: number | null;
}

export interface Payout extends PayoutAmounts {
  readonly id: number;
  /** ISO 8601 with the Madrid offset. */
  readonly paid_at: string;
  readonly transfer_reference: string;
  readonly recorded_by_email: string;
}

export interface MarkPaidRequest {
  readonly collaborator_id: number;
  readonly transfer_reference: string;
  readonly amount_cents: number;
}

export interface PayoutFilters {
  readonly collaborator?: number;
  /** ISO 8601 instant, inclusive. */
  readonly from?: string;
  /** ISO 8601 instant, exclusive. */
  readonly before?: string;
  readonly limit: number;
  readonly offset: number;
}

/** Payouts per page of the history; the API accepts up to 100. */
export const PAYOUT_PAGE_SIZE = 50;

/** The length the API accepts for a transfer reference. */
export const TRANSFER_REFERENCE_MAX = 40;
