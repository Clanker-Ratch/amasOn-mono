import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../api/api-error';
import { Receipt } from '../receipt/receipt';

const BASE_URL = '/api/v1/pickup-point';

/** A parcel waiting at the point, as `GET /pickup-point/parcels` returns it. */
export interface PointParcel {
  readonly id: number;
  readonly tracking_code: string;
  /** Text of the parcel's QR code, the one the point scans. */
  readonly qr_code: string;
  readonly recipient_name: string;
  readonly recipient_phone: string | null;
  /** When it reached the point: ISO 8601 with the Madrid offset. */
  readonly arrived_at: string | null;
}

export interface HandedOver {
  readonly id: number;
  readonly tracking_code: string;
  readonly status: 'delivered';
}

export interface ReceptionMeasurements {
  readonly drop_off_code: string;
  readonly weight_grams: number;
  readonly length_cm: number;
  readonly width_cm: number;
  readonly height_cm: number;
}

export interface ReceptionLabel extends Omit<ReceptionMeasurements, 'drop_off_code'> {
  readonly tracking_code: string;
  readonly qr_code: string;
  readonly recipient_name: string;
  readonly recipient_address: string;
  readonly recipient_postal_code: string;
  readonly recipient_city: string;
  readonly pickup_point: string;
}

export interface ReceptionPriceChanged {
  readonly result: 'price_changed';
  readonly tracking_code: string;
  readonly quoted_cents: number;
  readonly real_cents: number;
  readonly difference_cents: number;
}

export interface ParcelReceived {
  readonly result: 'received';
  readonly tracking_code: string;
  readonly status: 'in_warehouse';
  readonly amount_cents: number;
  readonly extra_payment_cents: number;
  readonly payment_url: string | null;
  readonly refund_cents: number;
  readonly label: ReceptionLabel;
}

export type ReceptionResult =
  | ReceptionPriceChanged
  | ParcelReceived
  | { readonly result: 'declined'; readonly tracking_code: string };

export type ReceptionDecision =
  | { readonly customer_agrees: false }
  | { readonly customer_agrees: true; readonly accepted_price_cents: number };

/** The caller's own pickup point (PTO-01): its parcels and their handover. */
@Injectable({ providedIn: 'root' })
export class PickupPointService {
  private readonly http = inject(HttpClient);

  /** The oldest first. */
  parcels(): Promise<PointParcel[]> {
    return apiCall(this.http.get<PointParcel[]>(`${BASE_URL}/parcels`));
  }

  /** Moves the shipment to `delivered`. The API checks the code is one of the point's. */
  /** The receiver shows a DNI or NIE and signs (APP-03). */
  handover(qrCode: string, receipt: Receipt): Promise<HandedOver> {
    return apiCall(
      this.http.post<HandedOver>(`${BASE_URL}/handover`, { qr_code: qrCode, receipt }),
    );
  }

  receive(
    measurements: ReceptionMeasurements,
    decision?: ReceptionDecision,
  ): Promise<ReceptionResult> {
    return apiCall(
      this.http.post<ReceptionResult>(`${BASE_URL}/receive`, { ...measurements, ...decision }),
    );
  }
}
