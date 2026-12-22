import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiPrepaidShipmentsService } from './api-prepaid-shipments.service';
import { PrepaidParcel, Receipt } from './prepaid-shipments.service';

const PARCEL: PrepaidParcel = {
  type: 'parcel',
  weight_grams: 2500,
  length_cm: 30,
  width_cm: 20,
  height_cm: 10,
};

const RECEIPT: Receipt = {
  tracking_code: 'AMS-000123',
  drop_off_code: 'QR-AMS-000123',
  status: 'awaiting_drop_off',
  amount_cents: 650,
  paid_at: '2026-12-17T12:00:00+01:00',
  recipient_city: 'Sevilla',
  collect_at_sender: false,
  delivery_point: null,
  drop_off_point: {
    name: 'amaSón Málaga Centro',
    address: 'Calle Larios 10',
    postal_code: '29005',
    city: 'Málaga',
  },
};

describe('ApiPrepaidShipmentsService', () => {
  let service: ApiPrepaidShipmentsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiPrepaidShipmentsService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiPrepaidShipmentsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('asks the API for the quote of the parcel', async () => {
    const quote = service.quote(PARCEL);

    const request = http.expectOne('/api/v1/shipments/prepaid/quote');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual(PARCEL);
    request.flush({ price_cents: 650, rate: { id: 1, name: 'Standard' } });

    expect((await quote).price_cents).toBe(650);
  });

  it('turns a refused quote into an ApiError with its code', async () => {
    const quote = service.quote(PARCEL);

    http
      .expectOne('/api/v1/shipments/prepaid/quote')
      .flush(
        { code: 'NO_APPLICABLE_RATE', message: 'No active rate fits this shipment' },
        { status: 422, statusText: 'Unprocessable Entity' },
      );

    const error = await quote.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).code).toBe('NO_APPLICABLE_RATE');
  });

  it('registers the prepaid shipment', async () => {
    const body = {
      ...PARCEL,
      sender_name: 'Ana',
      sender_address: 'Calle Mayor 1',
      sender_postal_code: '29005',
      sender_city: 'Málaga',
      collect_at_sender: false,
      drop_off_point_id: 1,
      delivery_point_id: null,
      recipient_name: 'Luis',
      recipient_phone: null,
      recipient_email: null,
      recipient_address: 'Avenida de la Constitución 2',
      recipient_postal_code: '41001',
      recipient_city: 'Sevilla',
    };
    const prepayment = service.prepay(body);

    const request = http.expectOne('/api/v1/shipments/prepaid');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual(body);
    request.flush({
      tracking_code: 'AMS-000123',
      amount_cents: 650,
      payment_url: 'https://example.test/pay',
    });

    expect((await prepayment).tracking_code).toBe('AMS-000123');
  });

  it('reads the receipt of a paid shipment', async () => {
    const receipt = service.receipt('AMS-000123');

    const request = http.expectOne('/api/v1/shipments/prepaid/AMS-000123/receipt');
    expect(request.request.method).toBe('GET');
    request.flush(RECEIPT);

    expect(await receipt).toEqual(RECEIPT);
  });

  it('reads the shipments of the customer', async () => {
    const mine = service.mine();

    const request = http.expectOne('/api/v1/account/shipments');
    expect(request.request.method).toBe('GET');
    request.flush([]);

    expect(await mine).toEqual([]);
  });

  it('resolves to null while the payment is pending', async () => {
    const receipt = service.receipt('AMS-000123');

    http.expectOne('/api/v1/shipments/prepaid/AMS-000123/receipt').flush(
      {
        code: 'PAYMENT_PENDING',
        message: 'The receipt is available once the payment is confirmed',
      },
      { status: 409, statusText: 'Conflict' },
    );

    expect(await receipt).toBeNull();
  });

  it('rejects any other failure', async () => {
    const receipt = service.receipt('AMS-000123');

    http
      .expectOne('/api/v1/shipments/prepaid/AMS-000123/receipt')
      .flush(
        { code: 'NOT_FOUND', message: 'Shipment not found' },
        { status: 404, statusText: 'Not Found' },
      );

    await expect(receipt).rejects.toBeInstanceOf(ApiError);
  });
});
