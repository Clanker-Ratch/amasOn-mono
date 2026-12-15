import { TestBed } from '@angular/core/testing';
import { InvalidCredentialsError } from './auth.service';
import { FakeAuthService } from './fake-auth.service';

describe('FakeAuthService', () => {
  function create() {
    TestBed.configureTestingModule({ providers: [FakeAuthService] });
    return TestBed.inject(FakeAuthService);
  }

  beforeEach(() => sessionStorage.clear());

  it('logs in a sample employee with their department permissions', async () => {
    const auth = create();

    const user = await auth.login(' Logistics@amason.com ', 'any');

    expect(user.email).toBe('logistics@amason.com');
    expect(user.department).toBe('logistics');
    expect(auth.user()).toEqual(user);
    expect(auth.hasPermission('tracking.view')).toBe(true);
    expect(auth.allows({ permission: 'customers.manage' })).toBe(false);
    expect(auth.allows({ departmentHead: true })).toBe(false);
    expect(auth.allows({})).toBe(true);
  });

  it.each([
    ['someone@amason.com', 'secret'],
    ['sales@example.com', 'secret'],
    ['constructor@amason.com', 'secret'],
    ['sales@amason.com', ''],
  ])('rejects %s with password "%s"', async (email, password) => {
    const auth = create();

    await expect(auth.login(email, password)).rejects.toBeInstanceOf(InvalidCredentialsError);
    expect(auth.user()).toBeNull();
  });

  it('keeps the session after a reload and ends it on logout', async () => {
    await create().login('sales@amason.com', 'secret');
    TestBed.resetTestingModule();

    const reloaded = create();
    expect(reloaded.user()?.email).toBe('sales@amason.com');

    await reloaded.logout();
    expect(reloaded.user()).toBeNull();
    TestBed.resetTestingModule();
    expect(create().user()).toBeNull();
  });

  it('ignores a tampered stored session', () => {
    sessionStorage.setItem(
      'amason.fake-session',
      JSON.stringify({
        email: 'x@amason.com',
        department: 'hacker',
        is_department_head: true,
        permissions: ['tracking.view'],
      }),
    );

    expect(create().user()).toBeNull();
  });
});
