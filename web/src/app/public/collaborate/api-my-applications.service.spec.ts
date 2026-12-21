import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { CollaboratorApplication } from '../../management/collaborators/collaborator-applications.service';
import { ApiMyApplicationsService } from './api-my-applications.service';

const APPLICATION: CollaboratorApplication = {
  id: 3,
  collaborator_id: 9,
  collaborator_name: 'Ana López',
  service: 'driver',
  status: 'pending',
  requested_at: '2026-12-17 10:00:00',
  reviewed_by: null,
  reviewed_at: null,
  reason: null,
  pickup_point: null,
};

describe('ApiMyApplicationsService', () => {
  let service: ApiMyApplicationsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiMyApplicationsService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiMyApplicationsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('reads the customer own applications', async () => {
    const mine = service.mine();

    const request = http.expectOne('/api/v1/collaborator-applications/mine');
    expect(request.request.method).toBe('GET');
    request.flush([APPLICATION]);
    expect(await mine).toEqual({ applications: [APPLICATION], hasCollaborator: true });
  });

  it('reads the saved collaborator details', async () => {
    const details = service.details();

    const request = http.expectOne('/api/v1/collaborator-applications/details');
    expect(request.request.method).toBe('GET');
    request.flush({ type: 'company', tax_id: 'B123', legal_name: 'Ana SL' });
    expect(await details).toEqual({ type: 'company', tax_id: 'B123', legal_name: 'Ana SL' });
  });

  it('detects an imported collaborator before their first application', async () => {
    const mine = service.mine();
    http
      .expectOne('/api/v1/collaborator-applications/mine')
      .flush([], { headers: { 'X-Has-Collaborator': 'true' } });
    expect(await mine).toEqual({ applications: [], hasCollaborator: true });
  });

  it('sends the service and, on the first application, the details', async () => {
    const collaborator = {
      type: 'individual' as const,
      tax_id: '12345678Z',
      legal_name: 'Ana López',
      trade_name: null,
      email: null,
      phone: null,
      address: null,
      postal_code: null,
      city: null,
    };
    const image = new File(['fixture'], 'test.png', { type: 'image/png' });
    const applied = service.apply({ service: 'driver', collaborator }, image);

    const request = http.expectOne('/api/v1/collaborator-applications');
    expect(request.request.method).toBe('POST');
    const form = request.request.body as FormData;
    expect(JSON.parse(form.get('application') as string)).toEqual({
      service: 'driver',
      collaborator,
    });
    expect(form.get('id_image')).toEqual(image);
    request.flush(APPLICATION, { status: 201, statusText: 'Created' });
    expect(await applied).toEqual(APPLICATION);
  });

  it('turns a conflict into an ApiError with its code', async () => {
    const applied = service.apply({ service: 'pickup_point' });

    http
      .expectOne('/api/v1/collaborator-applications')
      .flush(
        { code: 'APPLICATION_ALREADY_OPEN', message: 'Already open' },
        { status: 409, statusText: 'Conflict' },
      );
    await expect(applied).rejects.toEqual(
      new ApiError(409, 'APPLICATION_ALREADY_OPEN', 'Already open'),
    );
  });
});
