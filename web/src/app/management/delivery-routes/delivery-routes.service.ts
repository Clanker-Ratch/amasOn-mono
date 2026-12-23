import { ShipmentStatus } from '../shipments/shipments.service';

/**
 * The warehouse and the routes of the day (RUT-04), in the shape of
 * `POST /warehouse/scan`, `POST /warehouse/shipments/{id}/assignment`,
 * `/routes` and `GET /vehicles` in `docs/specification.md`. Components depend
 * on this class only; `app.config.ts` decides which implementation runs.
 */
export abstract class DeliveryRoutesService {
  /**
   * The shipment of a scanned QR code and the vehicle proposed for it. A
   * `paid` parcel is received in the warehouse by the scan.
   * Rejects with `UnknownQrCodeError` when no shipment has that code.
   */
  abstract scan(qrCode: string): Promise<ScanResult>;

  /**
   * Puts the shipment in the vehicle and moves it to `assigned`. The API
   * answers 409 when the vehicle is out of service or the parcel does not fit.
   */
  abstract assign(shipmentId: number, vehicleId: number): Promise<Assignment>;

  /** The routes of today (Europe/Madrid), one per vehicle. */
  abstract routes(): Promise<DeliveryRoute[]>;

  /** Proposes today's routes from the parcels assigned to each vehicle. */
  abstract propose(): Promise<DeliveryRoute[]>;

  /** Sets the order of every stop of a proposed route. */
  abstract reorder(routeId: number, stopIds: readonly number[]): Promise<DeliveryRoute>;

  /** Confirms a proposed route, so its driver can start it. */
  abstract confirm(routeId: number): Promise<DeliveryRoute>;

  /** Every vehicle in the fleet except the decommissioned ones. */
  abstract vehicles(): Promise<Vehicle[]>;

  /** Makes a vehicle available for routes or takes it out of them (FLT-05). */
  abstract setAvailable(vehicleId: number, available: boolean): Promise<Vehicle>;
}

export interface VehicleChoice {
  readonly id: number;
  readonly plate_number: string;
  /** Such as `van` or `motorbike`. */
  readonly type: string;
}

export interface ScanResult {
  readonly shipment: {
    readonly id: number;
    readonly tracking_code: string;
    readonly status: ShipmentStatus;
    readonly weight_grams: number;
    readonly recipient_city: string;
    /** The vehicle it was already assigned to, if any. */
    readonly assigned_vehicle_id: number | null;
  };
  /** Whether this scan received the parcel in the warehouse: it was `paid` until now. */
  readonly received: boolean;
  /** What the screen shows in large type; null when no vehicle can take the parcel. */
  readonly suggested_vehicle: VehicleChoice | null;
  /** The other vehicles that can take it, best first. */
  readonly alternatives: readonly VehicleChoice[];
}

export interface Assignment {
  readonly shipment_id: number;
  readonly status: ShipmentStatus;
  readonly vehicle: VehicleChoice;
}

export type RouteStatus = 'proposed' | 'confirmed' | 'in_progress' | 'closed';

export interface DeliveryRoute {
  readonly id: number;
  readonly status: RouteStatus;
  /** `YYYY-MM-DD`. */
  readonly date: string;
  readonly vehicle: { readonly id: number; readonly plate_number: string };
  readonly driver: { readonly id: number; readonly name: string; readonly email: string };
  /** In delivery order. */
  readonly stops: readonly RouteStop[];
}

export interface RouteStop {
  readonly id: number;
  readonly order: number;
  /** `delivery`, `pickup` or `pickup_point`. */
  readonly type: string;
  readonly status: string;
  readonly shipment_id: number | null;
  readonly tracking_code: string | null;
  readonly name: string | null;
  readonly address: string | null;
  readonly city: string | null;
}

export type VehicleStatus = 'active' | 'broken_down' | 'in_workshop';

export interface Vehicle {
  readonly id: number;
  readonly plate_number: string;
  readonly type: string;
  /** The base it belongs to; null on a vehicle saved before bases existed. */
  readonly warehouse_id: number | null;
  readonly max_load_kg: number;
  /** Only `active` vehicles are available for routes. */
  readonly status: VehicleStatus;
}

export const ROUTE_STATUS_LABELS: Readonly<Record<RouteStatus, string>> = {
  proposed: $localize`Proposed`,
  confirmed: $localize`Confirmed`,
  in_progress: $localize`On the road`,
  closed: $localize`Closed`,
};

export const VEHICLE_STATUS_LABELS: Readonly<Record<VehicleStatus, string>> = {
  active: $localize`Available`,
  broken_down: $localize`Not available (broken down)`,
  in_workshop: $localize`Not available (in the workshop)`,
};

export class UnknownQrCodeError extends Error {
  constructor() {
    super($localize`No shipment has this QR code.`);
    this.name = 'UnknownQrCodeError';
  }
}

/** The stop ids after moving one stop a place up (-1) or down (+1). */
export function moveStop(stops: readonly RouteStop[], index: number, step: -1 | 1): number[] {
  const ids = stops.map((stop) => stop.id);
  const target = index + step;
  if (target < 0 || target >= ids.length) return ids;
  [ids[index], ids[target]] = [ids[target], ids[index]];
  return ids;
}
