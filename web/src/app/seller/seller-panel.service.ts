/**
 * The seller's sales, payouts and agreement (SEL-02): `GET /api/v1/seller/sales`,
 * `/seller/payouts` and `/seller/agreement` in `docs/specification.md`.
 * Components depend on this class only; `app.config.ts` decides which
 * implementation runs. Amounts are in cents.
 */
export abstract class SellerPanelService {
  /** One page of the seller's sale lines, newest order first. */
  abstract sales(filters: SaleFilters): Promise<Sale[]>;
  /** What the seller is owed and one page of the payouts made to it. */
  abstract payouts(filters: PayoutFilters): Promise<SellerPayouts>;
  /** The agreement that matters now. Rejects with a 404 if the seller never had one. */
  abstract agreement(): Promise<SellerAgreement>;
}

interface Page {
  readonly limit: number;
  readonly offset: number;
}

export interface SaleFilters extends Page {
  /** `YYYY-MM-DD` order dates; `from` is included and `before` is not. */
  readonly from?: string;
  readonly before?: string;
}

export interface PayoutFilters extends Page {
  /** ISO 8601 with an offset; `from` is included and `before` is not. */
  readonly from?: string;
  readonly before?: string;
}

export interface Sale {
  readonly line_id: number;
  readonly order_number: string;
  /** `YYYY-MM-DD`. */
  readonly order_date: string;
  /** The seller is owed the sale once the order is `delivered`. */
  readonly order_status: string;
  readonly reference: string;
  readonly product_name: string;
  readonly quantity: number;
  readonly unit_price_cents: number;
  readonly sales_cents: number;
  readonly commission_pct: number;
  readonly commission_cents: number;
  /** What the seller receives: sale minus commission. */
  readonly amount_cents: number;
  /** The payout that paid this sale, if any. */
  readonly payout_id: number | null;
}

interface Amounts {
  readonly sales_count: number;
  readonly sales_cents: number;
  readonly commission_cents: number;
  readonly amount_cents: number;
  /** `YYYY-MM-DD`; null when there are no sales. */
  readonly first_sale_date: string | null;
  readonly last_sale_date: string | null;
}

export interface PendingAmount extends Amounts {
  readonly payout_day: number | null;
  /** `YYYY-MM-DD`. */
  readonly next_payout_date: string | null;
}

export interface SellerPayout extends Amounts {
  readonly id: number;
  readonly paid_at: string;
  readonly transfer_reference: string;
}

export interface SellerPayouts {
  readonly pending: PendingAmount;
  readonly payouts: SellerPayout[];
}

export interface NegotiationStep {
  readonly sequence: number;
  readonly proposed_by: 'amason' | 'collaborator';
  readonly commission_pct: number;
  readonly payout_day: number;
  readonly start_date: string;
  readonly comment: string | null;
}

export interface SellerAgreement {
  readonly id: number;
  readonly status: 'negotiating' | 'agreed' | 'rejected' | 'suspended' | 'terminated';
  /** Whether it lets the seller sell today. */
  readonly in_force: boolean;
  readonly commission_pct: number | null;
  readonly payout_day: number | null;
  readonly start_date: string | null;
  readonly end_date: string | null;
  readonly status_reason: string | null;
  readonly contract_document_id: number | null;
  readonly steps: NegotiationStep[];
}
