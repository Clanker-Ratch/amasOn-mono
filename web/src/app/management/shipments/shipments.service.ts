import { ShipmentStatus } from '../../preview/shipment-store';

export { STATUS_LABELS } from '../../preview/shipment-store';
export type { ShipmentStatus } from '../../preview/shipment-store';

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

  /** Newest first; only the given status when there is one. */
  abstract list(status?: ShipmentStatus): Promise<ShipmentSummary[]>;

  /** Rejects with `ShipmentNotFoundError` if it does not exist. */
  abstract shipment(id: number): Promise<Shipment>;

  /**
   * Registers a shipment (`POST /shipments`). The API picks the rate and the
   * price again; the web only shows them in advance.
   */
  abstract create(shipment: NewShipment): Promise<Shipment>;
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

export interface NewShipment extends Parcel {
  readonly customer_id: number;
  readonly sender_name: string;
  readonly sender_address: string;
  readonly recipient_name: string;
  readonly recipient_phone: string;
  readonly recipient_email: string | null;
  readonly recipient_address: string;
  readonly recipient_postal_code: string;
  readonly recipient_city: string;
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
  extends ShipmentSummary, Omit<NewShipment, 'customer_id' | 'recipient_city'> {
  /** Text the QR code holds; the warehouse scanners read it. */
  readonly qr_code: string;
  readonly rate: Rate;
  readonly amount_cents: number;
  /** Oldest first. */
  readonly history: readonly StatusChange[];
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
    super('This shipment does not exist.');
    this.name = 'ShipmentNotFoundError';
  }
}

/**
 * The customer list asks for `customers.manage`, which belongs to another
 * department than shipments, so a logistics user may not be able to read it.
 */
export class CustomersNotAllowedError extends Error {
  constructor() {
    super('You cannot see the customer list.');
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
