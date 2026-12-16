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

  abstract logout(): Promise<void>;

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
    if (access.departmentHead && !user.is_department_head) return false;
    return !access.permission || user.permissions.includes(access.permission);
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
  /** Only heads of department, as for the audit log. */
  readonly departmentHead?: boolean;
}

export class InvalidCredentialsError extends Error {
  constructor() {
    super('Wrong email or password.');
    this.name = 'InvalidCredentialsError';
  }
}
