import { ShipmentPlaces } from './shipment-places';

/** Shipment states proposed in the technical specification. */
export type ShipmentStatus =
  | 'registered'
  | 'paid'
  | 'in_warehouse'
  | 'assigned'
  | 'out_for_delivery'
  | 'delivered'
  | 'at_pickup_point'
  | 'cancelled'
  | 'incident';

export const STATUS_LABELS: Record<ShipmentStatus, string> = {
  registered: $localize`Registered`,
  paid: $localize`Paid`,
  in_warehouse: $localize`In the warehouse`,
  assigned: $localize`Assigned to a van`,
  out_for_delivery: $localize`Out for delivery`,
  delivered: $localize`Delivered`,
  at_pickup_point: $localize`At a pickup point`,
  cancelled: $localize`Cancelled`,
  incident: $localize`Incident`,
};

/**
 * Shipments (ENV-01, ENV-02), in the shape of the `rate`, `shipment` and
 * `shipment_history` tables in `docs/data-model.md` and the
 * `/api/v1/shipments` routes in `docs/specification.md`. Components depend on
 * this class only; `app.config.ts` decides which implementation runs.
 */
export abstract class ShipmentsService {
  /** Active rates, configured from administration. */
  abstract rates(): Promise<Rate[]>;

  /**
   * Customer companies a shipment can belong to. Comes from MAE-01. Rejects
   * with `CustomersNotAllowedError` if the user may not read them.
   */
  abstract customers(): Promise<Customer[]>;

  /** Newest first; only the shipments that match the filter when there is one. */
  abstract list(filter?: ShipmentFilter): Promise<ShipmentSummary[]>;

  /** Rejects with `ShipmentNotFoundError` if it does not exist. */
  abstract shipment(id: number): Promise<Shipment>;

  /**
   * Registers a shipment (`POST /shipments`). The API picks the rate and the
   * price again; the web only shows them in advance.
   */
  abstract create(shipment: NewShipment): Promise<Shipment>;

  /**
   * Moves a shipment to another status (`PATCH /shipments/{id}/status`) and
   * returns it updated. The comment goes to its status history.
   */
  abstract changeStatus(id: number, status: ShipmentStatus, comment?: string): Promise<Shipment>;
}

/** The statuses logistics sets by hand; the scans of the routes set the others. */
export const MANUAL_STATUSES = ['paid', 'in_warehouse', 'incident', 'cancelled'] as const;

export type ManualStatus = (typeof MANUAL_STATUSES)[number];

/**
 * The changes the detail page offers: the ones the API allows now. A prepaid
 * shipment is only `paid` when its payment arrives. The shipment of an order
 * waits for the order: once the order is in logistics it is paid or invoiced,
 * and a shipment left behind (from before #590) can be moved by hand.
 */
export function manualStatuses(
  shipment: Pick<Shipment, 'next_statuses' | 'order_id' | 'order_status' | 'payment'>,
): ManualStatus[] {
  const awaitsPayment =
    shipment.payment !== null ||
    (shipment.order_id !== null && shipment.order_status !== 'in_logistics');
  return MANUAL_STATUSES.filter(
    (status) => shipment.next_statuses.includes(status) && !(status === 'paid' && awaitsPayment),
  );
}

/**
 * A prepaid shipment that is `paid` and has a drop-off point is awaiting drop-off
 * until the point receives it (ENV-06). It is not a stored status: the list
 * takes it as a filter, `?status=awaiting_drop_off` (#326).
 */
export const AWAITING_DROP_OFF = 'awaiting_drop_off';

export type ShipmentFilter = ShipmentStatus | typeof AWAITING_DROP_OFF;

/** The options of the list filter: every status, then awaiting drop-off. */
export const FILTER_LABELS: Readonly<Record<ShipmentFilter, string>> = {
  ...STATUS_LABELS,
  [AWAITING_DROP_OFF]: $localize`Awaiting drop-off`,
};

export function isAwaitingDropOff(shipment: Pick<Shipment, 'status' | 'drop_off_point'>): boolean {
  return shipment.status === 'paid' && Boolean(shipment.drop_off_point);
}

export type ShipmentType = 'letter' | 'parcel';

export interface Rate {
  readonly id: number;
  readonly type: ShipmentType;
  readonly name: string;
  readonly max_weight_grams: number;
  readonly max_length_cm: number;
  readonly max_width_cm: number;
  readonly max_height_cm: number;
  readonly price_cents: number;
}

export interface Customer {
  readonly id: number;
  readonly name: string;
}

export interface Parcel {
  readonly type: ShipmentType;
  readonly weight_grams: number;
  readonly length_cm: number;
  readonly width_cm: number;
  readonly height_cm: number;
}

export interface NewShipment extends Parcel, ShipmentPlaces {
  readonly customer_id: number;
  readonly sender_name: string;
  readonly recipient_name: string;
  readonly recipient_phone: string;
  readonly recipient_email: string | null;
}

export interface ShipmentSummary {
  readonly id: number;
  readonly tracking_code: string;
  readonly customer: Customer;
  readonly recipient_name: string;
  readonly recipient_city: string;
  readonly status: ShipmentStatus;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly created_at: string;
}

export interface Shipment
  extends
    ShipmentSummary,
    Omit<
      NewShipment,
      | 'customer_id'
      | 'recipient_city'
      | 'sender_postal_code'
      | 'sender_city'
      | 'drop_off_point_id'
      | 'delivery_point_id'
    > {
  /** Null in the shipments registered before it was asked for. */
  readonly sender_postal_code: string | null;
  readonly sender_city: string | null;
  /** Text the QR code holds; the warehouse scanners read it. */
  readonly qr_code: string;
  readonly rate: Rate;
  readonly amount_cents: number;
  /** The order it belongs to; null for a shipment of its own. */
  readonly order_id: number | null;
  /** Such as `registered` or `in_logistics`; null without an order. */
  readonly order_status: string | null;
  /** The statuses the API lets it move to now. */
  readonly next_statuses: readonly ShipmentStatus[];
  /** Where the sender drops the parcel; null when it is collected or it is not known. */
  readonly drop_off_point: ShipmentPickupPoint | null;
  /** Where the parcel is delivered; null when it goes to the recipient address. */
  readonly pickup_point: ShipmentPickupPoint | null;
  /** 1, 2, 3... inside its pickup point; null without one. */
  readonly point_number: number | null;
  /** The active payment, or else the latest one; null when there is none. */
  readonly payment: ShipmentPayment | null;
  /** Oldest first. */
  readonly history: readonly StatusChange[];
}

export interface ShipmentPickupPoint {
  readonly id: number;
  readonly code: string | null;
  readonly name: string;
  readonly address: string;
  readonly postal_code: string;
  readonly city: string;
}

/** Values of `payment.status` in `docs/data-model.md`. */
export type PaymentStatus = 'pending' | 'collected' | 'failed' | 'refunded';

export const PAYMENT_STATUS_LABELS: Readonly<Record<PaymentStatus, string>> = {
  pending: $localize`Pending`,
  collected: $localize`Paid`,
  failed: $localize`Failed`,
  refunded: $localize`Refunded`,
};

export interface ShipmentPayment {
  readonly status: PaymentStatus;
  readonly method: 'cash' | 'card' | 'redsys' | 'bank_transfer';
  /** ISO 8601 with the Madrid offset; null until it is collected. */
  readonly paid_at: string | null;
}

export interface StatusChange {
  readonly status: ShipmentStatus;
  readonly changed_at: string;
  /** Email of who made the change. */
  readonly changed_by: string;
  /** Left out for departments that may not see the route, such as accounting. */
  readonly location?: string | null;
  readonly comment?: string | null;
}

export class ShipmentNotFoundError extends Error {
  constructor() {
    super($localize`This shipment does not exist.`);
    this.name = 'ShipmentNotFoundError';
  }
}

/**
 * The customer list asks for `customers.manage`, which belongs to another
 * department than shipments, so a logistics user may not be able to read it.
 */
export class CustomersNotAllowedError extends Error {
  constructor() {
    super($localize`You cannot see the customer list.`);
    this.name = 'CustomersNotAllowedError';
  }
}

/** Permission to register shipments. */
export const CREATE_SHIPMENTS_PERMISSION = 'shipments.manage';

/**
 * The cheapest rate of the type that takes the weight and the size, or
 * undefined if none does. The sides are compared from longest to longest, so
 * a parcel fits however it is turned.
 */
export function rateFor(rates: readonly Rate[], parcel: Parcel): Rate | undefined {
  const sides = (values: number[]) => [...values].sort((a, b) => b - a);
  const size = sides([parcel.length_cm, parcel.width_cm, parcel.height_cm]);
  if (parcel.weight_grams <= 0 || size.some((side) => !(side > 0))) return undefined;
  return rates
    .filter((rate) => rate.type === parcel.type && parcel.weight_grams <= rate.max_weight_grams)
    .filter((rate) => {
      const max = sides([rate.max_length_cm, rate.max_width_cm, rate.max_height_cm]);
      return size.every((side, index) => side <= max[index]);
    })
    .sort((a, b) => a.price_cents - b.price_cents)[0];
}

const priceFormat = new Intl.NumberFormat('en-GB', { style: 'currency', currency: 'EUR' });

/** 490 → "€4.90". Amounts travel in cents, as the database stores them. */
export function formatPrice(cents: number): string {
  return priceFormat.format(cents / 100);
}
