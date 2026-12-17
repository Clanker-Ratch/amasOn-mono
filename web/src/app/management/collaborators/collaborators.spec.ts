import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import {
  ApplicationStatus,
  CollaboratorApplication,
  CollaboratorApplicationsService,
} from './collaborator-applications.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

function application(
  id: number,
  service: CollaboratorApplication['service'],
  status: ApplicationStatus,
): CollaboratorApplication {
  return {
    id,
    collaborator_id: id,
    collaborator_name: `Collaborator ${id}`,
    service,
    status,
    requested_at: '2026-12-16 10:00:00',
    reviewed_by: status === 'pending' ? null : 1,
    reviewed_at: status === 'pending' ? null : '2026-12-17 09:00:00',
    reason: null,
  };
}

/** Keeps the applications in memory and records every decision. */
class StubApplications extends CollaboratorApplicationsService {
  rows = [
    application(1, 'driver', 'pending'),
    application(2, 'pickup_point', 'pending'),
    application(3, 'driver', 'approved'),
    application(4, 'pickup_point', 'approved'),
    application(5, 'driver', 'rejected'),
  ];
  readonly calls: string[] = [];
  fail: Error | null = null;

  async list(): Promise<CollaboratorApplication[]> {
    return this.rows;
  }

  approve(id: number): Promise<CollaboratorApplication> {
    return this.decide(`approve ${id}`, id, 'approved');
  }

  reject(id: number, reason: string): Promise<CollaboratorApplication> {
    return this.decide(`reject ${id} ${reason}`, id, 'rejected');
  }

  revoke(id: number, reason: string): Promise<CollaboratorApplication> {
    return this.decide(`revoke ${id} ${reason}`, id, 'revoked');
  }

  private async decide(
    call: string,
    id: number,
    status: ApplicationStatus,
  ): Promise<CollaboratorApplication> {
    this.calls.push(call);
    if (this.fail) throw this.fail;
    return { ...this.rows.find((row) => row.id === id)!, status };
  }
}

describe('Collaborators page', () => {
  let harness: RouterTestingHarness;
  let stub: StubApplications;

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubApplications();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: CollaboratorApplicationsService, useValue: stub },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl('/app/collaborators');
    await settle();
    return harness.routeNativeElement!;
  }

  async function settle(): Promise<void> {
    await harness.fixture.whenStable();
    harness.detectChanges();
  }

  function rows(page: HTMLElement, section: string): string[] {
    return [...page.querySelectorAll(`section.${section} tbody tr`)].map(
      (row) => row.textContent ?? '',
    );
  }

  function button(scope: Element, label: string): HTMLButtonElement {
    return [...scope.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!;
  }

  it('is hidden from employees without the permission', async () => {
    const page = await openAs('sales@amason.com');

    expect(page.textContent).not.toContain('Pending applications');
    expect(harness.fixture.nativeElement.textContent).not.toContain('Collaborators');
  });

  it('shows the pending applications, the drivers and the pickup points', async () => {
    const page = await openAs('logistics@amason.com');

    expect(rows(page, 'pending')).toHaveLength(2);
    expect(rows(page, 'drivers')).toEqual([expect.stringContaining('Collaborator 3')]);
    expect(rows(page, 'pickup-points')).toEqual([expect.stringContaining('Collaborator 4')]);
    expect(page.textContent).not.toContain('Collaborator 5');
  });

  it('approves a pending application and moves it to its list', async () => {
    const page = await openAs('logistics@amason.com');

    button(page.querySelector('section.pending tbody tr')!, 'Approve').click();
    await settle();

    expect(stub.calls).toEqual(['approve 1']);
    expect(rows(page, 'pending')).toHaveLength(1);
    expect(rows(page, 'drivers')).toHaveLength(2);
  });

  it('asks for a reason before rejecting', async () => {
    const page = await openAs('logistics@amason.com');

    button(page.querySelectorAll('section.pending tbody tr')[1], 'Reject').click();
    await settle();
    const input = page.querySelector<HTMLInputElement>('.reason-form input')!;
    input.value = '   ';
    input.dispatchEvent(new Event('input'));
    page.querySelector<HTMLFormElement>('.reason-form')!.requestSubmit();
    await settle();
    expect(stub.calls).toEqual([]);
    expect(page.querySelector('[role="alert"]')?.textContent).toContain('reason');

    input.value = 'No licence';
    input.dispatchEvent(new Event('input'));
    page.querySelector<HTMLFormElement>('.reason-form')!.requestSubmit();
    await settle();

    expect(stub.calls).toEqual(['reject 2 No licence']);
    expect(rows(page, 'pending')).toHaveLength(1);
    expect(page.querySelector('.reason-form')).toBeNull();
  });

  it('revokes an approved driver', async () => {
    const page = await openAs('logistics@amason.com');

    button(page.querySelector('section.drivers tbody tr')!, 'Revoke').click();
    await settle();
    const input = page.querySelector<HTMLInputElement>('.reason-form input')!;
    input.value = 'Complaints';
    input.dispatchEvent(new Event('input'));
    page.querySelector<HTMLFormElement>('.reason-form')!.requestSubmit();
    await settle();

    expect(stub.calls).toEqual(['revoke 3 Complaints']);
    expect(rows(page, 'drivers')).toHaveLength(0);
  });

  it('shows the API message when a decision fails', async () => {
    stub.fail = new ApiError(409, 'APPLICATION_STATUS', 'The application was already decided.');
    const page = await openAs('logistics@amason.com');

    button(page.querySelector('section.pending tbody tr')!, 'Approve').click();
    await settle();

    expect(page.querySelector('[role="alert"]')?.textContent).toContain('already decided');
    expect(rows(page, 'pending')).toHaveLength(2);
  });
});
