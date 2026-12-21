import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAdminAuthService } from '../../auth/fake-auth.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { UsersService } from '../users/users.service';
import { AccessRules, AccessRulesService } from './access-rules.service';

const ROLE_RULES: AccessRules = {
  holder: {
    type: 'role',
    id: 10,
    name: 'Accounting',
    members: [{ id: 4, email: 'ana@amason.com', mailbox: 'ana@amas0n.me' }],
  },
  folders: [
    {
      id: 1,
      path: 'Invoices',
      name: null,
      access_level: 'edit',
      via: 'role',
      role_name: 'Accounting',
    },
  ],
  documents: [],
};

const USER_RULES: AccessRules = {
  holder: {
    type: 'user',
    id: 4,
    name: 'Ana Ruiz',
    email: 'ana@amason.com',
    mailbox: 'ana@amas0n.me',
    roles: [{ id: 10, name: 'Accounting' }],
    department: { id: 20, name: 'Administration' },
    administrator: false,
  },
  folders: [
    { id: 9, path: 'Ana', name: null, access_level: 'owner', via: 'drive', role_name: null },
    {
      id: 1,
      path: 'Invoices',
      name: null,
      access_level: 'edit',
      via: 'role',
      role_name: 'Accounting',
    },
  ],
  documents: [
    {
      id: 7,
      path: 'Contracts',
      name: 'plan.pdf',
      access_level: 'view',
      via: 'user',
      role_name: null,
    },
  ],
};

class StubRules extends AccessRulesService {
  readonly asked: string[] = [];
  async ofRole(id: number): Promise<AccessRules> {
    this.asked.push(`role:${id}`);
    return ROLE_RULES;
  }
  async ofUser(id: number): Promise<AccessRules> {
    this.asked.push(`user:${id}`);
    return USER_RULES;
  }
}

describe('Access rules page', () => {
  let harness: RouterTestingHarness;
  let stub: StubRules;
  let listed: unknown[];

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubRules();
    listed = [];
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAdminAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AccessRulesService, useValue: stub },
        {
          provide: UsersService,
          useValue: {
            roles: async () => [{ id: 10, name: 'Accounting', department_id: 20 }],
            list: async (filters: unknown) => {
              listed.push(filters);
              return [
                { id: 4, email: 'ana@amason.com', type: 'employee' },
                { id: 99, email: 'simulator@amason.com', type: 'service' },
              ];
            },
          },
        },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function open(): Promise<HTMLElement> {
    await harness.navigateByUrl('/app/access-rules');
    await vi.waitFor(() =>
      expect(harness.routeNativeElement?.querySelectorAll('option').length).toBe(3),
    );
    return harness.routeNativeElement!;
  }

  async function pick(page: HTMLElement, value: string): Promise<void> {
    const select = page.querySelector<HTMLSelectElement>('select[name=holder]')!;
    select.value = value;
    select.dispatchEvent(new Event('change'));
    await vi.waitFor(() => expect(page.querySelector('.holder')).not.toBeNull());
    await harness.fixture.whenStable();
  }

  const cells = (page: HTMLElement, table: string) =>
    Array.from(page.querySelectorAll(`.${table} tbody tr`)).map((row) =>
      Array.from(row.querySelectorAll('td')).map((cell) => cell.textContent?.trim()),
    );

  it('lists roles and people, without service accounts', async () => {
    const page = await open();

    expect(listed).toEqual([{ group: 'system', active: true }]);
    expect(page.textContent).not.toContain('simulator@amason.com');
  });

  it("shows a role's folders and its members' mailboxes", async () => {
    const page = await open();
    await pick(page, 'role:10');

    expect(stub.asked).toEqual(['role:10']);
    expect(page.querySelector('.members')?.textContent).toContain('ana@amason.com — ana@amas0n.me');
    expect(cells(page, 'folders')).toEqual([['Invoices', 'edit', 'Role Accounting']]);
    expect(page.textContent).toContain('No file has its own permissions');
  });

  it("shows a person's mailbox, roles and every grant with its source", async () => {
    const page = await open();
    await pick(page, 'user:4');

    expect(stub.asked).toEqual(['user:4']);
    expect(page.querySelector('.mailbox')?.textContent).toContain('ana@amas0n.me');
    expect(page.querySelector('.holder-facts')?.textContent).toContain('Accounting');
    expect(cells(page, 'folders')).toEqual([
      ['Ana', 'owner', 'Own drive'],
      ['Invoices', 'edit', 'Role Accounting'],
    ]);
    expect(cells(page, 'documents')).toEqual([['plan.pdf', 'Contracts', 'view', 'This person']]);
  });
});
