import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiPickupPointsService } from './api-pickup-points.service';
import { PickupPoint } from './pickup-points.service';

const POINT: PickupPoint = {
  id: 1,
  name: 'amaSón Málaga Centro',
  address: 'Calle Larios 10',
  postal_code: '29005',
  city: 'Málaga',
  latitude: 36.7196,
  longitude: -4.4214,
  opening_hours: 'Mon-Fri 9:00-20:00, Sat 10:00-14:00',
};

describe('ApiPickupPointsService', () => {
  let points: ApiPickupPointsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiPickupPointsService, provideHttpClient(), provideHttpClientTesting()],
    });
    points = TestBed.inject(ApiPickupPointsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('reads the active points from the public endpoint', async () => {
    const active = points.active();

    const request = http.expectOne('/api/v1/public/pickup-points');
    expect(request.request.method).toBe('GET');
    request.flush([POINT]);

    expect(await active).toEqual([POINT]);
  });

  it('rejects when the API fails, so the map shows its error', async () => {
    const active = points.active();

    http
      .expectOne('/api/v1/public/pickup-points')
      .flush(
        { code: 'INTERNAL', message: 'Database unavailable' },
        { status: 500, statusText: 'Server Error' },
      );

    await expect(active).rejects.toBeTruthy();
  });
});
