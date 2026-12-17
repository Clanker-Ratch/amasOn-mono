import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../api/api-error';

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

/** The caller's own pickup point (PTO-01): its parcels and their handover. */
@Injectable({ providedIn: 'root' })
export class PickupPointService {
  private readonly http = inject(HttpClient);

  /** The oldest first. */
  parcels(): Promise<PointParcel[]> {
    return apiCall(this.http.get<PointParcel[]>(`${BASE_URL}/parcels`));
  }

  /** Moves the shipment to `delivered`. The API checks the code is one of the point's. */
  handover(qrCode: string): Promise<HandedOver> {
    return apiCall(this.http.post<HandedOver>(`${BASE_URL}/handover`, { qr_code: qrCode }));
  }
}
