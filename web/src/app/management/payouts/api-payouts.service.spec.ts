import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiPayoutsService } from './api-payouts.service';

describe('ApiPayoutsService', () => {
  let payouts: ApiPayoutsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiPayoutsService, provideHttpClient(), provideHttpClientTesting()],
    });
    payouts = TestBed.inject(ApiPayoutsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('asks for the pending payouts', async () => {
    const rows = payouts.pending();

    http.expectOne({ method: 'GET', url: '/api/v1/seller-payouts/pending' }).flush([]);

    expect(await rows).toEqual([]);
  });

  it('records a payout with the amount the screen showed', async () => {
    const paid = payouts.markPaid({
      collaborator_id: 4,
      transfer_reference: 'TR-1',
      amount_cents: 9_000,
    });

    const request = http.expectOne({ method: 'POST', url: '/api/v1/seller-payouts' });
    expect(request.request.body).toEqual({
      collaborator_id: 4,
      transfer_reference: 'TR-1',
      amount_cents: 9_000,
    });
    request.flush({ id: 1 }, { status: 201, statusText: 'Created' });

    expect(await paid).toEqual({ id: 1 });
  });

  it('turns a conflict into an ApiError', async () => {
    const paid = payouts.markPaid({
      collaborator_id: 4,
      transfer_reference: 'TR-1',
      amount_cents: 1,
    });

    http
      .expectOne('/api/v1/seller-payouts')
      .flush(
        { code: 'PAYOUT_AMOUNT_CHANGED', message: 'The amount changed.' },
        { status: 409, statusText: 'Conflict' },
      );

    await expect(paid).rejects.toEqual(
      new ApiError(409, 'PAYOUT_AMOUNT_CHANGED', 'The amount changed.'),
    );
  });

  it('asks for one page of history without empty filters', async () => {
    const page = payouts.history({ limit: 50, offset: 0 });

    const request = http.expectOne((req) => req.url === '/api/v1/seller-payouts');
    expect(request.request.params.keys().sort()).toEqual(['limit', 'offset']);
    request.flush([]);

    expect(await page).toEqual([]);
  });

  it('sends every history filter it is given', async () => {
    const page = payouts.history({
      collaborator: 4,
      from: '2026-11-30T23:00:00.000Z',
      before: '2026-12-15T23:00:00.000Z',
      limit: 50,
      offset: 50,
    });

    const request = http.expectOne((req) => req.url === '/api/v1/seller-payouts');
    const params = request.request.params;
    expect(params.get('collaborator')).toBe('4');
    expect(params.get('from')).toBe('2026-11-30T23:00:00.000Z');
    expect(params.get('before')).toBe('2026-12-15T23:00:00.000Z');
    expect(params.get('offset')).toBe('50');
    request.flush([]);
    await page;
  });
});
