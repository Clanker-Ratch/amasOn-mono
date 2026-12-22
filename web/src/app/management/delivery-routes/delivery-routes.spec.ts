import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { DeliveryRoutesService } from './delivery-routes.service';
import { FakeDeliveryRoutesService } from './fake-delivery-routes.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';
import {
  MasterDataResource,
  MasterDataService,
  MasterRecord,
} from '../master-data/master-data.service';

/** Writes down the vehicles created and edited from Routes › Vehicles. */
class StubMasterData extends MasterDataService {
  readonly calls: { method: string; resource: MasterDataResource; id?: number; body: unknown }[] =
    [];
  /** Refuses the next save, as the API does. */
  failure: ApiError | null = null;
  async list(resource: MasterDataResource): Promise<MasterRecord[]> {
    return resource === 'warehouses'
      ? [
          { id: 1, active: true, name: 'Sevilla Este' },
          { id: 2, active: false, name: 'Old base' },
        ]
      : [];
  }
  async create(resource: MasterDataResource, body: Record<string, unknown>) {
    if (this.failure) throw this.failure;
    this.calls.push({ method: 'create', resource, body });
    return { id: 50, active: true, ...body };
  }
  async update(resource: MasterDataResource, id: number, body: Record<string, unknown>) {
    this.calls.push({ method: 'update', resource, id, body });
    return { id, active: true, ...body };
  }
  async deactivate() {}
}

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
        { provide: MasterDataService, useClass: StubMasterData },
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

  function type(page: HTMLElement, name: string, value: string): void {
    const input = page.querySelector<HTMLInputElement | HTMLSelectElement>(`[name="${name}"]`)!;
    input.value = value;
    input.dispatchEvent(new Event(input instanceof HTMLSelectElement ? 'change' : 'input'));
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

    it('receives a paid parcel and then proposes its vehicle', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/scan');

      await scan(page, 'AMS-100106');

      expect(text(page, '.scan-result [role=status]')).toBe('Received in the warehouse.');
      expect(text(page, '.scan-result .badge')).toBe('In the warehouse');
      expect(text(page, '.proposed-vehicle')).toBe('1234-ABC');

      await scan(page, 'AMS-100106');
      await vi.waitFor(() => expect(page.querySelector('.scan-result [role=status]')).toBeNull());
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

    it('creates a vehicle, available and with the mileage the product leaves out', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');
      button(page, 'New vehicle')!.click();
      await harness.fixture.whenStable();

      type(page, 'plate_number', '9999-ZZZ');
      type(page, 'type', 'minivan');
      type(page, 'warehouse_id', '1');
      type(page, 'max_load_kg', '800.5');
      button(page, 'Save')!.click();

      const stub = TestBed.inject(MasterDataService) as StubMasterData;
      await vi.waitFor(() => expect(text(page, '[role=status]')).toBe('The vehicle was created.'));
      expect(stub.calls).toEqual([
        {
          method: 'create',
          resource: 'vehicles',
          body: {
            mileage: 0,
            status: 'active',
            plate_number: '9999-ZZZ',
            type: 'minivan',
            warehouse_id: 1,
            make_model: null,
            max_load_kg: 800.5,
            max_volume_m3: null,
          },
        },
      ]);
    });

    it('edits a vehicle with its current values', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');
      const row = Array.from(
        page.querySelectorAll<HTMLTableRowElement>('.data-table tbody tr'),
      ).find((tr) => tr.textContent!.trim().startsWith('1234-ABC'))!;
      Array.from(row.querySelectorAll('button'))
        .find((candidate) => candidate.textContent!.trim() === 'Edit')!
        .click();
      await harness.fixture.whenStable();

      expect(page.querySelector<HTMLInputElement>('[name="plate_number"]')!.value).toBe('1234-ABC');
      type(page, 'max_load_kg', '1000');
      button(page, 'Save')!.click();

      const stub = TestBed.inject(MasterDataService) as StubMasterData;
      await vi.waitFor(() => expect(text(page, '[role=status]')).toBe('The vehicle was saved.'));
      expect(stub.calls[0]).toEqual(
        expect.objectContaining({ method: 'update', resource: 'vehicles', id: 1 }),
      );
      expect(stub.calls[0].body).toEqual(
        expect.objectContaining({ plate_number: '1234-ABC', max_load_kg: 1000, warehouse_id: 1 }),
      );
    });

    const options = (page: HTMLElement, name: string) =>
      Array.from(page.querySelectorAll(`[name="${name}"] option`)).map((option) =>
        option.textContent!.trim(),
      );

    async function edit(page: HTMLElement, plate: string): Promise<void> {
      const row = Array.from(
        page.querySelectorAll<HTMLTableRowElement>('.data-table tbody tr'),
      ).find((tr) => tr.textContent!.includes(plate))!;
      Array.from(row.querySelectorAll('button'))
        .find((candidate) => candidate.textContent!.trim() === 'Edit')!
        .click();
      await harness.fixture.whenStable();
    }

    it('shows the base and the type of each vehicle', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');

      const cells = Array.from(page.querySelectorAll('.data-table tbody tr')).map((row) =>
        Array.from(row.querySelectorAll('td'))
          .slice(0, 3)
          .map((cell) => cell.textContent!.trim()),
      );
      expect(cells).toContainEqual(['1234-ABC', 'Van', 'Sevilla Este']);
      expect(cells).toContainEqual(['9012-GHI', 'Motorbike', 'Sevilla Este']);
      expect(cells).toContainEqual(['3456-JKL', 'Van', 'Old base']);
    });

    it('offers vans and minivans and the active bases, with no base chosen', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');
      await press(page, 'New vehicle');

      expect(options(page, 'type')).toEqual(['Van', 'Minivan']);
      expect(options(page, 'warehouse_id')).toEqual(['Choose a base', 'Sevilla Este']);
      const base = page.querySelector<HTMLSelectElement>('[name="warehouse_id"]')!;
      expect(base.value).toBe('');
      expect(base.required).toBe(true);
    });

    it('keeps the type and the base an older vehicle already has', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/vehicles');

      await edit(page, '9012-GHI');
      expect(options(page, 'type')).toContain('Motorbike');
      expect(page.querySelector<HTMLSelectElement>('[name="type"]')!.value).toBe('motorbike');

      await press(page, 'Cancel');
      await edit(page, '3456-JKL');
      expect(page.querySelector<HTMLSelectElement>('[name="warehouse_id"]')!.value).toBe('2');
    });
  });

  describe('bases', () => {
    it('creates a base and shows why the API refuses one', async () => {
      const page = await openAs('logistics@amason.com', '/app/routes/bases');
      const stub = TestBed.inject(MasterDataService) as StubMasterData;
      expect(page.textContent).toContain('Sevilla Este');
      await press(page, 'New base');
      type(page, 'name', 'Málaga Puerto');
      type(page, 'address', 'Muelle 1');
      type(page, 'postal_code', '29001');
      type(page, 'city', 'Málaga');

      stub.failure = new ApiError(409, 'DUPLICATE_WAREHOUSE_NAME', 'raw message');
      await press(page, 'Save');
      await vi.waitFor(() =>
        expect(text(page, '[role=alert]')).toBe('A base with that name already exists'),
      );

      stub.failure = null;
      await press(page, 'Save');
      await vi.waitFor(() => expect(text(page, '[role=status]')).toBe('The base was created.'));
      expect(stub.calls).toEqual([
        {
          method: 'create',
          resource: 'warehouses',
          body: {
            name: 'Málaga Puerto',
            address: 'Muelle 1',
            postal_code: '29001',
            city: 'Málaga',
            latitude: null,
            longitude: null,
          },
        },
      ]);
    });
  });
});
