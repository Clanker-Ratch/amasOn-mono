import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../api/api-error';
import { ApiSellerProductsService } from './api-seller-products.service';
import { SellerProduct } from './seller-products.service';

const PRODUCT: SellerProduct = {
  id: 4,
  reference: 'HON-1',
  name: 'Honey',
  description: null,
  price_cents: 650,
  vat_rate: 10,
  weight_g: 500,
  length_cm: 15,
  width_cm: 10,
  height_cm: 12,
  stock: 12,
  active: true,
};

describe('ApiSellerProductsService', () => {
  let service: ApiSellerProductsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiSellerProductsService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiSellerProductsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists the seller products', async () => {
    const list = service.list();
    const request = http.expectOne('/api/v1/seller/products');
    expect(request.request.method).toBe('GET');
    request.flush([PRODUCT]);
    expect(await list).toEqual([PRODUCT]);
  });

  it('publishes a product', async () => {
    const created = service.create({ reference: 'HON-1', name: 'Honey', price_cents: 650 });
    const request = http.expectOne('/api/v1/seller/products');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({ reference: 'HON-1', name: 'Honey', price_cents: 650 });
    request.flush(PRODUCT, { status: 201, statusText: 'Created' });
    expect(await created).toEqual(PRODUCT);
  });

  it('sends only the changed fields when editing', async () => {
    const updated = service.update(4, { active: false });
    const request = http.expectOne('/api/v1/seller/products/4');
    expect(request.request.method).toBe('PATCH');
    expect(request.request.body).toEqual({ active: false });
    request.flush({ ...PRODUCT, active: false });
    expect((await updated).active).toBe(false);
  });

  it('turns the API error body into an ApiError', async () => {
    const created = service.create({ reference: 'HON-1', name: 'Honey', price_cents: 650 });
    http
      .expectOne('/api/v1/seller/products')
      .flush(
        { code: 'REFERENCE_TAKEN', message: 'Reference taken' },
        { status: 409, statusText: 'Conflict' },
      );
    await expect(created).rejects.toBeInstanceOf(ApiError);
  });
});
