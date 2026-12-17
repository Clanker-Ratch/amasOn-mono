import { TestBed } from '@angular/core/testing';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from './app.routes';
import { AuthService } from './auth/auth.service';
import { FakeAuthService } from './auth/fake-auth.service';
import { FakePickupPointsService } from './public/pickup-points/fake-pickup-points.service';
import { PickupPointsService } from './public/pickup-points/pickup-points.service';
import { DashboardService } from './management/home/dashboard.service';
import { FakeDashboardService } from './management/home/fake-dashboard.service';
import { AlertsService } from './management/alerts/alerts.service';
import { FakeAlertsService } from './management/alerts/fake-alerts.service';

describe('App routes', () => {
  beforeEach(() => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: PickupPointsService, useClass: FakePickupPointsService },
      ],
    });
  });

  it('sends a visitor without a session to the login page and keeps the page asked for', async () => {
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/app/mail');

    expect(TestBed.inject(Router).url).toBe('/login?returnUrl=%2Fapp%2Fmail');
  });

  it('opens the management web for a logged-in employee', async () => {
    await TestBed.inject(AuthService).login('sales@amason.com', 'secret');
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/');

    expect(TestBed.inject(Router).url).toBe('/app');
  });

  it('keeps a section closed to a user without its permission', async () => {
    await TestBed.inject(AuthService).login('sales@amason.com', 'secret');
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/app/audit-log');

    expect(TestBed.inject(Router).url).toBe('/app');
  });

  it('opens a section the user has permission for', async () => {
    await TestBed.inject(AuthService).login('logistics@amason.com', 'secret');
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/app/tracking');

    expect(TestBed.inject(Router).url).toBe('/app/tracking');
    expect(harness.routeNativeElement?.textContent).toContain('Live map');
  });

  it('sends a driver without a session to the login page and back to the driver app', async () => {
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/driver');

    expect(TestBed.inject(Router).url).toBe('/login?returnUrl=%2Fdriver');
  });

  it('opens the driver app for a logged-in employee', async () => {
    await TestBed.inject(AuthService).login('delivery@amason.com', 'secret');
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/driver');

    expect(TestBed.inject(Router).url).toBe('/driver');
    expect(harness.routeNativeElement?.textContent).toContain("Today's route");
  });

  it('keeps the pickup points map public', async () => {
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/pickup-points');

    expect(TestBed.inject(Router).url).toBe('/pickup-points');
  });

  it('keeps the client preview public', async () => {
    const harness = await RouterTestingHarness.create();

    await harness.navigateByUrl('/preview');

    expect(TestBed.inject(Router).url).toBe('/preview/send');
  });
});
