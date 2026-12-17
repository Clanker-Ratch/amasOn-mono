import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiMarketplaceService } from './api-marketplace.service';

describe('ApiMarketplaceService', () => {
  let marketplace: ApiMarketplaceService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiMarketplaceService, provideHttpClient(), provideHttpClientTesting()],
    });
    marketplace = TestBed.inject(ApiMarketplaceService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists products without empty filters', async () => {
    const products = marketplace.products({ q: '   ' });

    const request = http.expectOne((req) => req.url === '/api/v1/marketplace/products');
    expect(request.request.params.keys()).toEqual([]);
    request.flush([]);

    expect(await products).toEqual([]);
  });

  it('sends every filter it is given', async () => {
    const products = marketplace.products({ sellerId: 20, q: ' Sol ', active: false });

    const request = http.expectOne((req) => req.url === '/api/v1/marketplace/products');
    const params = request.request.params;
    expect(params.get('seller_id')).toBe('20');
    expect(params.get('q')).toBe('Sol');
    expect(params.get('active')).toBe('false');
    request.flush([]);
    await products;
  });

  it('withdraws a product with an optional reason', async () => {
    const withdrawn = marketplace.withdrawProduct(40, '');

    const request = http.expectOne('/api/v1/marketplace/products/40/withdraw');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({});
    request.flush({ id: 40 });
    await withdrawn;
  });

  it('withdraws a seller with its reason', async () => {
    const withdrawn = marketplace.withdrawSeller(20, ' Breach ');

    const request = http.expectOne('/api/v1/marketplace/sellers/20/withdraw');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({ reason: 'Breach' });
    request.flush({
      seller_id: 20,
      agreement_id: 30,
      agreement_status: 'suspended',
      withdrawn_product_ids: [],
    });
    await withdrawn;
  });
});
