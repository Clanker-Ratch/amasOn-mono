import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { DeliveryRoutesService } from './delivery-routes.service';
import { FakeDeliveryRoutesService } from './fake-delivery-routes.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

describe('Routes section', () => {
  let harness: RouterTestingHarness;

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: DeliveryRoutesService, useClass: FakeDeliveryRoutesService },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string, url: string): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl(url);
    await vi.waitFor(() => expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/));
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  const button = (page: HTMLElement, text: string) =>
    Array.from(page.querySelectorAll<HTMLButtonElement>('button')).find((candidate) =>
      candidate.textContent!.trim().startsWith(text),
    );

  async function press(page: HTMLElement, text: string): Promise<void> {
    button(page, text)!.click();
    await harness.fixture.whenStable();
  }

  async function scan(page: HTMLElement, code: string): Promise<void> {
    page.querySelector<HTMLInputElement>('.scan-form input')!.value = code;
    await press(page, 'Find');
    await vi.waitFor(() => expect(page.querySelector('.scan-result, [role=alert]')).not.toBeNull());
  }

  const text = (page: HTMLElement, selector: string) =>
    page.querySelector(selector)?.textContent?.replace(/\s+/g, ' ').trim();

  describe('warehouse scan', () => {
    it('shows the proposed vehicle in large type and accepts it', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/scan');

      await scan(page, 'ams-100104');
      expect(text(page, '.proposed-vehicle')).toBe('1234-ABC');
      await press(page, 'Accept 1234-ABC');

      await vi.waitFor(() =>
        expect(text(page, '[role=status]')).toBe('AMS-100104 goes in 1234-ABC.'),
      );
      expect(page.querySelector('.scan-result')).toBeNull();
      expect(window.document.activeElement).toBe(page.querySelector('.scan-form input'));
    });

    it('lets the operator put the parcel in another vehicle', async () => {
      const service = TestBed.inject(DeliveryRoutesService);
      const assign = vi.spyOn(service, 'assign');
      const page = await openAs('logistics@amason.com', '/app/routes/scan');

      await scan(page, 'AMS-100103');
      const other = page.querySelector<HTMLSelectElement>('.choices select')!;
      other.value = '3';
      await press(page, 'Use this one');

      await vi.waitFor(() => expect(assign).toHaveBeenCalledExactlyOnceWith(103, 3));
    });

    it('says so when no shipment has the code', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/scan');

      await scan(page, 'AMS-999999');

      expect(text(page, '[role=alert]')).toBe('No shipment has this QR code.');
    });

    it('only offers vehicles that can carry the parcel', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/scan');

      await scan(page, 'AMS-100105');

      const options = Array.from(page.querySelectorAll('.choices option')).map((option) =>
        option.textContent!.trim(),
      );
      expect(options.some((option) => option.includes('motorbike'))).toBe(false);
    });
  });

  describe("today's routes", () => {
    it('proposes the routes from the parcels assigned', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes');
      expect(page.textContent).toContain('There are no routes for today yet');

      await press(page, 'Propose routes');

      await vi.waitFor(() => expect(text(page, '[role=status]')).toBe('2 routes proposed.'));
      const vans = Array.from(page.querySelectorAll('.route-card h2')).map((h2) =>
        h2.textContent!.trim(),
      );
      expect(vans).toEqual(['1234-ABC', '5678-DEF']);
    });

    it('reorders the stops of a proposed route', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes');
      await press(page, 'Propose routes');
      await vi.waitFor(() => expect(page.querySelector('.stops')).not.toBeNull());

      page.querySelector<HTMLButtonElement>('[aria-label="Move AMS-100102 up"]')!.click();

      await vi.waitFor(() => expect(text(page, '.route-card .stops li strong')).toBe('AMS-100102'));
    });

    it('confirms a route, which then cannot be changed', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes');
      await press(page, 'Propose routes');
      await vi.waitFor(() => expect(button(page, 'Confirm route')).toBeDefined());

      await press(page, 'Confirm route');

      await vi.waitFor(() =>
        expect(text(page, '[role=status]')).toBe('Route of 1234-ABC confirmed.'),
      );
      const first = page.querySelector('.route-card')!;
      expect(first.textContent).toContain('Confirmed');
      expect(first.querySelector('.stops button')).toBeNull();
    });
  });

  describe('vehicles', () => {
    it('lists every vehicle as available or not', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');

      const rows = Array.from(page.querySelectorAll('.data-table tbody tr')).map((row) =>
        row.textContent!.replace(/\s+/g, ' ').trim(),
      );
      expect(rows).toHaveLength(4);
      expect(rows.find((row) => row.startsWith('3456-JKL'))).toContain('Not available');
      expect(rows.find((row) => row.startsWith('1234-ABC'))).toContain('Available');
    });

    it('takes a vehicle out of routes and brings it back', async () => {
      const service = TestBed.inject(DeliveryRoutesService);
      const setAvailable = vi.spyOn(service, 'setAvailable');
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');
      const row = (plate: string) =>
        Array.from(page.querySelectorAll<HTMLTableRowElement>('.data-table tbody tr')).find((tr) =>
          tr.textContent!.trim().startsWith(plate),
        )!;

      row('1234-ABC').querySelector('button')!.click();
      await vi.waitFor(() =>
        expect(text(page, '[role=status]')).toBe('1234-ABC is out of routes.'),
      );
      expect(setAvailable).toHaveBeenLastCalledWith(1, false);
      expect(row('1234-ABC').textContent).toContain('Not available');

      row('3456-JKL').querySelector('button')!.click();
      await vi.waitFor(() =>
        expect(text(page, '[role=status]')).toBe('3456-JKL is available for routes.'),
      );
      expect(setAvailable).toHaveBeenLastCalledWith(4, true);
      expect(row('3456-JKL').querySelector('.badge')!.textContent!.trim()).toBe('Available');
    });

    it('says so when the change fails and keeps the list', async () => {
      const service = TestBed.inject(DeliveryRoutesService);
      vi.spyOn(service, 'setAvailable').mockRejectedValue(new Error('offline'));
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');

      button(page, 'Mark not available')!.click();

      await vi.waitFor(() =>
        expect(text(page, '[role=alert]')).toBe('Could not change 1234-ABC. Try again.'),
      );
      expect(page.querySelectorAll('.data-table tbody tr')).toHaveLength(4);
    });
  });
});
