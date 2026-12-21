import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../api/api-error';
import { Receipt } from '../receipt/receipt';

const ROUTE_URL = '/api/v1/driver/todays-route';

/** The driver's route of today, as `GET /driver/todays-route` returns it. */
export interface DriverRoute {
  readonly id: number;
  /** `confirmed` until the driver starts it. */
  readonly status: 'confirmed' | 'in_progress';
  /** Plate number, which names the vehicle on the tracking map. */
  readonly vehicle: string;
  /** In the order the driver must follow. */
  readonly stops: readonly RouteStop[];
}

export interface RouteStop {
  readonly id: number;
  readonly order: number;
  /** `pickup` collects a return; `pickup_point` leaves a parcel at a shop. */
  readonly type: 'delivery' | 'pickup' | 'pickup_point';
  readonly status: 'pending' | 'done' | 'failed';
  readonly name: string | null;
  readonly address: string | null;
  readonly postal_code: string | null;
  readonly city: string | null;
  readonly phone: string | null;
  /** Text of the parcel's QR code; null when the stop has no parcel. */
  readonly qr_code: string | null;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly estimated_time: string | null;
}

export type FailureReason = 'absent' | 'wrong_address' | 'refused';

/**
 * How a stop ends. A parcel handed to its customer also carries the
 * receiver's ID and signature (APP-03).
 */
export type StopClosing =
  | { readonly result: 'done'; readonly qr_code: string | null; readonly receipt?: Receipt }
  | { readonly result: 'failed'; readonly reason: FailureReason };

/** Today's route of the logged-in driver (APP-02). */
@Injectable({ providedIn: 'root' })
export class DriverRouteService {
  private readonly http = inject(HttpClient);

  /** Null while the manager has not confirmed a route for today. */
  today(): Promise<DriverRoute | null> {
    return apiCall(this.http.get<DriverRoute | null>(ROUTE_URL));
  }

  /** Starts the route. The API checks the scanned parcels again. */
  start(scanned: readonly string[]): Promise<DriverRoute> {
    return apiCall(this.http.post<DriverRoute>(`${ROUTE_URL}/start`, { scanned }));
  }

  /** Closes the current stop, done or not. The API checks the parcel again. */
  close(stopId: number, closing: StopClosing): Promise<DriverRoute> {
    return apiCall(this.http.post<DriverRoute>(`${ROUTE_URL}/stops/${stopId}/close`, closing));
  }
}
