/** A view of the PWA, besides management and the customer area, an account may open. */
export type AccountService = 'driver' | 'pickup_point' | 'seller';

/**
 * The logged-in account, as `GET /api/v1/auth/me` returns it (see "Sessions
 * and tokens" in the specification). Only the fields the web uses.
 */
export interface SessionUser {
  readonly email: string;
  /** Department name; null for an administrator without one. */
  readonly department: string | null;
  readonly is_department_head: boolean;
  /**
   * `admin` passes every permission check, in the API and here. A `customer`
   * has no permissions: it only opens the customer pages, such as sending a
   * parcel. A `collaborator` has none either: its views come from `services`.
   */
  readonly type: 'employee' | 'admin' | 'customer' | 'collaborator';
  /** Codes from the permission catalogue, such as `tracking.view`. */
  readonly permissions: readonly string[];
  /**
   * The views the account may open besides management and the customer area:
   * an outside driver, a pickup point (outside or own) or a seller. Empty or
   * missing for everyone else.
   */
  readonly services?: readonly AccountService[];
}
