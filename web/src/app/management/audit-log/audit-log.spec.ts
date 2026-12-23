import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAdminAuthService, FakeAuthService } from '../../auth/fake-auth.service';
import {
  AUDIT_PAGE_SIZE,
  AuditCriteria,
  AuditEntry,
  AuditExportFormat,
  AuditFilters,
  AuditLogService,
} from './audit-log.service';
import { AUDIT_REFRESH_MS } from './audit-log';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

/** Answers from a fixed list and records every request. */
class StubAuditLog extends AuditLogService {
  readonly requests: AuditFilters[] = [];
  readonly exports: [AuditExportFormat, AuditCriteria][] = [];
  exportError: Error | null = null;
  all: AuditEntry[] = [];

  async export(format: AuditExportFormat, filters: AuditCriteria): Promise<Blob> {
    this.exports.push([format, filters]);
    if (this.exportError) throw this.exportError;
    return new Blob(['id']);
  }

  async entries(filters: AuditFilters): Promise<AuditEntry[]> {
    this.requests.push(filters);
    return this.all
      .filter((entry) => filters.user === undefined || entry.user_id === filters.user)
      .slice(filters.offset, filters.offset + filters.limit);
  }
}

function entry(id: number, user_id = 1): AuditEntry {
  return {
    id,
    user_id,
    user_email: user_id === 1 ? 'administration@amason.com' : 'worker@amason.com',
    action: 'download',
    entity: 'document',
    entity_id: 40 + id,
    process: null,
    occurred_at: '2026-12-15T09:30:00+01:00',
  };
}

describe('Audit log page', () => {
  let harness: RouterTestingHarness;
  let stub: StubAuditLog;

  async function start(auth: typeof FakeAuthService = FakeAdminAuthService): Promise<void> {
    sessionStorage.clear();
    stub = new StubAuditLog();
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: auth },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: AuditLogService, useValue: stub },
        { provide: DashboardService, useClass: FakeDashboardService },
      ],
    });
    harness = await RouterTestingHarness.create();
  }

  // Only the administrator reads the log (AUD-05).
  beforeEach(() => start());

  async function open(): Promise<HTMLElement> {
    await harness.navigateByUrl('/app/audit-log');
    return settle();
  }

  it('sends a head of department back to the management home', async () => {
    await start(FakeAuthService);
    await harness.navigateByUrl('/login');
    // The sample head of department of the fake login.
    await TestBed.inject(AuthService).login('administration@amason.com', 'secret');

    await harness.navigateByUrl('/app/audit-log');

    expect(TestBed.inject(Router).url).toBe('/app');
  });

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  const rows = (page: HTMLElement) => page.querySelectorAll('tbody tr');

  it('lists who did what and when', async () => {
    stub.all = [entry(1)];

    const page = await open();

    const cells = Array.from(rows(page)[0].querySelectorAll('td')).map((td) =>
      td.textContent?.trim(),
    );
    expect(cells.slice(1)).toEqual([
      'administration@amason.com',
      'download',
      'document',
      '41',
      '—',
    ]);
    expect(page.querySelector('time')?.getAttribute('datetime')).toBe('2026-12-15T09:30:00+01:00');
  });

  it('shows abandoned processes and failed procedures with their block', async () => {
    stub.all = [
      {
        ...entry(1),
        action: 'abandoned',
        entity: 'shipments',
        entity_id: null,
        process: 'Send a parcel',
      },
      {
        ...entry(2),
        action: 'failed',
        entity: 'billing',
        entity_id: null,
        process: 'POST billing',
      },
    ];

    const page = await open();

    const cells = (row: Element) =>
      Array.from(row.querySelectorAll('td')).map((td) => td.textContent?.trim());
    expect(cells(rows(page)[0]).slice(2)).toEqual(['abandoned', 'shipments', '—', 'Send a parcel']);
    expect(cells(rows(page)[1]).slice(2)).toEqual(['failed', 'billing', '—', 'POST billing']);
    expect(rows(page)[1].querySelector('.badge.failed')).not.toBeNull();
  });

  it('filters by action and block', async () => {
    const page = await open();
    const select = page.querySelector<HTMLSelectElement>('select[name=action]')!;
    select.value = 'abandoned';
    select.dispatchEvent(new Event('change'));
    const block = page.querySelector<HTMLInputElement>('input[name=entity]')!;
    block.value = 'shipments';
    block.dispatchEvent(new Event('input'));

    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await settle();

    expect(stub.requests.at(-1)).toMatchObject({ action: 'abandoned', entity: 'shipments' });

    const calls = stub.requests.length;
    Array.from(page.querySelectorAll<HTMLButtonElement>('button'))
      .find((button) => button.textContent?.trim() === 'Clear')!
      .click();
    await vi.waitFor(() => expect(stub.requests.length).toBe(calls + 1));
    await settle();

    expect(stub.requests.at(-1)?.action).toBeUndefined();
    expect(select.value).toBe('');
  });

  it('marks a denied access as an error and filters by result', async () => {
    stub.all = [
      {
        ...entry(1),
        action: 'denied',
        entity: 'audit-log',
        entity_id: null,
        process: 'GET /api/v1/audit-log',
      },
    ];
    const page = await open();
    expect(rows(page)[0].querySelector('.badge.failed')?.textContent?.trim()).toBe('denied');
    expect(rows(page)[0].textContent).toContain('GET /api/v1/audit-log');

    const result = page.querySelector<HTMLSelectElement>('select[name=result]')!;
    result.value = 'error';
    result.dispatchEvent(new Event('change'));
    const action = page.querySelector<HTMLSelectElement>('select[name=action]')!;
    action.value = 'denied';
    action.dispatchEvent(new Event('change'));
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await settle();
    expect(stub.requests.at(-1)).toMatchObject({ result: 'error', action: 'denied' });

    page.querySelector<HTMLButtonElement>('button[data-format=csv]')!.click();
    await vi.waitFor(() => expect(stub.exports.length).toBe(1));
    expect(stub.exports[0][1]).toMatchObject({ result: 'error', action: 'denied' });
  });

  it('shows new activity on its own', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    try {
      const page = await open();
      expect(rows(page).length).toBe(0);
      const calls = stub.requests.length;

      stub.all = [entry(1)];
      await vi.advanceTimersByTimeAsync(AUDIT_REFRESH_MS);
      await harness.fixture.whenStable();

      expect(stub.requests.length).toBe(calls + 1);
      expect(stub.requests.at(-1)?.offset).toBe(0);
      expect(rows(page).length).toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('says so when nothing matches', async () => {
    const page = await open();

    expect(page.textContent).toContain('No activity matches these filters.');
  });

  it('loads the next page on demand', async () => {
    stub.all = Array.from({ length: AUDIT_PAGE_SIZE + 3 }, (_, i) => entry(i + 1));
    const page = await open();
    expect(rows(page).length).toBe(AUDIT_PAGE_SIZE);

    page.querySelector<HTMLButtonElement>('.load-more')!.click();
    await settle();

    expect(rows(page).length).toBe(AUDIT_PAGE_SIZE + 3);
    expect(stub.requests.at(-1)?.offset).toBe(AUDIT_PAGE_SIZE);
    expect(page.querySelector('.load-more')).toBeNull();
  });

  it('narrows the list to a user by clicking them', async () => {
    stub.all = [entry(1, 1), entry(2, 2)];
    const page = await open();

    rows(page)[1].querySelector<HTMLButtonElement>('button.link')!.click();
    await settle();

    expect(stub.requests.at(-1)?.user).toBe(2);
    expect(rows(page).length).toBe(1);
    expect(page.querySelector('.active-filter')?.textContent).toContain('worker@amason.com');
  });

  it('sends the dates as a range that includes the last day', async () => {
    const page = await open();
    const set = (name: string, value: string) => {
      const input = page.querySelector<HTMLInputElement>(`input[name=${name}]`)!;
      input.value = value;
      input.dispatchEvent(new Event('input'));
    };
    set('entity', ' document ');
    set('from', '2026-12-15');
    set('to', '2026-12-15');

    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await settle();

    const last = stub.requests.at(-1)!;
    expect(last.entity).toBe('document');
    const hours = (Date.parse(last.before!) - Date.parse(last.from!)) / 3_600_000;
    expect(hours).toBeGreaterThanOrEqual(23);
    expect(hours).toBeLessThanOrEqual(25);
  });

  it('refuses a start date after the end date', async () => {
    const page = await open();
    const calls = stub.requests.length;
    const from = page.querySelector<HTMLInputElement>('input[name=from]')!;
    from.value = '2026-12-16';
    from.dispatchEvent(new Event('input'));
    const to = page.querySelector<HTMLInputElement>('input[name=to]')!;
    to.value = '2026-12-15';
    to.dispatchEvent(new Event('input'));

    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await harness.fixture.whenStable();

    expect(page.querySelector('[role=alert]')?.textContent).toContain('start date');
    expect(stub.requests.length).toBe(calls);
  });

  it('exports what the filters show as a file', async () => {
    const createObjectURL = vi.fn(() => 'blob:test');
    const revokeObjectURL = vi.fn();
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
    stub.all = [entry(1, 1), entry(2, 2)];
    const page = await open();
    rows(page)[1].querySelector<HTMLButtonElement>('button.link')!.click();
    await settle();

    expect(page.querySelector('button[data-format=pdf]')?.textContent).toContain('Export PDF');
    page.querySelector<HTMLButtonElement>('button[data-format=csv]')!.click();

    await vi.waitFor(() => expect(createObjectURL).toHaveBeenCalledOnce());
    expect(stub.exports).toEqual([['csv', expect.objectContaining({ user: 2 })]]);
    expect(stub.exports[0][1]).not.toHaveProperty('limit');
    await vi.waitFor(() => expect(revokeObjectURL).toHaveBeenCalledWith('blob:test'));
    vi.unstubAllGlobals();
  });

  it('says why an export failed', async () => {
    stub.exportError = new ApiError(422, 'EXPORT_TOO_LARGE', 'Narrow the filters to export them.');
    const page = await open();

    page.querySelector<HTMLButtonElement>('button[data-format=pdf]')!.click();

    await vi.waitFor(() =>
      expect(page.querySelector('[role=alert]')?.textContent).toContain('Narrow the filters'),
    );
  });
});
