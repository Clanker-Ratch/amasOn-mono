import {
  CollaboratorApplication,
  CollaboratorService,
  PickupLocation,
} from '../../management/collaborators/collaborator-applications.service';

/**
 * A customer's own collaborator applications ("Become a collaborator", PUB-09):
 * `POST /api/v1/collaborator-applications` and `GET .../mine` in
 * `docs/specification.md`. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class MyApplicationsService {
  /** The customer's applications, newest first; empty if they never applied. */
  abstract mine(): Promise<MyApplicationList>;

  /**
   * Applies for a service. `collaborator` is required on the first
   * application and refused by the API afterwards.
   */
  abstract apply(request: ApplicationRequest, idImage?: File): Promise<MyApplication>;

  /** The details saved for the customer as a collaborator, to confirm them. */
  abstract details(): Promise<CollaboratorDetails>;
}

export type ApplicantService = CollaboratorService | 'seller';

export interface MyApplication extends Omit<CollaboratorApplication, 'service'> {
  readonly service: ApplicantService;
}

export interface MyApplicationList {
  readonly applications: MyApplication[];
  readonly hasCollaborator: boolean;
}

export type CollaboratorType = 'individual' | 'company';

/** The details of the person or company, as the API takes them. */
export interface CollaboratorDetails {
  readonly type: CollaboratorType;
  readonly tax_id: string | null;
  readonly legal_name: string;
  readonly trade_name: string | null;
  readonly email: string | null;
  readonly phone: string | null;
  readonly address: string | null;
  readonly postal_code: string | null;
  readonly city: string | null;
}

export interface ApplicationRequest {
  readonly service: ApplicantService;
  readonly collaborator?: CollaboratorDetails;
  /** Required for a pickup point: logistics needs to know where it will be. */
  readonly pickup_point?: NewPickupPoint;
}

export interface NewPickupPoint extends PickupLocation {
  /** Such as `Mon-Fri 9:00-20:00, Sat 10:00-14:00`. */
  readonly opening_hours: string | null;
}
