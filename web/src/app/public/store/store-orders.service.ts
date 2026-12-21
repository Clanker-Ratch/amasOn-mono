/**
 * Orders placed from the store cart (PUB-07). Placing one needs a customer
 * account (PO, December 17). Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class StoreOrdersService {
  /**
   * Creates the order and its shipment, both waiting for the payment. Rejects
   * with the API's code, such as `OUT_OF_STOCK` or `ADDRESS_REQUIRED`.
   */
  abstract place(lines: readonly OrderLineRequest[]): Promise<PlacedOrder>;

  /** Requests the signed Redsys link for the same persisted order. */
  abstract paymentLink(orderId: number): Promise<string>;

  /** Refreshes the order and its payment status using the customer's session. */
  abstract receipt(orderId: number): Promise<OrderReceipt>;
}

export interface OrderLineRequest {
  readonly product_id: number;
  readonly quantity: number;
}

export interface PlacedOrder {
  readonly order: {
    readonly id: number;
    readonly number: string;
    readonly status: string;
    /** The products with VAT. */
    readonly total_cents: number;
  };
  readonly shipment: {
    readonly tracking_code: string;
    /** The shipping price without VAT. */
    readonly amount_cents: number;
  } | null;
  /** The shipping price with its VAT. */
  readonly shipping_cents: number;
  /** Products plus shipping, both with VAT: what the customer pays. */
  readonly total_cents: number;
}

export interface OrderReceipt extends PlacedOrder {
  readonly payment_status: 'pending' | 'collected' | 'failed' | 'refunded' | null;
  readonly payment_matches_total: boolean;
}
