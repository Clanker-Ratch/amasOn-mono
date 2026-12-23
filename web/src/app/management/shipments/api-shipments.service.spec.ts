import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiShipmentsService } from './api-shipments.service';
import { CustomersNotAllowedError, NewShipment, ShipmentNotFoundError } from './shipments.service';

describe('ApiShipmentsService', () => {
  let shipments: ApiShipmentsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiShipmentsService, provideHttpClient(), provideHttpClientTesting()],
    });
    shipments = TestBed.inject(ApiShipmentsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  const notFound = { code: 'NOT_FOUND', message: 'Shipment not found' };
  const forbidden = { code: 'PERMISSION_DENIED', message: 'Permission denied' };

  it('reads the active rates', async () => {
    const rates = shipments.rates();
    const body = [
      {
        id: 1,
        type: 'parcel',
        name: 'Small parcel',
        max_weight_grams: 2000,
        max_length_cm: 40,
        max_width_cm: 30,
        max_height_cm: 20,
        price_cents: 490,
      },
    ];

    http.expectOne('/api/v1/rates').flush(body);

    expect(await rates).toEqual(body);
  });

  it('reads every customer page and keeps the id and the name', async () => {
    const customers = shipments.customers();
    const page = (from: number, count: number) =>
      Array.from({ length: count }, (_, index) => ({
        id: from + index,
        active: true,
        name: `Customer ${from + index}`,
        tax_id: 'B12345678',
      }));

    http.expectOne('/api/v1/customers?limit=100&offset=0').flush(page(1, 100));
    // The second page is asked for only after the first one arrives.
    const second = await vi.waitFor(() => http.expectOne('/api/v1/customers?limit=100&offset=100'));
    second.flush(page(101, 2));

    const result = await customers;
    expect(result).toHaveLength(102);
    expect(result[101]).toEqual({ id: 102, name: 'Customer 102' });
  });

  it('says when the user may not read the customers', async () => {
    const customers = shipments.customers();

    http
      .expectOne('/api/v1/customers?limit=100&offset=0')
      .flush(forbidden, { status: 403, statusText: 'Forbidden' });

    await expect(customers).rejects.toBeInstanceOf(CustomersNotAllowedError);
  });

  it('lists the newest shipments, filtered by status when asked', async () => {
    const all = shipments.list();
    http.expectOne('/api/v1/shipments?limit=100').flush([]);
    expect(await all).toEqual([]);

    const delivered = shipments.list('delivered');
    http.expectOne('/api/v1/shipments?limit=100&status=delivered').flush([]);
    expect(await delivered).toEqual([]);
  });

  it('reads one shipment and turns a 404 into ShipmentNotFoundError', async () => {
    const missing = shipments.shipment(9);

    http.expectOne('/api/v1/shipments/9').flush(notFound, { status: 404, statusText: 'Not Found' });

    await expect(missing).rejects.toBeInstanceOf(ShipmentNotFoundError);
  });

  it('registers a shipment and keeps the API message when it refuses it', async () => {
    const input: NewShipment = {
      customer_id: 1,
      type: 'parcel',
      weight_grams: 1200,
      length_cm: 30,
      width_cm: 20,
      height_cm: 10,
      sender_name: 'Ferretería López',
      sender_address: 'Calle Larga 12',
      sender_postal_code: '41001',
      sender_city: 'Sevilla',
      collect_at_sender: true,
      drop_off_point_id: null,
      delivery_point_id: null,
      recipient_name: 'Jorge Martín',
      recipient_phone: '600000000',
      recipient_email: null,
      recipient_address: 'Avenida de Andalucía 5',
      recipient_postal_code: '41001',
      recipient_city: 'Sevilla',
    };
    const created = shipments.create(input);

    const request = http.expectOne({ method: 'POST', url: '/api/v1/shipments' });
    expect(request.request.body).toEqual(input);
    request.flush(
      { code: 'VALIDATION_ERROR', message: 'Invalid recipient phone' },
      { status: 422, statusText: 'Unprocessable Entity' },
    );

    const error = await created.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).message).toBe('Invalid recipient phone');
  });

  it('changes the status with its comment', async () => {
    const changed = shipments.changeStatus(4, 'incident', 'Broken box');

    const request = http.expectOne({ method: 'PATCH', url: '/api/v1/shipments/4/status' });
    expect(request.request.body).toEqual({ status: 'incident', comment: 'Broken box' });
    request.flush({ id: 4, status: 'incident' });

    expect(await changed).toMatchObject({ status: 'incident' });
  });
});
