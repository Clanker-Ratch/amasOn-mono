/**
 * Active pickup points for the public map (PUB-02), in the shape proposed for
 * `GET /api/v1/public/pickup-points`: the public fields of `pickup_point`,
 * never its tax ID, contact data or commission. Components depend on this
 * class only; `app.config.ts` decides which implementation runs.
 */
export abstract class PickupPointsService {
  /** Only active points: a disabled point is never shown. */
  abstract active(): Promise<PickupPoint[]>;
}

export interface PickupPoint {
  readonly id: number;
  readonly name: string;
  readonly address: string;
  readonly postal_code: string;
  readonly city: string;
  readonly latitude: number;
  readonly longitude: number;
  /** Free text such as `Mon-Fri 9:00-20:00`; null when the point has not set it. */
  readonly opening_hours: string | null;
}
