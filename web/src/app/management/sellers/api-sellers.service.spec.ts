import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiSellersService } from './api-sellers.service';

describe('ApiSellersService', () => {
  let sellers: ApiSellersService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiSellersService, provideHttpClient(), provideHttpClientTesting()],
    });
    sellers = TestBed.inject(ApiSellersService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists every agreement without an empty status filter', async () => {
    const list = sellers.agreements();
    const request = http.expectOne((req) => req.url === '/api/v1/agreements');
    expect(request.request.params.keys()).toEqual([]);
    request.flush([]);
    expect(await list).toEqual([]);
  });

  it('filters the list by status', () => {
    void sellers.agreements('negotiating');
    const request = http.expectOne((req) => req.url === '/api/v1/agreements');
    expect(request.request.params.get('status')).toBe('negotiating');
    request.flush([]);
  });

  it('opens a negotiation without an empty comment, which the API would refuse', () => {
    void sellers.open(3, {
      commission_pct: 12.5,
      payout_day: 10,
      start_date: '2027-01-01',
      comment: ' ',
    });
    const request = http.expectOne('/api/v1/agreements');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({
      collaborator_id: 3,
      commission_pct: 12.5,
      payout_day: 10,
      start_date: '2027-01-01',
    });
    request.flush({});
  });

  it('records a counter-proposal from the seller', () => {
    void sellers.propose(7, 'collaborator', {
      commission_pct: 10,
      payout_day: 5,
      start_date: '2027-01-01',
      comment: ' Lower please ',
    });
    const request = http.expectOne('/api/v1/agreements/7/proposals');
    expect(request.request.body).toEqual({
      proposed_by: 'collaborator',
      commission_pct: 10,
      payout_day: 5,
      start_date: '2027-01-01',
      comment: 'Lower please',
    });
    request.flush({});
  });

  it('agrees with the signed contract', () => {
    void sellers.agree(7, 40);
    const request = http.expectOne('/api/v1/agreements/7/agree');
    expect(request.request.body).toEqual({ contract_document_id: 40 });
    request.flush({});
  });

  it('sends the reason to the closing action', () => {
    void sellers.close(7, 'suspend', 'Late deliveries');
    const request = http.expectOne('/api/v1/agreements/7/suspend');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({ reason: 'Late deliveries' });
    request.flush({});
  });

  it('turns the API error body into an ApiError', async () => {
    const result = sellers.close(7, 'suspend', 'x');
    http
      .expectOne('/api/v1/agreements/7/suspend')
      .flush(
        { code: 'AGREEMENT_STATUS', message: 'Not allowed' },
        { status: 409, statusText: 'Conflict' },
      );
    await expect(result).rejects.toBeInstanceOf(ApiError);
  });
});
