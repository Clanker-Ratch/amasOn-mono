import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiRoutePlanningService } from './api-route-planning.service';

describe('ApiRoutePlanningService', () => {
  let service: ApiRoutePlanningService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiRoutePlanningService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiRoutePlanningService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('reads the routes of a day', async () => {
    const result = service.routes('2026-12-18');

    const request = http.expectOne((req) => req.url === '/api/v1/routes');
    expect(request.request.method).toBe('GET');
    expect(request.request.params.get('date')).toBe('2026-12-18');
    request.flush([]);

    expect(await result).toEqual([]);
  });

  it('proposes the routes of a day', async () => {
    const result = service.propose('2026-12-18');

    const request = http.expectOne((req) => req.url === '/api/v1/routes/propose');
    expect(request.request.method).toBe('POST');
    expect(request.request.params.get('date')).toBe('2026-12-18');
    request.flush([]);

    expect(await result).toEqual([]);
  });

  it('sends the new order and the confirmation to the route', async () => {
    const reordered = service.reorder(7, [3, 1, 2]);
    const reorder = http.expectOne('/api/v1/routes/7');
    expect(reorder.request.method).toBe('PATCH');
    expect(reorder.request.body).toEqual({ stops: [3, 1, 2] });
    reorder.flush({ id: 7 });
    await reordered;

    const confirmed = service.confirm(7);
    const confirm = http.expectOne('/api/v1/routes/7');
    expect(confirm.request.body).toEqual({ status: 'confirmed' });
    confirm.flush({ id: 7 });
    await confirmed;
  });
});
