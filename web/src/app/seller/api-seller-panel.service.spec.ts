import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../api/api-error';
import { ApiSellerPanelService } from './api-seller-panel.service';

describe('ApiSellerPanelService', () => {
  let service: ApiSellerPanelService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiSellerPanelService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiSellerPanelService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('asks for a page of sales with only the filters that are set', async () => {
    const sales = service.sales({ limit: 50, offset: 0, from: '2026-12-01' });
    const request = http.expectOne((r) => r.url === '/api/v1/seller/sales');
    expect(request.request.method).toBe('GET');
    expect(request.request.params.keys().sort()).toEqual(['from', 'limit', 'offset']);
    expect(request.request.params.get('from')).toBe('2026-12-01');
    request.flush([]);
    expect(await sales).toEqual([]);
  });

  it('asks for the payouts with their dates', async () => {
    const payouts = service.payouts({
      limit: 10,
      offset: 20,
      before: '2026-12-02T00:00:00.000Z',
    });
    const request = http.expectOne((r) => r.url === '/api/v1/seller/payouts');
    expect(request.request.params.get('before')).toBe('2026-12-02T00:00:00.000Z');
    expect(request.request.params.get('offset')).toBe('20');
    expect(request.request.params.has('from')).toBe(false);
    const body = { pending: {}, payouts: [] };
    request.flush(body);
    expect(await payouts).toEqual(body as never);
  });

  it('keeps the status of a seller without an agreement', async () => {
    const agreement = service.agreement();
    http
      .expectOne('/api/v1/seller/agreement')
      .flush(
        { code: 'NOT_FOUND', message: 'Agreement not found' },
        { status: 404, statusText: '' },
      );
    await expect(agreement).rejects.toBeInstanceOf(ApiError);
  });
});
