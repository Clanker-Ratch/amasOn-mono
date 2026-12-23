/**
 * Orders for the report (INF-04): `GET /api/v1/orders` with its customer and
 * date filters (see `docs/specification.md`). Components depend on this class
 * only; `app.config.ts` decides which implementation runs.
 */
export abstract class ReportsService {
  /** One page of orders, newest first. */
  abstract orders(filters: OrderFilters): Promise<OrderRow[]>;
}

export interface OrderRow {
  readonly id: number;
  readonly number: string;
  readonly customer: { readonly id: number; readonly name: string };
  /** `YYYY-MM-DD`. */
  readonly order_date: string;
  readonly channel: 'phone' | 'email' | 'web';
  readonly status:
    | 'registered'
    | 'in_logistics'
    | 'delivered'
    | 'cancelled'
    | 'returned'
    | 'in_preparation'
    | 'prepared'
    | 'shipped'
    | 'out_for_delivery'
    | 'received'
    | 'problem';
  readonly origin_pickup_point_id?: number | null;
  readonly destination_pickup_point_id?: number | null;
  readonly shipments?: readonly {
    readonly tracking_code: string;
    readonly point_number: number | null;
  }[];
  readonly base_cents: number;
  readonly tax_cents: number;
  readonly total_cents: number;
}

export interface OrderFilters {
  readonly customer_id?: number;
  /** `YYYY-MM-DD`, included. */
  readonly from?: string;
  /** `YYYY-MM-DD`, not included. */
  readonly before?: string;
  readonly limit: number;
  readonly offset: number;
}

/** Orders per request; the API accepts up to 100. */
export const REPORT_PAGE_SIZE = 100;

/** The most orders one export reads, so a very wide filter cannot hang the page. */
export const REPORT_EXPORT_MAX = 5_000;
