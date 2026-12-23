import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { DocumentsService } from '../documents/documents.service';
import { FakeDocumentsService } from '../documents/fake-documents.service';
import { toCents } from './billing';
import { BillingForm, BillingKind, BillingService, IssuedDocuments } from './billing.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

/** Records every request and answers with a saved document. */
class StubBilling extends BillingService {
  readonly requests: { kind: BillingKind; form: BillingForm }[] = [];
  readonly lookups: string[] = [];

  async ordersOf(taxId: string) {
    this.lookups.push(taxId);
    return [{ id: 5, number: 'M-1', order_date: '2026-12-20', total_cents: 1210 }];
  }

  async issue(kind: BillingKind, form: BillingForm): Promise<IssuedDocuments> {
    this.requests.push({ kind, form });
    const pdf = {
      id: 99,
      folder_id: 1,
      name: `Invoice F26-0000.pdf`,
      mime_type: 'application/pdf',
      size: 1000,
      owner: 'administration@amason.com',
      created_at: '2026-12-16T10:00:00+01:00',
    };
    return {
      ...pdf,
      csv: { ...pdf, id: 100, name: `Invoice F26-0000.csv`, mime_type: 'text/csv' },
    };
  }
}

describe('Delivery notes and invoices page', () => {
  let harness: RouterTestingHarness;
  let stub: StubBilling;

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubBilling();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: DocumentsService, useClass: FakeDocumentsService },
        { provide: BillingService, useValue: stub },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl('/app/billing');
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  function type(page: HTMLElement, selector: string, value: string): void {
    const input = page.querySelector<HTMLInputElement>(selector)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  }

  it('is closed to employees without billing.issue', async () => {
    const page = await openAs('sales@amason.com');

    expect(page.textContent).not.toContain('Delivery notes and invoices');
  });

  it('sends a hand-filled invoice with prices in cents', async () => {
    const download = vi
      .spyOn(TestBed.inject(DocumentsService), 'download')
      .mockResolvedValue(new Blob());
    URL.createObjectURL = vi.fn(() => 'blob:x');
    URL.revokeObjectURL = vi.fn();
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockReturnValue();
    const page = await openAs('administration@amason.com');

    expect(page.querySelector('input[name=number]')).toBeNull();
    type(page, 'input[name=customer_name]', 'Ferretería Núñez');
    type(page, 'input[name=tax_id]', 'B12345678');
    type(page, 'input[name=address]', 'Calle Mayor 1');
    type(page, 'input[aria-label="Description of line 1"]', 'Screws');
    type(page, 'input[aria-label="Quantity of line 1"]', '3');
    type(page, 'input[aria-label="Unit price of line 1"]', '12,50');
    await harness.fixture.whenStable();
    expect(page.querySelector('.totals')!.textContent).toContain('€45.38');

    page.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
    await harness.fixture.whenStable();
    harness.detectChanges();
    expect(page.textContent).toContain('saved in Documents');
    expect(download).toHaveBeenCalledWith(99);

    const actions = page.querySelectorAll<HTMLButtonElement>('.notice button');
    expect(Array.from(actions, (button) => button.textContent?.trim())).toEqual([
      'Download PDF',
      'Download CSV',
    ]);
    actions[1].click();
    await vi.waitFor(() => expect(download).toHaveBeenCalledWith(100));

    expect(stub.requests).toHaveLength(1);
    expect(stub.requests[0].kind).toBe('invoice');
    expect(stub.requests[0].form.number).toBeUndefined();
    expect(stub.requests[0].form).toMatchObject({
      tax_rate: 21,
      customer: { name: 'Ferretería Núñez', tax_id: 'B12345678', address: 'Calle Mayor 1' },
      lines: [{ description: 'Screws', quantity: 3, unit_price_cents: 1250 }],
    });
  });

  it('asks for the number of a delivery note only', async () => {
    const page = await openAs('administration@amason.com');
    const kinds = page.querySelectorAll<HTMLButtonElement>('.kinds button');

    kinds[1].click();
    await harness.fixture.whenStable();
    type(page, 'input[name=number]', 'A-1');
    type(page, 'input[name=customer_name]', 'Bodegas Jerez');
    type(page, 'input[name=tax_id]', 'B87654321');
    type(page, 'input[name=address]', 'Calle Larga 2');
    type(page, 'input[aria-label="Description of line 1"]', 'Wine boxes');
    type(page, 'input[aria-label="Quantity of line 1"]', '10');
    page.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
    await harness.fixture.whenStable();

    expect(stub.requests[0].kind).toBe('delivery_note');
    expect(stub.requests[0].form.number).toBe('A-1');
  });

  it('names an order of the customer of a delivery note', async () => {
    const page = await openAs('administration@amason.com');
    page.querySelectorAll<HTMLButtonElement>('.kinds button')[1].click();
    await harness.fixture.whenStable();

    type(page, 'input[name=number]', 'A-2');
    type(page, 'input[name=customer_name]', 'Bodegas Jerez');
    type(page, 'input[name=tax_id]', 'B87654321');
    page.querySelector('input[name=tax_id]')!.dispatchEvent(new Event('change'));
    await harness.fixture.whenStable();
    type(page, 'input[name=address]', 'Calle Larga 2');
    type(page, 'input[aria-label="Description of line 1"]', 'Wine boxes');
    const select = page.querySelector<HTMLSelectElement>('select[name=order]')!;
    select.value = '5';
    select.dispatchEvent(new Event('change'));
    page.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
    await harness.fixture.whenStable();

    expect(stub.lookups).toEqual(['B87654321']);
    expect(stub.requests[0].form.order_id).toBe(5);
  });

  it('forgets the chosen order when the tax ID changes', async () => {
    const page = await openAs('administration@amason.com');
    page.querySelectorAll<HTMLButtonElement>('.kinds button')[1].click();
    await harness.fixture.whenStable();
    type(page, 'input[name=tax_id]', 'B87654321');
    page.querySelector('input[name=tax_id]')!.dispatchEvent(new Event('change'));
    await harness.fixture.whenStable();

    type(page, 'input[name=tax_id]', 'B1');
    await harness.fixture.whenStable();

    expect(page.querySelector('select[name=order]')).toBeNull();
  });

  it('says what to fix instead of sending a line without price', async () => {
    const page = await openAs('administration@amason.com');

    type(page, 'input[aria-label="Description of line 1"]', 'Screws');
    page.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
    await harness.fixture.whenStable();

    expect(page.querySelector('[role=alert]')!.textContent).toContain('Line 1 needs a price');
    expect(stub.requests).toHaveLength(0);
  });

  it('reads euro amounts with a dot or a comma', () => {
    expect(toCents('12,5')).toBe(1250);
    expect(toCents('0.99')).toBe(99);
    expect(toCents('1.234')).toBeNull();
    expect(toCents('abc')).toBeNull();
  });
});
