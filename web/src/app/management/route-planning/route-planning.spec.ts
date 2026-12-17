import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { PlannedRoute, PlannedStop, RoutePlanningService } from './route-planning.service';

function stop(id: number, name: string): PlannedStop {
  return {
    id,
    order: id,
    type: 'delivery',
    status: 'pending',
    shipment_id: 100 + id,
    tracking_code: `AMS-${100 + id}`,
    name,
    address: 'Street 1',
    city: 'Málaga',
    estimated_time: `2026-12-18T09:${10 + id}:00+01:00`,
  };
}

function route(status: PlannedRoute['status'] = 'proposed'): PlannedRoute {
  return {
    id: 7,
    status,
    date: '2026-12-18',
    vehicle: { id: 1, plate_number: '1111AAA' },
    driver: { id: 1, name: 'Ana Driver', email: 'driver@amason.com' },
    stops: [stop(1, 'First'), stop(2, 'Second'), stop(3, 'Third')],
  };
}

/** Keeps one route in memory and records what the page asks for. */
class StubRoutePlanning extends RoutePlanningService {
  current: PlannedRoute[] = [];
  readonly calls: string[] = [];
  failWith: Error | null = null;

  async routes(date: string) {
    this.calls.push(`routes ${date}`);
    return this.current;
  }

  async propose(date: string) {
    this.calls.push(`propose ${date}`);
    this.current = [route()];
    return this.current;
  }

  async reorder(routeId: number, stopIds: readonly number[]) {
    this.calls.push(`reorder ${routeId} ${stopIds.join(',')}`);
    if (this.failWith) throw this.failWith;
    const stops = stopIds.map((id) => this.current[0].stops.find((s) => s.id === id)!);
    this.current = [{ ...this.current[0], stops }];
    return this.current[0];
  }

  async confirm(routeId: number) {
    this.calls.push(`confirm ${routeId}`);
    this.current = [{ ...this.current[0], status: 'confirmed' }];
    return this.current[0];
  }
}

describe('Route planning page', () => {
  let harness: RouterTestingHarness;
  let stub: StubRoutePlanning;

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubRoutePlanning();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: RoutePlanningService, useValue: stub },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function open(email = 'logistics@amason.com'): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl('/app/routes');
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  const names = (page: HTMLElement) =>
    Array.from(page.querySelectorAll('.stops li strong')).map((el) => el.textContent?.trim());

  it('says so when the day has no routes', async () => {
    const page = await open();

    expect(page.textContent).toContain('There are no routes for this day');
  });

  it('proposes the routes of the chosen day', async () => {
    const page = await open();

    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await settle();

    expect(stub.calls.at(-1)).toMatch(/^propose \d{4}-\d{2}-\d{2}$/);
    expect(page.querySelector('.route h2')?.textContent).toBe('1111AAA');
    expect(page.querySelector('.status')?.textContent).toContain('Proposed');
    expect(names(page)).toEqual(['First', 'Second', 'Third']);
  });

  it('shows the expected arrival at each stop', async () => {
    stub.current = [route()];
    const page = await open();

    const times = Array.from(page.querySelectorAll('time.eta')).map((el) => el.textContent?.trim());
    expect(times).toEqual(['09:11', '09:12', '09:13']);
  });

  it('saves the order when a stop moves', async () => {
    stub.current = [route()];
    const page = await open();

    page.querySelectorAll<HTMLButtonElement>('.down')[0].click();
    await settle();

    expect(stub.calls.at(-1)).toBe('reorder 7 2,1,3');
    expect(names(page)).toEqual(['Second', 'First', 'Third']);
    // The first stop cannot go up and the last cannot go down.
    expect(page.querySelectorAll<HTMLButtonElement>('.up')[0].disabled).toBe(true);
    expect(page.querySelectorAll<HTMLButtonElement>('.down')[2].disabled).toBe(true);
  });

  it('confirms a route and then freezes its stops', async () => {
    stub.current = [route()];
    const page = await open();

    page.querySelector<HTMLButtonElement>('.confirm')!.click();
    await settle();

    expect(stub.calls.at(-1)).toBe('confirm 7');
    expect(page.querySelector('.status')?.textContent).toContain('Confirmed');
    expect(page.querySelector('.confirm')).toBeNull();
    expect(page.querySelector('.reorder')).toBeNull();
  });

  it('shows the API message when a change is refused', async () => {
    stub.current = [route()];
    stub.failWith = new ApiError(
      409,
      'STOPS_CHANGED',
      'The stops sent are not the stops of the route',
    );
    const page = await open();

    page.querySelectorAll<HTMLButtonElement>('.down')[0].click();
    await settle();

    expect(page.querySelector('[role=alert]')?.textContent).toContain('not the stops of the route');
  });

  it('is closed to employees without the permission', async () => {
    await open('sales@amason.com');

    expect(harness.routeNativeElement?.textContent).not.toContain('Propose routes');
  });
});
