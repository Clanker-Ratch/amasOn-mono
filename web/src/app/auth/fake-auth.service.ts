import { Injectable, signal } from '@angular/core';
import { AuthService, InvalidCredentialsError } from './auth.service';
import { SessionUser } from './session-user';

// TODO(#14): replace with an implementation that calls /api/v1/auth/login,
// /api/v1/auth/me and /api/v1/auth/logout once the login API exists.
// TODO(#15): the permissions come from the user's roles once USR-02 exists.

/** Sample permissions per department, one employee each, as the API's sample directory. */
export const SAMPLE_PERMISSIONS: Readonly<Record<string, readonly string[]>> = {
  purchasing: ['mail.read', 'documents.view', 'master-data.view'],
  sales: ['mail.read', 'documents.view', 'master-data.view', 'shipments.view'],
  accounting: ['mail.read', 'documents.view', 'shipments.view'],
  // Administration stands in for the manager who reviews contact requests (COM-02).
  administration: [
    'mail.read',
    'trusted-contacts.review',
    'documents.view',
    'master-data.view',
    'shipments.view',
    'shipments.create',
    'tracking.view',
    'fleet.view',
    'audit-log.view',
  ],
  logistics: [
    'mail.read',
    'documents.view',
    'shipments.view',
    'shipments.create',
    'tracking.view',
    'fleet.view',
  ],
  delivery: ['mail.read', 'shipments.view'],
};

const STORAGE_KEY = 'amason.fake-session';

/**
 * Development login: any of the sample employees (`sales@amason.com`...)
 * with any non-empty password. The session survives a page reload but not
 * closing the tab.
 */
@Injectable()
export class FakeAuthService extends AuthService {
  private readonly current = signal<SessionUser | null>(restore());

  readonly user = this.current.asReadonly();

  async login(email: string, password: string): Promise<SessionUser> {
    const address = email.trim().toLowerCase();
    const [name, domain] = address.split('@');
    // hasOwn, not `in`: names such as `constructor` must not log in.
    if (domain !== 'amason.com' || !Object.hasOwn(SAMPLE_PERMISSIONS, name) || !password) {
      throw new InvalidCredentialsError();
    }
    const user: SessionUser = {
      email: address,
      department: name,
      permissions: SAMPLE_PERMISSIONS[name],
    };
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(user));
    this.current.set(user);
    return user;
  }

  async logout(): Promise<void> {
    sessionStorage.removeItem(STORAGE_KEY);
    this.current.set(null);
  }
}

function restore(): SessionUser | null {
  try {
    const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) ?? 'null') as SessionUser | null;
    // Only trust a stored session that still matches a sample employee.
    return stored && Object.hasOwn(SAMPLE_PERMISSIONS, stored.department)
      ? { ...stored, permissions: SAMPLE_PERMISSIONS[stored.department] }
      : null;
  } catch {
    return null;
  }
}
