import { OrderRow } from '../reports/reports.service';

/** A customer to place an order for (`GET /api/v1/orders/customers`). */
export interface CustomerChoice {
  readonly id: number;
  readonly name: string;
  readonly tax_id: string | null;
  readonly email: string | null;
  /** Without address, postal code and city the order cannot ship. */
  readonly can_ship: boolean;
}

/** A product on sale, from the store catalogue. */
export interface ProductChoice {
  readonly id: number;
  readonly reference: string;
  readonly name: string;
  readonly price_cents: number;
  readonly vat_rate: number;
  readonly seller: string;
}

/** The body of `POST /api/v1/orders/manual` (PED-03). */
export interface ManualOrder {
  readonly customer_id: number;
  readonly channel: 'phone' | 'email';
  readonly notes?: string;
  readonly origin_pickup_point_id?: number;
  readonly destination_pickup_point_id?: number;
  readonly lines: readonly { readonly product_id: number; readonly quantity: number }[];
}

/** What placing the order did: the order, its shipment and its invoice. */
export interface PlacedOrder {
  readonly order: OrderRow;
  readonly shipment: {
    readonly tracking_code: string;
    readonly amount_cents: number;
    readonly point_number?: number | null;
  };
  readonly invoice: {
    readonly document_id: number;
    readonly name: string;
    readonly total_cents: number;
  };
  /** False when the customer has no email or the mail could not be sent. */
  readonly invoice_emailed: boolean;
}

/**
 * Manual orders: an employee places the order of a customer who calls or
 * writes. Components depend on this class only; `app.config.ts` decides which
 * implementation runs.
 */
export abstract class OrdersService {
  abstract customers(query: string): Promise<CustomerChoice[]>;
  abstract products(query: string): Promise<ProductChoice[]>;
  abstract place(order: ManualOrder): Promise<PlacedOrder>;
  abstract updatePoints(
    id: number,
    origin: number | null,
    destination: number | null,
  ): Promise<OrderRow>;
}
