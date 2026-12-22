/**
 * Marketplace supervision by administration (MKT-06), in the shape of the
 * `/api/v1/marketplace` routes in `docs/specification.md`. Components depend
 * on this class only; `app.config.ts` decides which implementation runs.
 */
export abstract class MarketplaceService {
  /** Products of every seller that match the filters, grouped by seller. */
  abstract products(filters: ProductFilters): Promise<MarketplaceProduct[]>;

  /** Takes one product off the marketplace and returns it as it is now. */
  abstract withdrawProduct(id: number, reason?: string): Promise<MarketplaceProduct>;

  /**
   * Withdraws a seller's permission to sell: suspends its agreement in force
   * and takes all its products off the marketplace. A reason is required.
   */
  abstract withdrawSeller(sellerId: number, reason: string): Promise<SellerWithdrawal>;
}

export interface ProductFilters {
  readonly sellerId?: number;
  /** Product name or reference, or seller name or tax ID. */
  readonly q?: string;
  /** Only products on the marketplace (`true`) or withdrawn (`false`). */
  readonly active?: boolean;
}

export type AgreementStatus = 'agreed' | 'suspended';

export interface MarketplaceSeller {
  readonly id: number;
  readonly name: string;
  readonly tax_id: string | null;
  readonly agreement_status: AgreementStatus | null;
}

export interface MarketplaceProduct {
  readonly id: number;
  readonly reference: string;
  readonly name: string;
  readonly price_cents: number | null;
  readonly stock: number | null;
  readonly active: boolean;
  readonly seller: MarketplaceSeller;
}

export interface SellerWithdrawal {
  readonly seller_id: number;
  readonly agreement_id: number;
  readonly agreement_status: 'suspended';
  readonly withdrawn_product_ids: readonly number[];
}

/** Longest reason the API accepts. */
export const MAX_REASON = 255;
