import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { SessionUser } from '../../auth/session-user';
import {
  Department,
  MailClientAccess,
  NewUser,
  Role,
  User,
  UserFilters,
  UserPatch,
  UsersService,
  UserWithRoles,
} from './users.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

/** A logged-in session the test sets directly. */
class StubAuth extends AuthService {
  readonly current = signal<SessionUser | null>(null);
  readonly user = this.current.asReadonly();
  login(): Promise<SessionUser> {
    throw new Error('not used');
  }
  register(): Promise<SessionUser> {
    throw new Error('not used');
  }
  async logout(): Promise<void> {
    this.current.set(null);
  }
}

/** Answers from fixed lists and records every request. */
class StubUsers extends UsersService {
  rows: User[] = [];
  roleIds: Record<number, number[]> = {};
  roleList: Role[] = [];
  departmentList: Department[] = [];
  createError: Error | null = null;
  readonly filters: UserFilters[] = [];
  readonly created: NewUser[] = [];
  readonly patches: [number, UserPatch][] = [];
  readonly roleChanges: string[] = [];

  async list(filters: UserFilters): Promise<User[]> {
    this.filters.push(filters);
    return this.rows.filter(
      (u) =>
        (filters.active === undefined || u.active === filters.active) &&
        (filters.department_id === undefined || u.department_id === filters.department_id),
    );
  }
  async get(id: number): Promise<UserWithRoles> {
    return { ...this.rows.find((u) => u.id === id)!, role_ids: this.roleIds[id] ?? [] };
  }
  async create(user: NewUser): Promise<User> {
    this.created.push(user);
    if (this.createError) throw this.createError;
    const created = sample(100, { ...user, last_name: null, phone: null });
    this.rows = [...this.rows, created];
    return created;
  }
  async update(id: number, patch: UserPatch): Promise<User> {
    this.patches.push([id, patch]);
    const updated = { ...this.rows.find((u) => u.id === id)!, ...patch } as User;
    this.rows = this.rows.map((u) => (u.id === id ? updated : u));
    return updated;
  }
  async roles(): Promise<Role[]> {
    return this.roleList;
  }
  async departments(): Promise<Department[]> {
    return this.departmentList;
  }
  async assignRole(userId: number, roleId: number): Promise<void> {
    this.roleChanges.push(`+${userId}/${roleId}`);
  }
  async revokeRole(userId: number, roleId: number): Promise<void> {
    this.roleChanges.push(`-${userId}/${roleId}`);
  }
  readonly mailPasswords: number[] = [];
  async mailClientPassword(userId: number): Promise<MailClientAccess> {
    this.mailPasswords.push(userId);
    return {
      mailbox: `user${userId}@amas0n.me`,
      password: `app_secret_${this.mailPasswords.length}`,
      host: 'mail.amas0n.me',
      imap_port: 993,
      smtp_port: 465,
    };
  }
}

function sample(id: number, fields: Partial<User> = {}): User {
  return {
    id,
    email: `user${id}@amason.com`,
    name: `User ${id}`,
    last_name: 'Pérez',
    phone: null,
    type: 'employee',
    department_id: 10,
    active: true,
    ...fields,
  };
}

const ADMIN: SessionUser = {
  email: 'admin@amason.com',
  department: null,
  is_department_head: false,
  type: 'admin',
  permissions: [],
};

const HEAD: SessionUser = {
  email: 'sales-head@amason.com',
  department: 'Ventas',
  is_department_head: true,
  type: 'employee',
  permissions: [],
};

describe('Users page', () => {
  let harness: RouterTestingHarness;
  let stub: StubUsers;
  let auth: StubAuth;

  beforeEach(async () => {
    stub = new StubUsers();
    stub.departmentList = [
      { id: 20, name: 'Contabilidad' },
      { id: 10, name: 'Ventas' },
    ];
    stub.roleList = [
      { id: 1, name: 'Sales agent', department_id: 10 },
      { id: 2, name: 'Accountant', department_id: 20 },
      { id: 3, name: 'Map viewer', department_id: null },
    ];
    auth = new StubAuth();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useValue: auth },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: UsersService, useValue: stub },
        { provide: DashboardService, useClass: FakeDashboardService },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(user: SessionUser): Promise<HTMLElement> {
    auth.current.set(user);
    await harness.navigateByUrl('/app/users');
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading|Saving/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  function button(scope: Element, text: string): HTMLButtonElement {
    return Array.from(scope.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === text,
    )!;
  }

  function type(page: HTMLElement, selector: string, value: string): void {
    const input = page.querySelector<HTMLInputElement>(selector)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  }

  function choose(page: HTMLElement, selector: string, value: string): void {
    const select = page.querySelector<HTMLSelectElement>(selector)!;
    select.value = value;
    select.dispatchEvent(new Event('change'));
  }

  const rows = (page: HTMLElement) => page.querySelectorAll<HTMLElement>('tbody tr');

  it('is hidden from employees who are not heads of department', async () => {
    const page = await openAs({ ...HEAD, is_department_head: false });

    expect(page.textContent).not.toContain('New user');
  });

  it('lists the users with their department name and status', async () => {
    stub.rows = [sample(1), sample(2, { department_id: 20, active: false })];

    const page = await openAs(ADMIN);

    expect(rows(page).length).toBe(2);
    expect(rows(page)[0].textContent).toContain('User 1 Pérez');
    expect(rows(page)[0].textContent).toContain('Ventas');
    expect(rows(page)[1].textContent).toContain('Contabilidad');
    expect(rows(page)[1].textContent).toContain('Inactive');
  });

  it('filters by department and status', async () => {
    stub.rows = [sample(1), sample(2, { department_id: 20 })];
    const page = await openAs(ADMIN);

    choose(page, 'select[name=department-filter]', '20');
    choose(page, 'select[name=active-filter]', 'true');
    button(page, 'Search').click();
    await settle();

    expect(stub.filters.at(-1)).toEqual({
      group: 'system',
      type: undefined,
      department_id: 20,
      active: true,
    });
    expect(rows(page).length).toBe(1);
  });

  it('shows system users, collaborators and customers in separate tabs', async () => {
    stub.rows = [
      sample(1),
      sample(2, { type: 'customer', department_id: null, services: ['driver', 'seller'] }),
    ];
    const page = await openAs(ADMIN);

    const tabs = Array.from(page.querySelectorAll('[role=tab]'));
    expect(tabs.map((t) => t.textContent?.trim())).toEqual([
      'System',
      'Collaborators',
      'Customers',
    ]);
    expect(stub.filters.at(-1)?.group).toBe('system');
    expect(page.querySelector('thead')?.textContent).toContain('Department');

    button(page, 'Collaborators').click();
    await settle();
    expect(stub.filters.at(-1)?.group).toBe('collaborators');
    expect(page.querySelector('[role=tab][aria-selected=true]')?.textContent?.trim()).toBe(
      'Collaborators',
    );
    expect(page.querySelector('thead')?.textContent).toContain('Services');
    expect(page.querySelector('thead')?.textContent).not.toContain('Department');
    expect(page.querySelector('select[name=type-filter]')).toBeNull();
    expect(rows(page)[1].textContent).toContain('Driver, Seller');

    button(page, 'Customers').click();
    await settle();
    expect(stub.filters.at(-1)?.group).toBe('customers');
    expect(page.querySelector('thead')?.textContent).not.toContain('Services');
    button(page, 'New user').click();
    await harness.fixture.whenStable();
    const types = page.querySelectorAll('select[name=type] option');
    expect(Array.from(types).map((o) => o.textContent?.trim())).toEqual(['Customer']);
  });

  it('shows no tabs to a head of department', async () => {
    stub.departmentList = [{ id: 10, name: 'Ventas' }];
    const page = await openAs(HEAD);

    expect(page.querySelector('[role=tablist]')).toBeNull();
    expect(stub.filters.at(-1)?.group).toBeUndefined();
  });

  it('creates a user', async () => {
    const page = await openAs(ADMIN);

    button(page, 'New user').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=email]', ' new@amason.com ');
    type(page, 'input[name=name]', 'Ana');
    choose(page, 'select[name=department]', '10');
    type(page, 'input[name=password]', 'long enough password');
    button(page, 'Create user').click();
    await settle();

    expect(stub.created).toEqual([
      {
        email: 'new@amason.com',
        name: 'Ana',
        last_name: undefined,
        phone: undefined,
        department_id: 10,
        type: 'employee',
        password: 'long enough password',
      },
    ]);
    expect(page.querySelector('[role=status]')?.textContent).toContain('created');
    expect(rows(page).length).toBe(1);
    // The form stays open on the new employee, so a role can be given at once.
    expect(page.querySelector('[role=dialog]')?.textContent).toContain('Roles and permissions');
  });

  it('creates a collaborator with its tax ID and legal name', async () => {
    const page = await openAs(ADMIN);

    button(page, 'Collaborators').click();
    await settle();
    button(page, 'New user').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=email]', 'ana@example.com');
    type(page, 'input[name=name]', 'Ana');
    type(page, 'input[name=tax_id]', '12345678z');
    type(page, 'input[name=password]', 'long enough password');
    button(page, 'Create user').click();
    await settle();

    expect(stub.created[0].collaborator).toEqual({
      type: 'individual',
      tax_id: '12345678z',
      legal_name: 'Ana',
    });
  });

  it('asks for the tax ID of a collaborator', async () => {
    const page = await openAs(ADMIN);

    button(page, 'Collaborators').click();
    await settle();
    button(page, 'New user').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=email]', 'ana@example.com');
    type(page, 'input[name=name]', 'Ana');
    type(page, 'input[name=password]', 'long enough password');
    button(page, 'Create user').click();
    await harness.fixture.whenStable();

    expect(stub.created).toEqual([]);
    expect(page.querySelector('[role=dialog] .error')?.textContent).toContain('tax ID');
  });

  it('checks the form before sending it', async () => {
    const page = await openAs(ADMIN);

    button(page, 'New user').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=email]', 'new@amason.com');
    type(page, 'input[name=name]', 'Ana');
    choose(page, 'select[name=department]', '10');
    type(page, 'input[name=password]', 'short');
    button(page, 'Create user').click();
    await harness.fixture.whenStable();

    expect(stub.created).toEqual([]);
    expect(page.querySelector('[role=dialog] .error')?.textContent).toContain('10 characters');
  });

  it('shows the reason the API gives', async () => {
    stub.createError = new ApiError(409, 'EMAIL_ALREADY_REGISTERED', 'Email is already registered');
    const page = await openAs(ADMIN);

    button(page, 'New user').click();
    await harness.fixture.whenStable();
    type(page, 'input[name=email]', 'taken@amason.com');
    type(page, 'input[name=name]', 'Ana');
    choose(page, 'select[name=department]', '10');
    type(page, 'input[name=password]', 'long enough password');
    button(page, 'Create user').click();
    await settle();

    expect(page.querySelector('[role=dialog] .error')?.textContent).toContain(
      'Email is already registered',
    );
  });

  it('lets a head of department create only employees of their department', async () => {
    stub.departmentList = [{ id: 10, name: 'Ventas' }];
    const page = await openAs(HEAD);

    button(page, 'New user').click();
    await harness.fixture.whenStable();

    const types = page.querySelectorAll('select[name=type] option');
    expect(Array.from(types).map((o) => o.textContent?.trim())).toEqual(['Employee']);
    expect(page.querySelector<HTMLSelectElement>('select[name=department]')!.value).toBe('10');
    expect(page.querySelector('select[name=department-filter]')).toBeNull();
  });

  it('edits a user and clears an optional field', async () => {
    stub.rows = [sample(1, { phone: '600000000' })];
    const page = await openAs(ADMIN);

    button(rows(page)[0], 'Edit').click();
    await settle();
    type(page, 'input[name=name]', 'Renamed');
    type(page, 'input[name=phone]', '');
    button(page, 'Save').click();
    await settle();

    expect(stub.patches).toEqual([
      [
        1,
        {
          email: 'user1@amason.com',
          name: 'Renamed',
          last_name: 'Pérez',
          phone: null,
          department_id: 10,
        },
      ],
    ]);
    expect(rows(page)[0].textContent).toContain('Renamed');
  });

  it('deactivates and activates an account', async () => {
    stub.rows = [sample(1)];
    const page = await openAs(ADMIN);

    button(rows(page)[0], 'Deactivate').click();
    await settle();
    expect(rows(page)[0].textContent).toContain('Inactive');
    button(rows(page)[0], 'Activate').click();
    await settle();

    expect(stub.patches).toEqual([
      [1, { active: false }],
      [1, { active: true }],
    ]);
    expect(rows(page)[0].textContent).toContain('Active');
  });

  it('gives an employee a mail client password and shows it once', async () => {
    stub.rows = [
      sample(1),
      sample(2, { active: false }),
      sample(3, { type: 'customer', department_id: null }),
    ];
    const page = await openAs(ADMIN);

    expect(button(rows(page)[1], 'Mail password')).toBeUndefined();
    button(rows(page)[0], 'Mail password').click();
    await settle();

    expect(stub.mailPasswords).toEqual([1]);
    const card = page.querySelector('.mail-access')!;
    expect(card.textContent).toContain('user1@amas0n.me');
    expect(card.textContent).toContain('app_secret_1');
    expect(card.textContent).toContain('mail.amas0n.me');
    expect(card.textContent).toContain('993');
    button(card, 'Close').click();
    await settle();
    expect(page.querySelector('.mail-access')).toBeNull();
  });

  it('does not offer mail passwords to a head of department', async () => {
    stub.rows = [sample(1)];
    const page = await openAs(HEAD);

    expect(button(rows(page)[0], 'Mail password')).toBeUndefined();
  });

  it('offers only the roles of the user department and shared ones', async () => {
    stub.rows = [sample(1)];
    stub.roleIds = { 1: [1] };
    const page = await openAs(ADMIN);

    button(rows(page)[0], 'Edit').click();
    await settle();

    const roles = Array.from(page.querySelectorAll<HTMLElement>('.roles .role'));
    expect(roles.map((r) => r.textContent?.trim().split(/\s+·/)[0].trim())).toEqual([
      'Sales agent',
      'Map viewer',
    ]);
    expect(roles[0].querySelector<HTMLInputElement>('input')!.checked).toBe(true);
    expect(roles[1].querySelector<HTMLInputElement>('input')!.checked).toBe(false);
  });

  it('assigns and revokes roles', async () => {
    stub.rows = [sample(1)];
    stub.roleIds = { 1: [1] };
    const page = await openAs(ADMIN);

    button(rows(page)[0], 'Edit').click();
    await settle();
    const boxes = () => page.querySelectorAll<HTMLInputElement>('.roles input[type=checkbox]');
    boxes()[1].checked = true;
    boxes()[1].dispatchEvent(new Event('change'));
    await settle();
    boxes()[0].checked = false;
    boxes()[0].dispatchEvent(new Event('change'));
    await settle();

    expect(stub.roleChanges).toEqual(['+1/3', '-1/1']);
    expect(boxes()[0].checked).toBe(false);
    expect(boxes()[1].checked).toBe(true);
  });
});
