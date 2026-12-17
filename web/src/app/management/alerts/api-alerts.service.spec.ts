import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiAlertsService } from './api-alerts.service';

describe('ApiAlertsService', () => {
  let alerts: ApiAlertsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiAlertsService, provideHttpClient(), provideHttpClientTesting()],
    });
    alerts = TestBed.inject(ApiAlertsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists the alerts with the unread count', async () => {
    const list = alerts.list();

    const request = http.expectOne('/api/v1/alerts');
    expect(request.request.method).toBe('GET');
    request.flush({ unread: 0, alerts: [] });

    expect(await list).toEqual({ unread: 0, alerts: [] });
  });

  it('lists only the unread alerts when asked', async () => {
    const list = alerts.list(true);

    http.expectOne('/api/v1/alerts?unread=true').flush({ unread: 0, alerts: [] });

    await list;
  });

  it('marks an alert as read without a body', async () => {
    const done = alerts.markRead(7);

    const request = http.expectOne('/api/v1/alerts/7/read');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toBeNull();
    request.flush(null, { status: 204, statusText: 'No Content' });

    await expect(done).resolves.toBeUndefined();
  });

  it('turns a 404 into an ApiError', async () => {
    const done = alerts.markRead(8);

    http
      .expectOne('/api/v1/alerts/8/read')
      .flush(
        { code: 'not_found', message: 'alert not found' },
        { status: 404, statusText: 'Not Found' },
      );

    await expect(done).rejects.toBeInstanceOf(ApiError);
  });
});
