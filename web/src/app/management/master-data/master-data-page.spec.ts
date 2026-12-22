import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAdminAuthService, FakeAuthService } from '../../auth/fake-auth.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { CUSTOMERS, toBody } from './kinds';
import {
  MasterDataFilters,
  MasterDataResource,
  MasterDataService,
  MasterRecord,
} from './master-data.service';

/** Keeps the records in memory and writes down every call. */
class StubMasterData extends MasterDataService {
  readonly calls: { method: string; resource: string; id?: number; body?: unknown }[] = [];
  readonly filters: MasterDataFilters[] = [];
  records: MasterRecord[] = [];

  async list(resource: MasterDataResource, filters: MasterDataFilters): Promise<MasterRecord[]> {
    this.filters.push(filters);
    return this.records.filter((record) => filters.includeInactive || record.active);
  }

  async create(resource: MasterDataResource, body: Record<string, unknown>) {
    this.calls.push({ method: 'create', resource, body });
    return { id: 99, active: true, ...body };
  }

  async update(resource: MasterDataResource, id: number, body: Record<string, unknown>) {
    this.calls.push({ method: 'update', resource, id, body });
    return { id, active: true, ...body };
  }

  async deactivate(resource: MasterDataResource, id: number): Promise<void> {
    this.calls.push({ method: 'deactivate', resource, id });
  }
}

const CUSTOMER: MasterRecord = {
  id: 1,
  active: true,
  type: 'company',
  tax_id: 'B12345678',
  name: 'Ferretería López',
  email: 'info@lopez.es',
  phone: null,
  address: 'Calle Mayor 1',
  postal_code: '28001',
  city: 'Madrid',
  latitude: null,
  longitude: null,
  billing_mode: 'immediate',
  billing_day: null,
  max_installments: 1,
  billing_approved: false,
  province: 'Madrid',
};

const PICKUP_POINT: MasterRecord = {
  id: 5,
  active: true,
  name: 'Kiosco Sol',
  type: 'external',
  tax_id: null,
  phone: null,
  email: null,
  address: 'Puerta del Sol 2',
  postal_code: '28013',
  city: 'Madrid',
  latitude: 40.4168,
  longitude: -3.7038,
  opening_hours: 'Mon-Fri 9:00-20:00',
  commission_pct: 5,
};

describe('Master data pages', () => {
  let harness: RouterTestingHarness;
  let stub: StubMasterData;

  async function open(url: string, auth: 'admin' | string): Promise<HTMLElement> {
    sessionStorage.clear();
    stub = new StubMasterData();
    stub.records = [CUSTOMER, { ...CUSTOMER, id: 2, name: 'Old customer', active: false }];
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        auth === 'admin'
          ? { provide: AuthService, useClass: FakeAdminAuthService }
          : { provide: AuthService, useClass: FakeAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: MasterDataService, useValue: stub },
        { provide: DashboardService, useClass: FakeDashboardService },
      ],
    });
    harness = await RouterTestingHarness.create();
    if (auth !== 'admin') {
      await harness.navigateByUrl('/login');
      await TestBed.inject(AuthService).login(auth, 'secret');
    }
    await harness.navigateByUrl(url);
    await settle();
    return harness.routeNativeElement!;
  }

  async function settle(): Promise<void> {
    await harness.fixture.whenStable();
    harness.detectChanges();
  }

  function buttons(page: HTMLElement): string[] {
    return Array.from(page.querySelectorAll('button')).map((button) => button.textContent!.trim());
  }

  function button(page: HTMLElement, text: string): HTMLButtonElement {
    return Array.from(page.querySelectorAll('button')).find(
      (candidate) => candidate.textContent!.trim() === text,
    )!;
  }

  function type(page: HTMLElement, name: string, value: string): void {
    const input = page.querySelector<HTMLInputElement | HTMLSelectElement>(`[name="${name}"]`)!;
    input.value = value;
    input.dispatchEvent(new Event(input instanceof HTMLSelectElement ? 'change' : 'input'));
  }

  it('lists the active customers and searches by name or tax ID', async () => {
    const page = await open('/app/customers', 'sales@amason.com');

    expect(page.querySelector('h1')!.textContent).toContain('Customers');
    expect(page.textContent).toContain('Ferretería López');
    expect(page.textContent).not.toContain('Old customer');

    type(page, 'q', 'B123');
    button(page, 'Search').click();
    await settle();

    expect(stub.filters.at(-1)).toEqual({ q: 'B123', includeInactive: false, offset: 0 });
  });

  it('creates a customer, asking for the payment day only with a fixed day', async () => {
    const page = await open('/app/customers', 'sales@amason.com');
    button(page, 'New customer').click();
    await settle();

    expect(page.querySelector('[name="billing_day"]')).toBeNull();
    type(page, 'type', 'company');
    type(page, 'name', 'Talleres Ruiz');
    type(page, 'tax_id', 'b87654321');
    type(page, 'billing_mode', 'fixed_date');
    await settle();
    type(page, 'billing_day', '15');
    type(page, 'max_installments', '3');
    button(page, 'Save').click();
    await settle();

    expect(stub.calls).toEqual([
      {
        method: 'create',
        resource: 'customers',
        body: expect.objectContaining({
          type: 'company',
          name: 'Talleres Ruiz',
          tax_id: 'b87654321',
          email: null,
          billing_mode: 'fixed_date',
          billing_day: 15,
          max_installments: 3,
        }),
      },
    ]);
    expect(page.textContent).toContain('The customer was created.');
  });

  it('edits a customer with its current values', async () => {
    const page = await open('/app/customers', 'sales@amason.com');
    button(page, 'Edit').click();
    await settle();

    expect(page.querySelector<HTMLInputElement>('[name="name"]')!.value).toBe('Ferretería López');
    type(page, 'phone', '600111222');
    button(page, 'Save').click();
    await settle();

    expect(stub.calls[0]).toEqual({
      method: 'update',
      resource: 'customers',
      id: 1,
      body: expect.objectContaining({
        name: 'Ferretería López',
        phone: '600111222',
        billing_day: null,
      }),
    });
  });

  it('approves a company to send through the API', async () => {
    const page = await open('/app/customers', 'sales@amason.com');
    expect(page.querySelector('tbody')!.textContent).toContain('Not approved');
    button(page, 'Edit').click();
    await settle();

    type(page, 'billing_approved', 'true');
    button(page, 'Save').click();
    await settle();

    expect(stub.calls[0]).toEqual(
      expect.objectContaining({
        method: 'update',
        id: 1,
        body: expect.objectContaining({ billing_approved: true }),
      }),
    );
  });

  it('deactivates after a confirmation and reactivates', async () => {
    const page = await open('/app/customers', 'sales@amason.com');
    button(page, 'Deactivate').click();
    await settle();
    expect(stub.calls).toEqual([]);

    button(page, 'Confirm').click();
    await settle();
    expect(stub.calls).toEqual([{ method: 'deactivate', resource: 'customers', id: 1 }]);

    page.querySelector<HTMLInputElement>('[name="include_inactive"]')!.click();
    await settle();
    expect(page.textContent).toContain('Old customer');
    button(page, 'Reactivate').click();
    await settle();

    expect(stub.calls.at(-1)).toEqual({
      method: 'update',
      resource: 'customers',
      id: 2,
      body: { active: true },
    });
  });

  it('hides creating and disabling pickup points from employees who are not the administrator', async () => {
    const page = await open('/app/pickup-points', 'administration@amason.com');
    stub.records = [PICKUP_POINT];
    button(page, 'Search').click();
    await settle();

    expect(page.textContent).toContain('Kiosco Sol');
    expect(buttons(page)).toContain('Edit');
    expect(buttons(page)).not.toContain('New pickup point');
    expect(buttons(page)).not.toContain('Disable');
  });

  it('lets the administrator create and disable pickup points', async () => {
    const page = await open('/app/pickup-points', 'admin');
    stub.records = [PICKUP_POINT];
    button(page, 'Search').click();
    await settle();

    expect(buttons(page)).toEqual(expect.arrayContaining(['New pickup point', 'Edit', 'Disable']));
  });

  it('keeps the customers section from employees without the permission', async () => {
    const page = await open('/app/customers', 'logistics@amason.com');

    expect(page.querySelector('h1')?.textContent ?? '').not.toContain('Customers');
  });
});

describe('Master data form body', () => {
  it('sends empty and hidden inputs as null and numbers as numbers', () => {
    const body = toBody(CUSTOMERS, {
      type: 'individual',
      name: ' Ana ',
      tax_id: '12345678Z',
      email: '',
      billing_mode: 'immediate',
      billing_day: '10',
      max_installments: '2',
      billing_approved: 'true',
      latitude: '40,5',
    });

    expect(body).toEqual(
      expect.objectContaining({
        name: 'Ana',
        email: null,
        billing_day: null,
        max_installments: 2,
        // Hidden for individuals, who are never approved.
        billing_approved: false,
        latitude: 40.5,
      }),
    );
  });
});
