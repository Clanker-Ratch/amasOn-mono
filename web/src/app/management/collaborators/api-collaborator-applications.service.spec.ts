import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiCollaboratorApplicationsService } from './api-collaborator-applications.service';

describe('ApiCollaboratorApplicationsService', () => {
  let applications: ApiCollaboratorApplicationsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [
        ApiCollaboratorApplicationsService,
        provideHttpClient(),
        provideHttpClientTesting(),
      ],
    });
    applications = TestBed.inject(ApiCollaboratorApplicationsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists every application', async () => {
    const list = applications.list();

    const request = http.expectOne('/api/v1/collaborator-applications');
    expect(request.request.method).toBe('GET');
    request.flush([]);

    expect(await list).toEqual([]);
  });

  it('approves without a body', async () => {
    const done = applications.approve(4);

    const request = http.expectOne('/api/v1/collaborator-applications/4/approve');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toBeNull();
    request.flush({ id: 4 });
    await done;
  });

  it('opens the reviewer-only image as a blob', async () => {
    const image = applications.idImage(4);
    const request = http.expectOne('/api/v1/collaborator-applications/4/id-image');
    expect(request.request.method).toBe('GET');
    expect(request.request.responseType).toBe('blob');
    request.flush(new Blob([], { type: 'image/png' }));
    expect((await image).type).toBe('image/png');
  });

  it('sends the reason to reject and to revoke', async () => {
    const rejected = applications.reject(5, 'Missing papers');
    const reject = http.expectOne('/api/v1/collaborator-applications/5/reject');
    expect(reject.request.body).toEqual({ reason: 'Missing papers' });
    reject.flush({ id: 5 });
    await rejected;

    const revoked = applications.revoke(6, 'Complaints');
    const revoke = http.expectOne('/api/v1/collaborator-applications/6/revoke');
    expect(revoke.request.body).toEqual({ reason: 'Complaints' });
    revoke.flush({ id: 6 });
    await revoked;
  });

  it('turns a 409 into an ApiError', async () => {
    const done = applications.approve(7);

    http
      .expectOne('/api/v1/collaborator-applications/7/approve')
      .flush(
        { code: 'APPLICATION_STATUS', message: 'Already decided' },
        { status: 409, statusText: 'Conflict' },
      );

    await expect(done).rejects.toBeInstanceOf(ApiError);
  });
});
