import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { employeeGuard, homeRedirect } from './auth.guards';
import { AuthService } from './auth.service';
import { SessionUser } from './session-user';

@Component({ template: '' })
class Blank {}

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

/** Opens `url` in a router with the root and wildcard routes of the app. */
async function land(url: string, user: SessionUser | null): Promise<string> {
  const auth = new StubAuth();
  auth.user.set(user);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: AuthService, useValue: auth },
      provideRouter([
        { path: '', pathMatch: 'full', redirectTo: homeRedirect },
        { path: 'app', canActivate: [employeeGuard], component: Blank },
        ...['login', 'driver', 'pickup-point', 'seller', 'account', 'store'].map((path) => ({
          path,
          component: Blank,
        })),
        { path: '**', redirectTo: homeRedirect },
      ]),
    ],
  });
  const router = TestBed.inject(Router);
  await router.navigateByUrl(url);
  return router.url;
}

function account(type: SessionUser['type'], services: SessionUser['services']): SessionUser {
  return {
    email: 'someone@amason.com',
    department: null,
    is_department_head: false,
    type,
    permissions: [],
    services,
  };
}

describe('homeRedirect', () => {
  it('sends a visitor without a session to the public store', async () => {
    expect(await land('/', null)).toBe('/store');
    expect(await land('/nowhere', null)).toBe('/store');
  });

  it('opens the view of the account at the root, where the installed PWA starts', async () => {
    expect(await land('/', account('collaborator', ['pickup_point']))).toBe('/pickup-point');
    expect(await land('/', account('customer', ['seller']))).toBe('/seller');
    expect(await land('/', account('customer', []))).toBe('/account');
    expect(await land('/', account('employee', []))).toBe('/app');
  });

  it('sends an unknown URL to the view of the account too', async () => {
    expect(await land('/nowhere', account('collaborator', ['driver']))).toBe('/driver');
  });
});

describe('employeeGuard', () => {
  it('lets employees and the administrator into the management web', async () => {
    expect(await land('/app', account('employee', []))).toBe('/app');
    expect(await land('/app', account('admin', []))).toBe('/app');
  });

  it('sends a customer or a collaborator to their own view', async () => {
    expect(await land('/app', account('customer', []))).toBe('/account');
    expect(await land('/app', account('collaborator', ['seller']))).toBe('/seller');
    expect(await land('/app', account('collaborator', []))).toBe('/store');
  });
});
