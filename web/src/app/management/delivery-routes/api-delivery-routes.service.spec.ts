import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiDeliveryRoutesService } from './api-delivery-routes.service';
import { UnknownQrCodeError } from './delivery-routes.service';

describe('ApiDeliveryRoutesService', () => {
  let service: ApiDeliveryRoutesService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiDeliveryRoutesService, provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiDeliveryRoutesService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('sends the scanned QR code', async () => {
    const scanned = service.scan('AMS-100101');

    const request = http.expectOne({ method: 'POST', url: '/api/v1/warehouse/scan' });
    expect(request.request.body).toEqual({ qr_code: 'AMS-100101' });
    request.flush({ shipment: { id: 1 }, suggested_vehicle: null, alternatives: [] });

    expect((await scanned).shipment.id).toBe(1);
  });

  it('turns an unknown QR code into its own error', async () => {
    const scanned = service.scan('NOPE');

    http
      .expectOne('/api/v1/warehouse/scan')
      .flush({ code: 'NOT_FOUND', message: 'Shipment not found' }, { status: 404, statusText: '' });

    await expect(scanned).rejects.toBeInstanceOf(UnknownQrCodeError);
  });

  it('assigns the vehicle picked', async () => {
    const assigned = service.assign(7, 2);

    const request = http.expectOne({
      method: 'POST',
      url: '/api/v1/warehouse/shipments/7/assignment',
    });
    expect(request.request.body).toEqual({ vehicle_id: 2 });
    request.flush({ shipment_id: 7, status: 'assigned', vehicle: { id: 2 } });

    await assigned;
  });

  it('keeps the message of a refused assignment', async () => {
    const assigned = service.assign(7, 2);

    http
      .expectOne('/api/v1/warehouse/shipments/7/assignment')
      .flush(
        { code: 'VEHICLE_OVERLOADED', message: 'The parcel does not fit in the vehicle' },
        { status: 409, statusText: '' },
      );

    await expect(assigned).rejects.toThrow('The parcel does not fit in the vehicle');
  });

  it('reads and proposes the routes of today', async () => {
    const routes = service.routes();
    http.expectOne({ method: 'GET', url: '/api/v1/routes' }).flush([]);
    expect(await routes).toEqual([]);

    const proposed = service.propose();
    http.expectOne({ method: 'POST', url: '/api/v1/routes/propose' }).flush([]);
    expect(await proposed).toEqual([]);
  });

  it.each([
    ['reorder', { stops: [3, 1, 2] }],
    ['confirm', { status: 'confirmed' }],
  ] as const)('%s patches the route', async (method, body) => {
    const changed = method === 'reorder' ? service.reorder(5, [3, 1, 2]) : service.confirm(5);

    const request = http.expectOne({ method: 'PATCH', url: '/api/v1/routes/5' });
    expect(request.request.body).toEqual(body);
    request.flush({ id: 5 });

    expect((await changed).id).toBe(5);
  });

  it('asks for the whole fleet in one page', async () => {
    const vehicles = service.vehicles();

    const request = http.expectOne((req) => req.url === '/api/v1/vehicles');
    expect(request.request.params.get('limit')).toBe('100');
    request.flush([]);

    await vehicles;
  });

  it.each([
    [true, 'active'],
    [false, 'in_workshop'],
  ] as const)('sets the availability %s as the status %s', async (available, status) => {
    const changed = service.setAvailable(7, available);

    const request = http.expectOne({ method: 'PATCH', url: '/api/v1/vehicles/7' });
    expect(request.request.body).toEqual({ status });
    request.flush({ id: 7, status });

    expect((await changed).status).toBe(status);
  });
});
