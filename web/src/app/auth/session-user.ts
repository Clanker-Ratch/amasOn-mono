/**
 * The logged-in employee, as `GET /api/v1/auth/me` returns it (see "Sessions
 * and tokens" in the specification). Only the fields the web uses.
 */
export interface SessionUser {
  readonly email: string;
  /** Department name; null for an administrator without one. */
  readonly department: string | null;
  readonly is_department_head: boolean;
  /** `admin` passes every permission check, in the API and here. */
  readonly type: 'employee' | 'admin';
  /** Codes from the permission catalogue, such as `tracking.view`. */
  readonly permissions: readonly string[];
}
