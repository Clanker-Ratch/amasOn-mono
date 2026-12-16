import { HttpClient, provideHttpClient, withInterceptors } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { apiAuthInterceptor } from './api-auth.interceptor';
import { ApiSession } from './api-session';

const UNAUTHENTICATED = {
  body: { code: 'UNAUTHENTICATED', message: 'Not logged in' },
  options: { status: 401, statusText: 'Unauthorized' },
};

describe('apiAuthInterceptor', () => {
  let client: HttpClient;
  let http: HttpTestingController;
  let session: ApiSession;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        provideHttpClient(withInterceptors([apiAuthInterceptor])),
        provideHttpClientTesting(),
      ],
    });
    client = TestBed.inject(HttpClient);
    http = TestBed.inject(HttpTestingController);
    session = TestBed.inject(ApiSession);
    session.setToken('old');
  });

  afterEach(() => http.verify());

  const flushMicrotasks = () => new Promise((resolve) => setTimeout(resolve));

  it('sends the access token to the API', () => {
    void firstValueFrom(client.get('/api/v1/messages'));

    expect(http.expectOne('/api/v1/messages').request.headers.get('Authorization')).toBe(
      'Bearer old',
    );
  });

  it('does not send it to other hosts or to the login', () => {
    void firstValueFrom(client.get('https://tile.openstreetmap.org/1/1/1.png'));
    void firstValueFrom(client.post('/api/v1/auth/login', {}));

    expect(
      http
        .expectOne('https://tile.openstreetmap.org/1/1/1.png')
        .request.headers.has('Authorization'),
    ).toBe(false);
    expect(http.expectOne('/api/v1/auth/login').request.headers.has('Authorization')).toBe(false);
  });

  it('renews an expired token once and repeats the request', async () => {
    const result = firstValueFrom(client.get('/api/v1/messages'));

    http.expectOne('/api/v1/messages').flush(UNAUTHENTICATED.body, UNAUTHENTICATED.options);
    http.expectOne('/api/v1/auth/refresh').flush({ access_token: 'new', expires_in: 900 });
    await flushMicrotasks();
    const retry = http.expectOne('/api/v1/messages');
    expect(retry.request.headers.get('Authorization')).toBe('Bearer new');
    retry.flush([]);

    expect(await result).toEqual([]);
  });

  it('shares one refresh between requests that fail together', async () => {
    void firstValueFrom(client.get('/api/v1/messages'));
    void firstValueFrom(client.get('/api/v1/folders'));

    http.expectOne('/api/v1/messages').flush(UNAUTHENTICATED.body, UNAUTHENTICATED.options);
    http.expectOne('/api/v1/folders').flush(UNAUTHENTICATED.body, UNAUTHENTICATED.options);
    http.expectOne('/api/v1/auth/refresh').flush({ access_token: 'new', expires_in: 900 });
    await flushMicrotasks();

    http.expectOne('/api/v1/messages').flush([]);
    http.expectOne('/api/v1/folders').flush([]);
  });

  it('ends the session and sends the user to the login page when renewing fails', async () => {
    session.setUser({
      email: 'sales@amason.com',
      department: 'sales',
      is_department_head: false,
      type: 'employee',
      permissions: [],
    });
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    const result = firstValueFrom(client.get('/api/v1/messages'));

    http.expectOne('/api/v1/messages').flush(UNAUTHENTICATED.body, UNAUTHENTICATED.options);
    http.expectOne('/api/v1/auth/refresh').flush(UNAUTHENTICATED.body, UNAUTHENTICATED.options);

    await expect(result).rejects.toMatchObject({ status: 401 });
    expect(session.user()).toBeNull();
    expect(session.accessToken()).toBeNull();
    expect(navigate).toHaveBeenCalledWith(['/login'], { queryParams: { returnUrl: '/' } });
  });

  it('passes other errors through without renewing', async () => {
    const result = firstValueFrom(client.get('/api/v1/messages/9'));

    http
      .expectOne('/api/v1/messages/9')
      .flush({ code: 'NOT_FOUND', message: 'Message not found' }, { status: 404, statusText: '' });

    await expect(result).rejects.toMatchObject({ status: 404 });
    http.expectNone('/api/v1/auth/refresh');
  });
});
