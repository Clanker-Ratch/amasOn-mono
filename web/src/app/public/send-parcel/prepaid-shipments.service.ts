import { ShipmentPlaces } from '../../management/shipments/shipment-places';
import { Rate, ShipmentType } from '../../management/shipments/shipments.service';

/**
 * Prepaid shipments of a logged-in customer (ENV-05, "Send a parcel" in the
 * specification): quote, prepayment with its collection and delivery, and receipt.
 * Components depend on this class only; `app.config.ts` decides which
 * implementation runs.
 */
export abstract class PrepaidShipmentsService {
  /** Rejects with the API's `NO_APPLICABLE_RATE` when no active rate takes the parcel. */
  abstract quote(parcel: PrepaidParcel): Promise<Quote>;

  /** Registers the shipment with a pending Redsys payment. */
  abstract prepay(request: PrepaidRequest): Promise<Prepayment>;

  /**
   * The receipt of one of the customer's shipments. Resolves to null while
   * Redsys has not confirmed the payment (the API answers 409 `PAYMENT_PENDING`).
   */
  abstract receipt(trackingCode: string): Promise<Receipt | null>;

  /** The customer's own shipments, prepaid or not, the newest first. */
  abstract mine(): Promise<CustomerShipment[]>;
}

export interface PrepaidParcel {
  readonly type: ShipmentType;
  readonly weight_grams: number;
  readonly length_cm: number;
  readonly width_cm: number;
  readonly height_cm: number;
}

export interface Quote {
  readonly price_cents: number;
  readonly rate: Rate;
}

export interface PrepaidRequest extends PrepaidParcel, ShipmentPlaces {
  readonly sender_name: string;
  readonly recipient_name: string;
  readonly recipient_phone: string | null;
  readonly recipient_email: string | null;
}

export interface Prepayment {
  readonly tracking_code: string;
  readonly amount_cents: number;
  /** The Redsys sandbox checkout page of this payment. */
  readonly payment_url: string;
}

export interface CustomerShipment {
  readonly tracking_code: string;
  /** `awaiting_drop_off` for a paid parcel the point has not received, or the shipment status. */
  readonly status: string;
  readonly created_at: string;
  readonly recipient_name: string;
  readonly recipient_city: string;
  /** Sent from "Send a parcel", so it has a receipt. */
  readonly prepaid: boolean;
}

export interface Receipt {
  readonly tracking_code: string;
  /** The code the customer shows at the drop-off point or to the driver: the shipment's QR code. */
  readonly drop_off_code: string;
  /** `awaiting_drop_off` until the point receives the parcel, then the shipment status. */
  readonly status: string;
  readonly amount_cents: number;
  readonly paid_at: string;
  readonly recipient_city: string;
  readonly collect_at_sender: boolean;
  /** Where the customer drops the parcel; null when it is collected. */
  readonly drop_off_point: ReceiptPoint | null;
  /** Where it is delivered; null when it goes to the recipient address. */
  readonly delivery_point: ReceiptPoint | null;
}

export interface ReceiptPoint {
  readonly name: string;
  readonly address: string;
  readonly postal_code: string;
  readonly city: string;
}
