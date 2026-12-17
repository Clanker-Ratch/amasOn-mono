import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiDashboardService } from './api-dashboard.service';

describe('ApiDashboardService', () => {
  it("asks for today's dashboard", async () => {
    TestBed.configureTestingModule({
      providers: [ApiDashboardService, provideHttpClient(), provideHttpClientTesting()],
    });
    const http = TestBed.inject(HttpTestingController);

    const today = TestBed.inject(ApiDashboardService).today();
    http
      .expectOne({ method: 'GET', url: '/api/v1/dashboard/today' })
      .flush({ date: '2026-12-17', pending: [] });

    expect(await today).toEqual({ date: '2026-12-17', pending: [] });
    http.verify();
  });
});
