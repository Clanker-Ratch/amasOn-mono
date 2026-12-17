import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiCatalogueService } from './api-catalogue.service';

const API_PRODUCT = {
  id: 1,
  reference: 'CER-001',
  name: 'Taza de cerámica',
  description: 'Taza de 350 ml esmaltada a mano.',
  price_cents: 1200,
  vat_rate: 21,
  seller: 'Cerámica Larios',
  in_stock: true,
};

describe('ApiCatalogueService', () => {
  let catalogue: ApiCatalogueService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiCatalogueService, provideHttpClient(), provideHttpClientTesting()],
    });
    catalogue = TestBed.inject(ApiCatalogueService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('searches the public endpoint with the trimmed text', async () => {
    const found = catalogue.search({ text: '  taza ' });

    const request = http.expectOne((r) => r.url === '/api/v1/store/products');
    expect(request.request.method).toBe('GET');
    expect(request.request.params.get('q')).toBe('taza');
    request.flush([API_PRODUCT]);

    expect(await found).toEqual([{ ...API_PRODUCT, category: null }]);
  });

  it('lists every product without text and never sends the category the API rejects', async () => {
    const found = catalogue.search({ categoryId: 2 });

    const request = http.expectOne((r) => r.url === '/api/v1/store/products');
    expect(request.request.params.keys()).toEqual([]);
    request.flush([]);

    expect(await found).toEqual([]);
  });

  it('reads one product', async () => {
    const product = catalogue.product(1);

    http.expectOne('/api/v1/store/products/1').flush(API_PRODUCT);

    expect(await product).toEqual({ ...API_PRODUCT, category: null });
  });

  it('answers null when the product is not for sale', async () => {
    const product = catalogue.product(6);

    http
      .expectOne('/api/v1/store/products/6')
      .flush(
        { code: 'NOT_FOUND', message: 'Product not found' },
        { status: 404, statusText: 'Not Found' },
      );

    expect(await product).toBeNull();
  });

  it('rejects other failures, so the page shows its error', async () => {
    const product = catalogue.product(1);

    http
      .expectOne('/api/v1/store/products/1')
      .flush(
        { code: 'INTERNAL', message: 'Database unavailable' },
        { status: 500, statusText: 'Server Error' },
      );

    await expect(product).rejects.toBeTruthy();
  });

  it('has no featured products or categories until the database has them', async () => {
    expect(await catalogue.featured()).toEqual([]);
    expect(await catalogue.categories()).toEqual([]);
  });
});
