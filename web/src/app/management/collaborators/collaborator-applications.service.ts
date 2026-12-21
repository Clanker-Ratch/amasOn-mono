/**
 * The logistics applications of outside drivers and pickup points (COL-01),
 * in the shape of `GET /api/v1/collaborator-applications` in
 * `docs/specification.md`. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class CollaboratorApplicationsService {
  /** Every application, pending ones first and oldest first. */
  abstract list(): Promise<CollaboratorApplication[]>;

  abstract idImage(id: number): Promise<Blob>;

  abstract approve(id: number): Promise<CollaboratorApplication>;

  /** `reason` is required by the API. */
  abstract reject(id: number, reason: string): Promise<CollaboratorApplication>;

  /** Withdraws an approved application; `reason` is required by the API. */
  abstract revoke(id: number, reason: string): Promise<CollaboratorApplication>;
}

export type CollaboratorService = 'driver' | 'pickup_point';

export type ApplicationStatus = 'pending' | 'approved' | 'rejected' | 'revoked';

export interface CollaboratorApplication {
  readonly id: number;
  readonly collaborator_id: number;
  /** Trade name, or the legal name when there is none. */
  readonly collaborator_name: string;
  readonly service: CollaboratorService;
  readonly status: ApplicationStatus;
  readonly requested_at: string;
  readonly reviewed_by: number | null;
  readonly reviewed_at: string | null;
  readonly reason: string | null;
  /** Where a pickup point will be; null for drivers and older applications. */
  readonly pickup_point: PickupLocation | null;
}

/** The location a collaborator gives when applying to be a pickup point. */
export interface PickupLocation {
  readonly address: string;
  readonly postal_code: string;
  readonly city: string;
  readonly latitude: number;
  readonly longitude: number;
}

/** The longest reason the API accepts. */
export const REASON_MAX = 255;
