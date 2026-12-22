import { TestBed } from '@angular/core/testing';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { ApiError } from '../../api/api-error';
import { FakePickupPointsService } from '../../public/pickup-points/fake-pickup-points.service';
import { PickupPointsService } from '../../public/pickup-points/pickup-points.service';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeShipmentsService } from './fake-shipments.service';
import { CustomersNotAllowedError, ShipmentsService } from './shipments.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

describe('Shipment pages', () => {
  let harness: RouterTestingHarness;

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: ShipmentsService, useClass: FakeShipmentsService },
        { provide: PickupPointsService, useClass: FakePickupPointsService },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string, url: string): Promise<HTMLElement> {
    await TestBed.inject(AuthService).logout();
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl(url);
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  const codes = (page: HTMLElement) =>
    Array.from(page.querySelectorAll('.shipment-table tbody td:first-child')).map((cell) =>
      cell.textContent!.trim(),
    );

  function set(page: HTMLElement, name: string, value: string): void {
    const field = page.querySelector<HTMLInputElement | HTMLSelectElement>(
      `[formControlName=${name}]`,
    )!;
    field.value = value;
    field.dispatchEvent(new Event(field instanceof HTMLSelectElement ? 'change' : 'input'));
  }

  it('lists the shipments newest first and filters them by status', async () => {
    let page = await openAs('logistics@amason.com', '/app/shipments');
    expect(codes(page)).toEqual([
      'AMS-100006',
      'AMS-100005',
      'AMS-100004',
      'AMS-100003',
      'AMS-100002',
      'AMS-100001',
    ]);

    const select = page.querySelector<HTMLSelectElement>('.status-filter select')!;
    select.value = 'incident';
    select.dispatchEvent(new Event('change'));

    await vi.waitFor(() =>
      expect(TestBed.inject(Router).url).toBe('/app/shipments?status=incident'),
    );
    page = await settle();
    expect(codes(page)).toEqual(['AMS-100003']);
  });

  it('filters the prepaid shipments awaiting drop-off and shows where and how they were paid', async () => {
    let page = await openAs('logistics@amason.com', '/app/shipments');
    const select = page.querySelector<HTMLSelectElement>('.status-filter select')!;
    select.value = 'awaiting_drop_off';
    select.dispatchEvent(new Event('change'));

    await vi.waitFor(() =>
      expect(TestBed.inject(Router).url).toBe('/app/shipments?status=awaiting_drop_off'),
    );
    page = await settle();
    expect(codes(page)).toEqual(['AMS-100005']);

    page.querySelector<HTMLAnchorElement>('.shipment-table a')!.click();
    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/shipments/5'));
    const detail = await settle();
    const facts = detail.querySelector('.facts')!.textContent!;
    expect(facts).toContain('Awaiting drop-off');
    expect(facts).toContain('amaSón Málaga Centro, Calle Larios 10, 29005 Málaga');
    expect(facts).toMatch(/Payment\s+Paid/);
  });

  it('shows a pending payment without the awaiting drop-off note', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/6');
    const facts = page.querySelector('.facts')!.textContent!;

    expect(facts).toMatch(/Payment\s+Pending/);
    expect(facts).toContain('amaSón Málaga Centro');
    expect(facts).not.toContain('Awaiting drop-off');
  });

  it('shows the price from the rate while the form is filled in', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/new');
    const price = () => page.querySelector('.price')!.textContent!;
    expect(price()).toContain('appears when you enter');

    set(page, 'weight_kg', '1.2');
    set(page, 'length_cm', '30');
    set(page, 'width_cm', '20');
    set(page, 'height_cm', '10');
    await harness.fixture.whenStable();
    expect(price()).toContain('Small parcel');
    expect(price()).toContain('€4.90');

    set(page, 'weight_kg', '50');
    await harness.fixture.whenStable();
    expect(price()).toContain('No rate takes');
  });

  it('says why the form cannot be used when the customers may not be read', async () => {
    vi.spyOn(TestBed.inject(ShipmentsService), 'customers').mockRejectedValue(
      new CustomersNotAllowedError(),
    );

    const page = await openAs('logistics@amason.com', '/app/shipments/new');

    expect(page.textContent).toContain('You cannot see the customer list');
  });

  /** Fills in everything but the choices of collection and delivery. */
  function fillIn(page: HTMLElement): void {
    // Bodegas Jerez, after the disabled placeholder and Ferretería López.
    pick(page, 'customer_id', 2);
    for (const [name, value] of Object.entries({
      weight_kg: '1.2',
      length_cm: '30',
      width_cm: '20',
      height_cm: '10',
      sender_name: 'Bodegas Jerez',
      sender_address: 'Calle Larga 12',
      sender_postal_code: '11401',
      sender_city: 'Jerez',
      recipient_name: 'Rosa Vega',
      recipient_phone: '600 111 222',
    })) {
      set(page, name, value);
    }
  }

  function pick(page: HTMLElement, name: string, index: number): void {
    const field = page.querySelector<HTMLSelectElement>(`[formControlName=${name}]`)!;
    field.selectedIndex = index;
    field.dispatchEvent(new Event('change'));
  }

  async function choosePoint(page: HTMLElement, name: string): Promise<void> {
    page.querySelector<HTMLInputElement>(`[formControlName=${name}][value=point]`)!.click();
    await harness.fixture.whenStable();
  }

  const submit = (page: HTMLElement) =>
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();

  it('registers a shipment collected at the sender and opens it', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/new');
    fillIn(page);
    set(page, 'recipient_address', 'Calle Feria 3');
    set(page, 'recipient_postal_code', '41003');
    set(page, 'recipient_city', 'Sevilla');
    submit(page);

    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/shipments/7?created=1'));
    const detail = await settle();
    expect(detail.querySelector('h1')!.textContent).toContain('AMS-100007');
    expect(detail.textContent).toContain('Bodegas Jerez');
    expect(detail.textContent).toContain('Shipment registered');
    const facts = detail.querySelector('.facts')!.textContent!;
    expect(facts).toMatch(/Collection\s*At the sender's address/);
    expect(facts).toMatch(/Delivery\s*At the recipient's address/);
    expect(facts).toContain('Calle Larga 12, 11401 Jerez');
  });

  it('registers a shipment from a drop-off point to another point', async () => {
    const create = vi.spyOn(TestBed.inject(ShipmentsService), 'create');
    const page = await openAs('logistics@amason.com', '/app/shipments/new');
    fillIn(page);
    await choosePoint(page, 'collection');
    await choosePoint(page, 'delivery');
    submit(page);
    await harness.fixture.whenStable();
    expect(create).not.toHaveBeenCalled();

    pick(page, 'drop_off_point_id', 1);
    await harness.fixture.whenStable();
    const options = page.querySelector('[formControlName=delivery_point_id]')!.textContent!;
    expect(options).not.toContain('amaSón Málaga Centro');
    pick(page, 'delivery_point_id', 1);
    submit(page);

    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/shipments/7?created=1'));
    const facts = (await settle()).querySelector('.facts')!.textContent!;
    expect(create).toHaveBeenCalledWith(
      expect.objectContaining({
        collect_at_sender: false,
        drop_off_point_id: 1,
        delivery_point_id: 2,
        recipient_address: 'Avenida Salvador Allende 150',
      }),
    );
    expect(facts).toMatch(/Drop-off point\s*P-1 ·\s*amaSón Málaga Centro/);
    expect(facts).toMatch(/Delivery\s*At the pickup point\s*P-2 ·\s*Kiosco El Palo/);
  });

  it('shows the status history of a shipment', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/3');

    const history = Array.from(page.querySelectorAll('.history li')).map((item) =>
      item.querySelector('strong')!.textContent!.trim(),
    );
    expect(history).toEqual(['Registered', 'Paid', 'Out for delivery', 'Incident']);
    expect(page.querySelector('.history')!.textContent).toContain('Nobody at home.');
    expect(page.querySelector('.history')!.textContent).toContain('South district');
  });

  const buttons = (page: HTMLElement) =>
    Array.from(page.querySelectorAll<HTMLButtonElement>('.status-actions button'));
  const labels = (page: HTMLElement) => buttons(page).map((button) => button.textContent!.trim());
  const press = (page: HTMLElement, label: string) =>
    buttons(page)
      .find((button) => button.textContent!.trim() === label)!
      .click();

  it('marks a manual shipment as paid and receives it in the warehouse', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/4');
    expect(labels(page)).toEqual(['Mark as paid', 'Flag an incident', 'Cancel shipment']);

    press(page, 'Mark as paid');
    await vi.waitFor(() => expect(labels(page)[0]).toBe('Receive in the warehouse'));
    press(page, 'Receive in the warehouse');

    await vi.waitFor(() => expect(labels(page)).toEqual(['Flag an incident', 'Cancel shipment']));
    expect(page.querySelector('.facts')!.textContent).toContain('In the warehouse');
  });

  it('asks before flagging an incident and saves what happened', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/2');

    press(page, 'Flag an incident');
    await vi.waitFor(() => expect(labels(page)).toEqual(['Confirm: flag an incident', 'Back']));
    page.querySelector<HTMLInputElement>('.status-actions input')!.value = ' Broken box ';
    press(page, 'Confirm: flag an incident');

    await vi.waitFor(() => expect(labels(page)).toEqual(['Cancel shipment']));
    expect(page.querySelector('.history li:last-child')!.textContent).toContain('Broken box');
  });

  it('says why a change was refused', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/2');
    vi.spyOn(TestBed.inject(ShipmentsService), 'changeStatus').mockRejectedValue(
      new ApiError(409, 'INVALID_SHIPMENT_TRANSITION', 'Shipment cannot move to this status'),
    );

    press(page, 'Cancel shipment');
    await vi.waitFor(() => expect(labels(page)).toContain('Confirm: cancel shipment'));
    press(page, 'Confirm: cancel shipment');

    await vi.waitFor(() =>
      expect(page.querySelector('[role=alert]')!.textContent).toContain(
        'cannot move to this status',
      ),
    );
  });

  it('offers no change once a shipment is delivered', async () => {
    const page = await openAs('logistics@amason.com', '/app/shipments/1');

    expect(page.querySelector('.status-actions')).toBeNull();
  });

  it('prints a label with the QR code of the shipment', async () => {
    const print = vi.spyOn(window, 'print').mockImplementation(() => undefined);
    const page = await openAs('logistics@amason.com', '/app/shipments/2/label');

    const qr = page.querySelector<HTMLImageElement>('.shipping-label img')!;
    expect(qr.src).toMatch(/^data:image\/svg\+xml/);
    expect(qr.alt).toBe('QR code AMS-100002');
    expect(page.querySelector('.shipping-label')!.textContent).toContain('Luis Pérez');

    page.querySelector<HTMLButtonElement>('.no-print button')!.click();
    expect(print).toHaveBeenCalledOnce();
    print.mockRestore();
  });

  it('lets only logistics and administration register shipments', async () => {
    const page = await openAs('sales@amason.com', '/app/shipments');
    expect(page.textContent).not.toContain('New shipment');

    await harness.navigateByUrl('/app/shipments/new');
    expect(TestBed.inject(Router).url).toBe('/app');
  });
});
