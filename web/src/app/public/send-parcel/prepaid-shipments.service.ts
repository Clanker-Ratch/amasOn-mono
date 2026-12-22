import { Rate, ShipmentType } from '../../management/shipments/shipments.service';

/**
 * Prepaid shipments of a logged-in customer (ENV-05, "Send a parcel" in the
 * specification): quote, prepayment with a pickup point and receipt.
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

export interface PrepaidRequest extends PrepaidParcel {
  readonly sender_name: string;
  readonly sender_address: string;
  readonly recipient_name: string;
  readonly recipient_phone: string | null;
  readonly recipient_email: string | null;
  readonly recipient_address: string;
  readonly recipient_postal_code: string;
  readonly recipient_city: string;
  readonly pickup_point_id: number;
}

export interface Prepayment {
  readonly tracking_code: string;
  readonly amount_cents: number;
  readonly pickup_point_id: number;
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
  /** The code the customer shows at the pickup point: the shipment's QR code. */
  readonly drop_off_code: string;
  /** `awaiting_drop_off` until the point receives the parcel, then the shipment status. */
  readonly status: string;
  readonly amount_cents: number;
  readonly paid_at: string;
  readonly recipient_city: string;
  readonly pickup_point: {
    readonly name: string;
    readonly address: string;
    readonly postal_code: string;
    readonly city: string;
  };
}
