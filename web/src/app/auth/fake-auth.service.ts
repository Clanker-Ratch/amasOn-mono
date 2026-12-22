import { Injectable, signal } from '@angular/core';
import { AuthService, CustomerRegistration, InvalidCredentialsError } from './auth.service';
import { SessionUser } from './session-user';

/**
 * Sample permissions per department, one employee each, with the codes of
 * the permission catalogue in the specification. Used by the tests.
 */
export const SAMPLE_PERMISSIONS: Readonly<Record<string, readonly string[]>> = {
  purchasing: [],
  sales: ['customers.manage'],
  accounting: [],
  administration: [
    'billing.issue',
    'customers.manage',
    'fleet.manage',
    'folders.manage',
    'marketplace.agreements.manage',
    'payouts.manage',
    'settings.manage',
    'shipments.manage',
    'tracking.view',
  ],
  logistics: [
    'shipments.manage',
    'tracking.view',
    'fleet.manage',
    'logistics.collaborators.approve',
  ],
  delivery: ['routes.drive'],
};

/** The sample head of department. */
const SAMPLE_HEAD = 'administration';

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
    const user = sampleUser(name);
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(user));
    this.current.set(user);
    return user;
  }

  async register(details: CustomerRegistration): Promise<SessionUser> {
    const user: SessionUser = {
      email: details.email.trim().toLowerCase(),
      department: null,
      is_department_head: false,
      type: 'customer',
      permissions: [],
    };
    this.current.set(user);
    return user;
  }

  // The fake accounts have no password to keep.
  async changePassword(): Promise<void> {}

  async logout(): Promise<void> {
    sessionStorage.removeItem(STORAGE_KEY);
    this.current.set(null);
  }
}

/**
 * The fake login already opened by the administrator (type `admin`), who has
 * no department and so is not one of the sample employees. Used by the tests.
 */
@Injectable()
export class FakeAdminAuthService extends FakeAuthService {
  override readonly user = signal<SessionUser | null>({
    email: 'admin@amason.com',
    department: null,
    is_department_head: false,
    type: 'admin',
    permissions: [],
  }).asReadonly();
}

function restore(): SessionUser | null {
  try {
    const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) ?? 'null') as SessionUser | null;
    // Only trust a stored session that still matches a sample employee.
    return stored?.department && Object.hasOwn(SAMPLE_PERMISSIONS, stored.department)
      ? sampleUser(stored.department)
      : null;
  } catch {
    return null;
  }
}

function sampleUser(department: string): SessionUser {
  return {
    email: `${department}@amason.com`,
    department,
    is_department_head: department === SAMPLE_HEAD,
    type: 'employee',
    permissions: SAMPLE_PERMISSIONS[department],
  };
}
