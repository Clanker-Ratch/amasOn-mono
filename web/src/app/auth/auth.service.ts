import { Signal } from '@angular/core';
import { SessionUser } from './session-user';

/**
 * Login state of the management web. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class AuthService {
  /** The logged-in employee, or null. */
  abstract readonly user: Signal<SessionUser | null>;

  /** Rejects with `InvalidCredentialsError` on a wrong email or password. */
  abstract login(email: string, password: string): Promise<SessionUser>;

  /**
   * Creates a customer account and logs it in. Rejects with an `ApiError`
   * (`ACCOUNT_ALREADY_EXISTS`, `WEAK_PASSWORD`...) the page shows.
   */
  abstract register(details: CustomerRegistration): Promise<SessionUser>;

  abstract logout(): Promise<void>;

  /** Rejects with an `ApiError` (`WRONG_PASSWORD`, `WEAK_PASSWORD`) the page shows. */
  abstract changePassword(current: string, next: string): Promise<void>;

  hasPermission(permission: string): boolean {
    const user = this.user();
    return !!user && (user.type === 'admin' || user.permissions.includes(permission));
  }

  /** Whether the logged-in employee meets the rule. The API checks it again. */
  allows(access: Access): boolean {
    const user = this.user();
    if (!user) return false;
    // The administrator sees and does everything.
    if (user.type === 'admin') return true;
    // Customers and collaborators never use the management web (PO), not
    // even the sections open to every employee, such as mail and documents.
    if (user.type !== 'employee') return false;
    if (access.admin) return false;
    if (access.departmentHead && !user.is_department_head) return false;
    return !access.permission || user.permissions.includes(access.permission);
  }

  /** Whether the user meets the rule, or one of the rules of a list. */
  allowsAny(access: Access | readonly Access[]): boolean {
    return Array.isArray(access)
      ? access.some((rule: Access) => this.allows(rule))
      : this.allows(access as Access);
  }
}

/**
 * Who may open a page, following the permission catalogue in the
 * specification. An empty rule means any logged-in employee: internal mail
 * and documents have no code, documents use the folder permissions instead.
 */
export interface Access {
  /** A code from the catalogue, such as `tracking.view`. */
  readonly permission?: string;
  /** Only heads of department, as for users and permissions. */
  readonly departmentHead?: boolean;
  /** Only the administrator (type `admin`), as for the audit log. */
  readonly admin?: boolean;
}

/** The body of `POST /api/v1/auth/register`. */
export interface CustomerRegistration {
  readonly email: string;
  readonly password: string;
  readonly name: string;
  readonly last_name?: string;
  readonly tax_id: string;
  readonly phone?: string;
  readonly type: 'individual' | 'company';
}

export class InvalidCredentialsError extends Error {
  constructor() {
    super($localize`Wrong user name, email or password.`);
    this.name = 'InvalidCredentialsError';
  }
}
