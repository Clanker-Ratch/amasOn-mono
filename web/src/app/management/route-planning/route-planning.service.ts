/**
 * The day's routes, in the shape of `/api/v1/routes` in
 * `docs/specification.md` (RUT-02). Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class RoutePlanningService {
  /** The open routes of a day (`YYYY-MM-DD`), proposed or confirmed. */
  abstract routes(date: string): Promise<PlannedRoute[]>;

  /**
   * Builds the proposed route of every vehicle with parcels and returns all
   * the day's routes. Proposed routes are recalculated, confirmed ones kept.
   */
  abstract propose(date: string): Promise<PlannedRoute[]>;

  /** Gives the stops of a proposed route a new order: every stop id, once. */
  abstract reorder(routeId: number, stopIds: readonly number[]): Promise<PlannedRoute>;

  /** Confirms a proposed route. Only then can its driver start it. */
  abstract confirm(routeId: number): Promise<PlannedRoute>;
}

export interface PlannedRoute {
  readonly id: number;
  readonly status: 'proposed' | 'confirmed' | 'in_progress';
  readonly date: string;
  readonly vehicle: { readonly id: number; readonly plate_number: string };
  readonly driver: { readonly id: number; readonly name: string; readonly email: string };
  readonly stops: readonly PlannedStop[];
}

export interface PlannedStop {
  readonly id: number;
  readonly order: number;
  readonly type: 'delivery' | 'pickup' | 'pickup_point';
  readonly status: string;
  readonly shipment_id: number | null;
  readonly tracking_code: string | null;
  readonly name: string | null;
  readonly address: string | null;
  readonly city: string | null;
  /** When the vehicle is expected (RUT-03), ISO 8601 with the Madrid offset. */
  readonly estimated_time: string | null;
}
