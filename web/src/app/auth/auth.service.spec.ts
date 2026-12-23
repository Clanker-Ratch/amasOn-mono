import { signal } from '@angular/core';
import { AuthService } from './auth.service';
import { SessionUser } from './session-user';

class StubAuth extends AuthService {
  readonly user = signal<SessionUser | null>(null);
  login(): Promise<SessionUser> {
    throw new Error('not used');
  }
  register(): Promise<SessionUser> {
    throw new Error('not used');
  }
  async changePassword(): Promise<void> {}
  async logout(): Promise<void> {}
}

function auth(user: Partial<SessionUser>): AuthService {
  const stub = new StubAuth();
  stub.user.set({
    email: 'someone@amason.com',
    department: null,
    is_department_head: false,
    type: 'employee',
    permissions: [],
    ...user,
  });
  return stub;
}

describe('AuthService', () => {
  it('lets an administrator open every section and use every permission', () => {
    const admin = auth({ type: 'admin' });

    expect(admin.allows({ permission: 'fleet.manage' })).toBe(true);
    expect(admin.allows({ departmentHead: true })).toBe(true);
    expect(admin.allows({ admin: true })).toBe(true);
    expect(admin.hasPermission('shipments.manage')).toBe(true);
  });

  it('gives an employee only what their roles grant', () => {
    const employee = auth({ permissions: ['tracking.view'] });

    expect(employee.allows({ permission: 'tracking.view' })).toBe(true);
    expect(employee.allows({ permission: 'fleet.manage' })).toBe(false);
    expect(employee.allows({ departmentHead: true })).toBe(false);
    expect(employee.hasPermission('shipments.manage')).toBe(false);
  });

  it('keeps administrator-only sections from a head of department', () => {
    const head = auth({ is_department_head: true, permissions: ['tracking.view'] });

    expect(head.allows({ departmentHead: true })).toBe(true);
    expect(head.allows({ admin: true })).toBe(false);
  });

  it('allows nothing without a session', () => {
    const anonymous = new StubAuth();

    expect(anonymous.allows({})).toBe(false);
    expect(anonymous.hasPermission('tracking.view')).toBe(false);
  });

  it('opens no management section to a customer or a collaborator', () => {
    for (const type of ['customer', 'collaborator'] as const) {
      const outsider = auth({ type });

      expect(outsider.allows({})).toBe(false);
      expect(outsider.allowsAny([{}, { permission: 'tracking.view' }])).toBe(false);
    }
  });
});
