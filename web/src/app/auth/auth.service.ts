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
    return this.user()?.permissions.includes(permission) ?? false;
  }
}

export class InvalidCredentialsError extends Error {
  constructor() {
    super('Wrong email or password.');
    this.name = 'InvalidCredentialsError';
  }
}
