import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiStoreOrdersService } from './api-store-orders.service';

describe('ApiStoreOrdersService', () => {
  let service: ApiStoreOrdersService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiStoreOrdersService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiStoreOrdersService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('posts the cart lines', async () => {
    const lines = [{ product_id: 1, quantity: 2 }];
    const placed = service.place(lines);

    const request = http.expectOne('/api/v1/store/orders');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({ lines });
    request.flush({
      order: { id: 5, number: 'W-ABC', status: 'registered', total_cents: 2420 },
      shipment: { tracking_code: 'AMS-1', amount_cents: 290 },
      shipping_cents: 351,
      total_cents: 2771,
    });

    expect((await placed).total_cents).toBe(2771);
  });

  it('creates a signed payment link for the same order', async () => {
    const link = service.paymentLink(5);
    const request = http.expectOne('/api/v1/store/orders/5/payment-link');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toBeNull();
    request.flush({
      url: 'https://demo.example/api/v1/payments/redsys/checkout/123?proof=fixture',
    });
    expect(await link).toContain('proof=fixture');
  });

  it('reads the order status even before deferred fulfilment creates a shipment', async () => {
    const receipt = service.receipt(5);
    const request = http.expectOne('/api/v1/store/orders/5');
    expect(request.request.method).toBe('GET');
    request.flush({
      order: { id: 5, number: 'W-ABC', status: 'registered', total_cents: 2420 },
      shipment: null,
      shipping_cents: 351,
      total_cents: 2771,
      payment_status: 'pending',
      payment_matches_total: true,
    });
    expect((await receipt).shipment).toBeNull();
  });

  it('turns a refusal into an ApiError with its code', async () => {
    const placed = service.place([{ product_id: 1, quantity: 9 }]);

    http
      .expectOne('/api/v1/store/orders')
      .flush(
        { code: 'OUT_OF_STOCK', message: 'Not enough stock of product 1' },
        { status: 422, statusText: 'Unprocessable Entity' },
      );

    const error = await placed.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).code).toBe('OUT_OF_STOCK');
  });
});
