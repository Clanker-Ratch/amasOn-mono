import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiOrdersService } from './api-orders.service';

describe('ApiOrdersService', () => {
  let service: ApiOrdersService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiOrdersService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiOrdersService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('searches customers and products', async () => {
    const customers = service.customers(' acme ');
    http.expectOne('/api/v1/orders/customers?q=acme').flush([]);
    expect(await customers).toEqual([]);
    const products = service.products('');
    http.expectOne('/api/v1/store/products').flush([]);
    expect(await products).toEqual([]);
  });

  it('places the order', async () => {
    const order = {
      customer_id: 1,
      channel: 'phone' as const,
      lines: [{ product_id: 2, quantity: 3 }],
    };
    const placed = service.place(order);
    const request = http.expectOne('/api/v1/orders/manual');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual(order);
    request.flush({ invoice_emailed: true });
    expect((await placed).invoice_emailed).toBe(true);
  });
});
