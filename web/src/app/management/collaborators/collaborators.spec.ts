import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAdminAuthService, FakeAuthService } from '../../auth/fake-auth.service';
import {
  ApplicationStatus,
  CollaboratorApplication,
  CollaboratorApplicationsService,
} from './collaborator-applications.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';
import {
  MasterDataFilters,
  MasterDataResource,
  MasterDataService,
  MasterRecord,
} from '../master-data/master-data.service';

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
    pickup_point:
      service === 'pickup_point'
        ? {
            address: `Calle ${id}`,
            postal_code: '28001',
            city: 'Madrid',
            latitude: 40.42,
            longitude: -3.68,
          }
        : null,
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

  async idImage(id: number): Promise<Blob> {
    this.calls.push(`image ${id}`);
    return new Blob(['fixture'], { type: 'image/png' });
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
    expect(rows(page, 'pending')[1]).toContain('Calle 2, 28001 Madrid');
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

  it('opens the private image for a reviewer and releases it on close', async () => {
    const create = vi.fn(() => 'blob:fixture');
    const revoke = vi.fn();
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: create, revokeObjectURL: revoke }));
    const page = await openAs('logistics@amason.com');
    button(page.querySelector('section.pending tbody tr')!, 'View tax ID image').click();
    await settle();
    expect(stub.calls).toEqual(['image 1']);
    expect(page.querySelector('.id-image img')?.getAttribute('src')).toContain('blob:fixture');
    button(page.querySelector('.id-image')!, 'Close image').click();
    await settle();
    expect(page.querySelector('.id-image')).toBeNull();
    expect(revoke).toHaveBeenCalledWith('blob:fixture');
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

    expect(page.querySelector('[role="alert"]')?.textContent).toContain(
      'not in a status that allows this action',
    );
    expect(rows(page, 'pending')).toHaveLength(2);
  });
});

/** The points of the pickup point list; only reads are used here. */
class StubPoints extends MasterDataService {
  lists = 0;
  records: MasterRecord[] = [
    point(10, 'amaSón Centro', null),
    point(11, 'Collaborator 4', 4),
    point(12, 'Collaborator 2', 2, false),
  ];

  async list(_resource: MasterDataResource, filters: MasterDataFilters): Promise<MasterRecord[]> {
    this.lists++;
    return this.records.filter((record) => filters.includeInactive || record.active);
  }

  async create(): Promise<MasterRecord> {
    throw new Error('not used');
  }

  async update(): Promise<MasterRecord> {
    throw new Error('not used');
  }

  async deactivate(): Promise<void> {
    throw new Error('not used');
  }
}

function point(id: number, name: string, collaborator: number | null, active = true): MasterRecord {
  return {
    id,
    active,
    name,
    type: collaborator === null ? 'own' : 'external',
    address: `Calle ${id}`,
    city: 'Madrid',
    opening_hours: null,
    collaborator_id: collaborator,
  };
}

describe('Drivers and points with both parts', () => {
  let harness: RouterTestingHarness;
  let stub: StubApplications;
  let points: StubPoints;

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubApplications();
    points = new StubPoints();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAdminAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: CollaboratorApplicationsService, useValue: stub },
        { provide: MasterDataService, useValue: points },
      ],
    });
    harness = await RouterTestingHarness.create();
    await harness.navigateByUrl('/app/collaborators');
    await settle();
  });

  async function settle(): Promise<void> {
    await harness.fixture.whenStable();
    harness.detectChanges();
  }

  function pointRow(page: HTMLElement, name: string): HTMLTableRowElement {
    return [...page.querySelectorAll<HTMLTableRowElement>('.data-table tbody tr')].find((row) =>
      row.textContent?.includes(name),
    )!;
  }

  function button(scope: Element, label: string): HTMLButtonElement | undefined {
    return [...scope.querySelectorAll('button')].find((b) => b.textContent?.trim() === label);
  }

  it('lists the pickup points once, with Revoke on the approved collaborators', async () => {
    const page = harness.routeNativeElement!;

    const headings = [...page.querySelectorAll('h1, h2')].map((h) => h.textContent?.trim());
    expect(headings.filter((text) => text === 'Pickup points')).toHaveLength(1);
    expect(page.querySelector('section.pickup-points')).toBeNull();
    expect(page.querySelector('section.drivers')).not.toBeNull();
    expect(button(pointRow(page, 'Collaborator 4'), 'Revoke')).toBeDefined();
    expect(button(pointRow(page, 'amaSón Centro'), 'Revoke')).toBeUndefined();
  });

  it('revokes from the point row and reads the points again', async () => {
    const page = harness.routeNativeElement!;
    const before = points.lists;

    button(pointRow(page, 'Collaborator 4'), 'Revoke')!.click();
    await settle();
    const input = page.querySelector<HTMLInputElement>('.reason-form input')!;
    input.value = 'Closed shop';
    input.dispatchEvent(new Event('input'));
    page.querySelector<HTMLFormElement>('.reason-form')!.requestSubmit();
    await settle();

    expect(stub.calls).toEqual(['revoke 4 Closed shop']);
    expect(points.lists).toBe(before + 1);
  });

  it('reads the points again when a pickup point is approved', async () => {
    const page = harness.routeNativeElement!;
    const before = points.lists;

    button(page.querySelectorAll('section.pending tbody tr')[1], 'Approve')!.click();
    await settle();

    expect(stub.calls).toEqual(['approve 2']);
    expect(points.lists).toBe(before + 1);
  });
});
