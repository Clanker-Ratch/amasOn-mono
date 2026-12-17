import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiReportsService } from './api-reports.service';

describe('ApiReportsService', () => {
  let service: ApiReportsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiReportsService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiReportsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('sends only the filters that are set', async () => {
    const rows = service.orders({ from: '2026-12-01', limit: 100, offset: 0 });
    const request = http.expectOne((r) => r.url === '/api/v1/orders');
    expect(request.request.params.keys().sort()).toEqual(['from', 'limit', 'offset']);
    request.flush([]);
    expect(await rows).toEqual([]);
  });

  it('sends the customer and the end date', async () => {
    const rows = service.orders({ customer_id: 4, before: '2027-01-01', limit: 100, offset: 100 });
    const request = http.expectOne((r) => r.url === '/api/v1/orders');
    expect(request.request.params.get('customer_id')).toBe('4');
    expect(request.request.params.get('before')).toBe('2027-01-01');
    request.flush([]);
    await rows;
  });
});
