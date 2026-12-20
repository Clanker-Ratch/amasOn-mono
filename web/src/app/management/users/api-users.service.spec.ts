import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiUsersService } from './api-users.service';

describe('ApiUsersService', () => {
  let users: ApiUsersService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiUsersService, provideHttpClient(), provideHttpClientTesting()],
    });
    users = TestBed.inject(ApiUsersService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('sends only the filters that are set', async () => {
    const list = users.list({ group: 'collaborators', department_id: 10, active: false });

    const request = http.expectOne((r) => r.url === '/api/v1/users');
    expect(request.request.params.keys()).toEqual(['group', 'department_id', 'active']);
    expect(request.request.params.get('group')).toBe('collaborators');
    expect(request.request.params.get('department_id')).toBe('10');
    expect(request.request.params.get('active')).toBe('false');
    request.flush([]);

    expect(await list).toEqual([]);
  });

  it('asks without filters for every user', async () => {
    const list = users.list({});

    const request = http.expectOne('/api/v1/users');
    expect(request.request.params.keys()).toEqual([]);
    request.flush([]);
    await list;
  });

  it('activates a user with PATCH', async () => {
    const updated = users.update(4, { active: true });

    const request = http.expectOne({ method: 'PATCH', url: '/api/v1/users/4' });
    expect(request.request.body).toEqual({ active: true });
    request.flush({ id: 4 });

    expect(await updated).toEqual({ id: 4 });
  });

  it('assigns and revokes a role', async () => {
    const assigned = users.assignRole(4, 7);
    http.expectOne({ method: 'PUT', url: '/api/v1/users/4/roles/7' }).flush(null, {
      status: 204,
      statusText: 'No Content',
    });
    await assigned;

    const revoked = users.revokeRole(4, 7);
    http.expectOne({ method: 'DELETE', url: '/api/v1/users/4/roles/7' }).flush(null, {
      status: 204,
      statusText: 'No Content',
    });
    await revoked;
  });

  it('reads the departments', async () => {
    const departments = users.departments();

    http
      .expectOne({ method: 'GET', url: '/api/v1/departments' })
      .flush([{ id: 1, name: 'Ventas' }]);

    expect(await departments).toEqual([{ id: 1, name: 'Ventas' }]);
  });

  it('turns a refused creation into an ApiError', async () => {
    const created = users.create({
      email: 'a@amason.com',
      name: 'A',
      type: 'employee',
      password: 'long enough password',
    });

    http
      .expectOne({ method: 'POST', url: '/api/v1/users' })
      .flush(
        { code: 'EMAIL_ALREADY_REGISTERED', message: 'Email is already registered' },
        { status: 409, statusText: 'Conflict' },
      );

    await expect(created).rejects.toBeInstanceOf(ApiError);
  });
});
