import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { Dashboard, DashboardService } from './dashboard.service';
import { Home } from './home';

class StubDashboard extends DashboardService {
  answer: Dashboard | Error = { date: '2026-12-17', pending: [] };
  calls = 0;

  async today(): Promise<Dashboard> {
    this.calls++;
    if (this.answer instanceof Error) throw this.answer;
    return this.answer;
  }
}

describe('Home', () => {
  let stub: StubDashboard;

  beforeEach(() => {
    stub = new StubDashboard();
    TestBed.configureTestingModule({
      imports: [Home],
      providers: [
        provideRouter([]),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useValue: stub },
      ],
    });
  });

  async function render(): Promise<HTMLElement> {
    const fixture = TestBed.createComponent(Home);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  it('shows the summaries the API sends and the tasks left, with their links', async () => {
    stub.answer = {
      date: '2026-12-17',
      shipments: { registered: 4, delivered: 3, incidents: 1 },
      invoices: { issued: 2, issued_cents: 17_100, overdue: 0 },
      pending: [
        { task: 'unread_alerts', count: 2 },
        { task: 'seller_payouts', count: 1 },
        { task: 'collaborator_applications', count: 0 },
      ],
    };

    const page = await render();

    expect(page.querySelector('#shipments-title')).not.toBeNull();
    expect(page.textContent).toContain('Incidents');
    expect(page.textContent).toContain('171');
    const items = Array.from(page.querySelectorAll('.pending li')).map((li) => [
      li.querySelector('.label')!.textContent!.trim(),
      li.querySelector('.count')!.textContent,
    ]);
    expect(items).toEqual([
      ['Unread alerts', '2'],
      ['Sellers waiting for a payout', '1'],
    ]);
    expect(page.querySelector('.pending a')!.getAttribute('href')).toBe('/app/payouts');
  });

  it('leaves out the summaries of sections the role does not have', async () => {
    stub.answer = { date: '2026-12-17', pending: [{ task: 'unread_alerts', count: 0 }] };

    const page = await render();

    expect(page.querySelector('#shipments-title')).toBeNull();
    expect(page.querySelector('#invoices-title')).toBeNull();
    expect(page.textContent).toContain('Nothing pending.');
  });

  it('shows the rest of the page and names the parts that failed', async () => {
    stub.answer = {
      date: '2026-12-17',
      pending: [{ task: 'unread_alerts', count: 1 }],
      unavailable: ['invoices', 'seller_payouts'],
    };

    const page = await render();

    expect(page.querySelector('[role="alert"]')!.textContent).toContain(
      'invoices, Sellers waiting for a payout',
    );
    expect(page.textContent).toContain('Unread alerts');
  });

  it('shows the error and tries again', async () => {
    stub.answer = new ApiError(500, 'INTERNAL', 'Dashboard query failed');
    const fixture = TestBed.createComponent(Home);
    await fixture.whenStable();
    fixture.detectChanges();
    const page = fixture.nativeElement as HTMLElement;
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('Dashboard query failed');

    stub.answer = { date: '2026-12-17', pending: [] };
    (page.querySelector('button') as HTMLButtonElement).click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(stub.calls).toBe(2);
    expect(page.querySelector('[role="alert"]')).toBeNull();
  });
});
