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

  it('patches or clears the two pickup points', async () => {
    const patched = service.updatePoints(4, 10, null);
    const request = http.expectOne('/api/v1/orders/4');
    expect(request.request.method).toBe('PATCH');
    expect(request.request.body).toEqual({
      origin_pickup_point_id: 10,
      destination_pickup_point_id: null,
    });
    request.flush({ id: 4, origin_pickup_point_id: 10, destination_pickup_point_id: null });
    expect((await patched).destination_pickup_point_id).toBeNull();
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
