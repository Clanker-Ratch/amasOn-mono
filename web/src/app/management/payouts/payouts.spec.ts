import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import {
  MarkPaidRequest,
  PAYOUT_PAGE_SIZE,
  Payout,
  PayoutFilters,
  PayoutsService,
  PendingPayout,
} from './payouts.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

/** Answers from fixed lists and records every request. */
class StubPayouts extends PayoutsService {
  pendingRows: PendingPayout[] = [];
  paid: Payout[] = [];
  markError: Error | null = null;
  readonly marks: MarkPaidRequest[] = [];
  readonly historyRequests: PayoutFilters[] = [];

  async pending(): Promise<PendingPayout[]> {
    return this.pendingRows;
  }

  async markPaid(request: MarkPaidRequest): Promise<Payout> {
    this.marks.push(request);
    if (this.markError) throw this.markError;
    const row = this.pendingRows.find((r) => r.collaborator_id === request.collaborator_id)!;
    this.pendingRows = this.pendingRows.filter((r) => r !== row);
    return payout(99, row.collaborator_id);
  }

  async history(filters: PayoutFilters): Promise<Payout[]> {
    this.historyRequests.push(filters);
    return this.paid
      .filter(
        (p) => filters.collaborator === undefined || p.collaborator_id === filters.collaborator,
      )
      .slice(filters.offset, filters.offset + filters.limit);
  }
}

function pending(collaborator_id: number, amount_cents = 9_000): PendingPayout {
  return {
    collaborator_id,
    legal_name: `Seller ${collaborator_id} SL`,
    trade_name: `Shop ${collaborator_id}`,
    tax_id: `B0000000${collaborator_id}`,
    iban_last4: '1234',
    payout_day: 5,
    sales_count: 3,
    sales_cents: 10_000,
    commission_cents: 1_000,
    amount_cents,
    first_sale_date: '2026-12-01',
    last_sale_date: '2026-12-10',
  };
}

function payout(id: number, collaborator_id = 1): Payout {
  return {
    id,
    collaborator_id,
    legal_name: `Seller ${collaborator_id} SL`,
    trade_name: `Shop ${collaborator_id}`,
    tax_id: `B0000000${collaborator_id}`,
    paid_at: '2026-12-15T09:30:00+01:00',
    transfer_reference: `TR-${id}`,
    recorded_by_email: 'administration@amason.com',
    sales_count: 3,
    sales_cents: 10_000,
    commission_cents: 1_000,
    amount_cents: 9_000,
    first_sale_date: '2026-12-01',
    last_sale_date: '2026-12-10',
  };
}

describe('Seller payouts page', () => {
  let harness: RouterTestingHarness;
  let stub: StubPayouts;

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubPayouts();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: PayoutsService, useValue: stub },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email = 'administration@amason.com'): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl('/app/payouts');
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading|Saving/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  function button(page: HTMLElement, text: string): HTMLButtonElement {
    return Array.from(page.querySelectorAll('button')).find((b) => b.textContent?.trim() === text)!;
  }

  function type(page: HTMLElement, selector: string, value: string): void {
    const input = page.querySelector<HTMLInputElement>(selector)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  }

  const rows = (page: HTMLElement) => page.querySelectorAll('tbody tr');

  it('is closed to employees without payouts.manage', async () => {
    const page = await openAs('sales@amason.com');

    expect(page.textContent).not.toContain('Seller payouts');
  });

  it('lists what each seller is owed, sale minus commission', async () => {
    stub.pendingRows = [pending(1)];

    const page = await openAs();

    const text = rows(page)[0].textContent!;
    expect(text).toContain('Shop 1');
    expect(text).toContain('B00000001');
    expect(text).toContain('€100.00');
    expect(text).toContain('€10.00');
    expect(text).toContain('€90.00');
    expect(text).toContain('•••• 1234');
  });

  it('shows a dash when the seller has no IBAN or payout day', async () => {
    stub.pendingRows = [{ ...pending(1), iban_last4: null, payout_day: null }];

    const page = await openAs();

    expect(rows(page)[0].textContent).toContain('—');
    expect(rows(page)[0].textContent).not.toContain('••••');
  });

  it('says when nobody is owed anything', async () => {
    const page = await openAs();

    expect(page.textContent).toContain('No seller is owed anything.');
  });

  it('records a payout with the amount it showed and its transfer reference', async () => {
    stub.pendingRows = [pending(1), pending(2, 4_500)];
    const page = await openAs();

    button(rows(page)[1] as HTMLElement, 'Mark as paid').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=reference]', '  TR-2026-001 ');
    button(page, 'Confirm payout').click();
    await settle();

    expect(stub.marks).toEqual([
      { collaborator_id: 2, transfer_reference: 'TR-2026-001', amount_cents: 4_500 },
    ]);
    expect(rows(page).length).toBe(1);
    expect(page.querySelector('[role=status]')?.textContent).toContain('recorded');
  });

  it('asks for a transfer reference before sending anything', async () => {
    stub.pendingRows = [pending(1)];
    const page = await openAs();

    button(page, 'Mark as paid').click();
    await harness.fixture.whenStable();
    button(page, 'Confirm payout').click();
    await harness.fixture.whenStable();

    expect(stub.marks).toEqual([]);
    expect(page.querySelector('[role=dialog] .error')?.textContent).toContain('transfer reference');
  });

  it('reloads the list when the payout changed in the meantime', async () => {
    stub.pendingRows = [pending(1)];
    stub.markError = new ApiError(409, 'PAYOUT_AMOUNT_CHANGED', 'The amount changed.');
    const page = await openAs();
    const reload = vi.spyOn(stub, 'pending');

    button(page, 'Mark as paid').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=reference]', 'TR-1');
    button(page, 'Confirm payout').click();
    await settle();

    expect(reload).toHaveBeenCalled();
    expect(page.querySelector('[role=dialog]')).toBeNull();
    expect(page.querySelector('[role=alert]')?.textContent).toContain(
      'The pending amount of this seller changed',
    );
    expect(rows(page).length).toBe(1);
  });

  it.each([
    {
      apiError: new ApiError(400, 'INVALID_REQUEST', 'The transfer reference is required'),
      text: 'The transfer reference is required',
    },
    {
      apiError: new ApiError(409, 'PAYOUT_REFERENCE_TAKEN', 'raw'),
      text: 'Another payout already has this transfer reference',
    },
  ])('keeps the dialog open when the API rejects the reference ($text)', async (refusal) => {
    stub.pendingRows = [pending(1)];
    stub.markError = refusal.apiError;
    const page = await openAs();

    button(page, 'Mark as paid').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=reference]', 'TR-1');
    button(page, 'Confirm payout').click();
    await settle();

    expect(page.querySelector('[role=dialog] .error')?.textContent).toContain(refusal.text);
  });

  it('shows the history newest first and pages through it', async () => {
    stub.paid = Array.from({ length: PAYOUT_PAGE_SIZE + 1 }, (_, i) => payout(i + 1));
    const page = await openAs();

    button(page, 'History').click();
    await settle();

    expect(rows(page).length).toBe(PAYOUT_PAGE_SIZE);
    expect(rows(page)[0].textContent).toContain('TR-1');
    expect(rows(page)[0].textContent).toContain('administration@amason.com');

    button(page, 'Load more').click();
    await settle();

    expect(rows(page).length).toBe(PAYOUT_PAGE_SIZE + 1);
    expect(stub.historyRequests.at(-1)?.offset).toBe(PAYOUT_PAGE_SIZE);
  });

  it('narrows the history to one seller and a date range', async () => {
    stub.paid = [payout(1, 1), payout(2, 2)];
    const page = await openAs();
    button(page, 'History').click();
    await settle();

    (rows(page)[1].querySelector('button.link') as HTMLButtonElement).click();
    await settle();
    type(page, 'input[name=from]', '2026-12-01');
    type(page, 'input[name=to]', '2026-12-15');
    button(page, 'Search').click();
    await settle();

    const last = stub.historyRequests.at(-1)!;
    expect(last.collaborator).toBe(2);
    expect(last.from).toBeDefined();
    expect(last.before).toBeDefined();
    expect(rows(page).length).toBe(1);
  });

  it('refuses a date range that ends before it starts', async () => {
    const page = await openAs();
    button(page, 'History').click();
    await settle();
    const before = stub.historyRequests.length;

    type(page, 'input[name=from]', '2026-12-15');
    type(page, 'input[name=to]', '2026-12-01');
    button(page, 'Search').click();
    await harness.fixture.whenStable();

    expect(stub.historyRequests.length).toBe(before);
    expect(page.querySelector('[role=alert]')?.textContent).toContain('start date');
  });
});
