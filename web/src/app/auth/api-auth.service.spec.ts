import { provideHttpClient, withInterceptors } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { ApiError } from '../api/api-error';
import { apiAuthInterceptor } from './api-auth.interceptor';
import { ApiAuthService } from './api-auth.service';
import { ApiSession } from './api-session';
import { InvalidCredentialsError } from './auth.service';
import { SessionUser } from './session-user';

const ME: SessionUser & Record<string, unknown> = {
  id: 7,
  email: 'logistics@amason.com',
  name: 'Logistics',
  department: 'logistics',
  is_department_head: false,
  type: 'employee',
  permissions: ['tracking.view'],
};

describe('ApiAuthService', () => {
  let auth: ApiAuthService;
  let http: HttpTestingController;

  beforeEach(() => {
    localStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        provideHttpClient(withInterceptors([apiAuthInterceptor])),
        provideHttpClientTesting(),
      ],
    });
    auth = TestBed.inject(ApiAuthService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  /** Lets the pending promise reach its next request. */
  const flushMicrotasks = () => new Promise((resolve) => setTimeout(resolve));

  it('logs in as the web client and loads the user with the access token', async () => {
    const login = auth.login('logistics@amason.com', 'secret');

    const request = http.expectOne('/api/v1/auth/login');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({
      email: 'logistics@amason.com',
      password: 'secret',
      client: 'web',
    });
    request.flush({ access_token: 'access-1', expires_in: 900 });
    await flushMicrotasks();
    const me = http.expectOne('/api/v1/auth/me');
    expect(me.request.headers.get('Authorization')).toBe('Bearer access-1');
    me.flush(ME);

    expect(await login).toEqual(ME);
    expect(auth.user()).toEqual(ME);
    expect(auth.allows({ permission: 'tracking.view' })).toBe(true);
  });

  it('registers a customer, then logs them in', async () => {
    const details = {
      email: 'ana@example.com',
      password: 'a-long-password',
      name: 'Ana',
      tax_id: 'B12345678',
      type: 'individual',
    } as const;
    const registered = auth.register(details);

    const register = http.expectOne('/api/v1/auth/register');
    expect(register.request.body).toEqual(details);
    register.flush(
      { user_id: 1, customer_id: 1, email: details.email },
      { status: 201, statusText: 'Created' },
    );
    await flushMicrotasks();
    const login = http.expectOne('/api/v1/auth/login');
    expect(login.request.body).toEqual({
      email: details.email,
      password: details.password,
      client: 'web',
    });
    login.flush({ access_token: 'access-1', expires_in: 900 });
    await flushMicrotasks();
    http
      .expectOne('/api/v1/auth/me')
      .flush({ ...ME, email: details.email, type: 'customer', permissions: [] });

    expect((await registered).type).toBe('customer');
  });

  it('reports a repeated account as an API error', async () => {
    const registered = auth.register({
      email: 'a@b.c',
      password: 'a-long-password',
      name: 'A',
      tax_id: 'X1',
      type: 'company',
    });
    const failure = registered.catch((error: unknown) => error);

    http
      .expectOne('/api/v1/auth/register')
      .flush(
        { code: 'ACCOUNT_ALREADY_EXISTS', message: 'An account with these details already exists' },
        { status: 409, statusText: 'Conflict' },
      );

    expect(await failure).toBeInstanceOf(ApiError);
  });

  it('keeps the access token out of the browser storage', async () => {
    const login = auth.login('logistics@amason.com', 'secret');
    http.expectOne('/api/v1/auth/login').flush({ access_token: 'access-1', expires_in: 900 });
    await flushMicrotasks();
    http.expectOne('/api/v1/auth/me').flush(ME);
    await login;

    expect(JSON.stringify({ ...localStorage, ...sessionStorage })).not.toContain('access-1');
  });

  it('rejects a wrong email or password', async () => {
    const login = auth.login('logistics@amason.com', 'wrong');

    http
      .expectOne('/api/v1/auth/login')
      .flush(
        { code: 'UNAUTHENTICATED', message: 'Not logged in' },
        { status: 401, statusText: 'Unauthorized' },
      );

    await expect(login).rejects.toBeInstanceOf(InvalidCredentialsError);
    expect(auth.user()).toBeNull();
  });

  it('reports other API errors with their message', async () => {
    const login = auth.login('not-an-email', 'secret');

    http
      .expectOne('/api/v1/auth/login')
      .flush(
        { code: 'INVALID_REQUEST', message: 'Invalid request' },
        { status: 400, statusText: 'Bad Request' },
      );

    await expect(login).rejects.toEqual(new ApiError(400, 'INVALID_REQUEST', 'Invalid request'));
  });

  it('restores the session from the refresh cookie on start', async () => {
    TestBed.inject(ApiSession).setToken('access-1');
    const restore = auth.restore();

    const refresh = http.expectOne('/api/v1/auth/refresh');
    expect(refresh.request.headers.has('Authorization')).toBe(false);
    refresh.flush({ access_token: 'access-2', expires_in: 900 });
    await flushMicrotasks();
    http.expectOne('/api/v1/auth/me').flush(ME);
    await restore;

    expect(auth.user()?.email).toBe('logistics@amason.com');
  });

  it('does not call the API on start when this browser never logged in', async () => {
    await auth.restore();

    http.expectNone('/api/v1/auth/refresh');
    expect(auth.user()).toBeNull();
  });

  it('forgets the session mark when the refresh fails', async () => {
    const session = TestBed.inject(ApiSession);
    session.setToken('access-1');
    const restore = auth.restore();
    http
      .expectOne('/api/v1/auth/refresh')
      .flush(
        { code: 'UNAUTHENTICATED', message: 'x' },
        { status: 401, statusText: 'Unauthorized' },
      );
    await restore;
    expect(session.hasSession()).toBe(false);
  });

  it('starts logged out when there is no session to restore', async () => {
    TestBed.inject(ApiSession).setToken('access-1');
    const restore = auth.restore();

    http
      .expectOne('/api/v1/auth/refresh')
      .flush(
        { code: 'UNAUTHENTICATED', message: 'Not logged in' },
        { status: 401, statusText: 'Unauthorized' },
      );
    await restore;

    expect(auth.user()).toBeNull();
  });

  it('logs out in the API and forgets the session', async () => {
    TestBed.inject(ApiSession).setUser(ME);
    const logout = auth.logout();

    http.expectOne({ method: 'POST', url: '/api/v1/auth/logout' }).flush(null);
    await logout;

    expect(auth.user()).toBeNull();
    expect(TestBed.inject(ApiSession).accessToken()).toBeNull();
  });

  it('sends both passwords to change them', async () => {
    const change = auth.changePassword('old password', 'a new password');

    const request = http.expectOne({ method: 'POST', url: '/api/v1/auth/password' });
    expect(request.request.body).toEqual({
      current_password: 'old password',
      new_password: 'a new password',
    });
    request.flush(null);
    await change;
  });
});
