import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import {
  Department,
  MailClientAccess,
  NewUser,
  Role,
  SERVICE_LABELS,
  USER_GROUP_LABELS,
  USER_LIMITS,
  USER_TYPE_LABELS,
  User,
  UserFilters,
  UserGroup,
  UserPatch,
  UserType,
  UsersService,
} from './users.service';

/** The values of the user form, as typed. */
interface UserForm {
  email: string;
  name: string;
  lastName: string;
  phone: string;
  /** A department id, or '' for none. */
  department: string;
  type: Exclude<UserType, 'service'>;
  password: string;
  /** Only for a new collaborator. */
  collaboratorKind: 'individual' | 'company';
  taxId: string;
  /** Empty means the user's own name. */
  legalName: string;
}

const EMPTY_FORM: UserForm = {
  email: '',
  name: '',
  lastName: '',
  phone: '',
  department: '',
  type: 'employee',
  password: '',
  collaboratorKind: 'individual',
  taxId: '',
  legalName: '',
};

/** The user being created (`id` null) or edited, and their roles. */
interface Editing {
  readonly id: number | null;
  /** The saved department, which decides the roles the user may hold. */
  readonly departmentId: number | null;
  /** The roles the user holds; empty while creating. */
  readonly roleIds: readonly number[];
}

/** The types created from each tab, the first one chosen by default. */
const GROUP_TYPES: Readonly<Record<UserGroup, UserForm['type'][]>> = {
  system: ['employee', 'admin'],
  collaborators: ['collaborator'],
  customers: ['customer'],
};

/**
 * Users and permissions (USR-07): the administrator sees them in three tabs
 * (system staff, collaborators and customers); list users with filters, create and edit
 * them, activate or deactivate their account and give them the roles of
 * their department. The administrator manages everybody; a head of department
 * only the employees and roles of their own department, which the API
 * enforces again on every request.
 */
@Component({
  selector: 'app-users',
  templateUrl: './users.html',
  styleUrl: './users.css',
})
export class Users {
  private readonly service = inject(UsersService);
  private readonly auth = inject(AuthService);

  protected readonly String = String;
  protected readonly limits = USER_LIMITS;
  protected readonly typeLabels = USER_TYPE_LABELS;
  protected readonly groupLabels = USER_GROUP_LABELS;
  protected readonly serviceLabels = SERVICE_LABELS;
  protected readonly groups = Object.keys(USER_GROUP_LABELS) as UserGroup[];
  /** A head of department only creates employees of their department. */
  protected readonly isAdmin = computed(() => this.auth.user()?.type === 'admin');
  /** The administrator's tab; a head of department only sees staff. */
  protected readonly group = signal<UserGroup>('system');
  protected readonly creatableTypes = computed<UserForm['type'][]>(() =>
    this.isAdmin() ? GROUP_TYPES[this.group()] : ['employee'],
  );

  protected readonly users = signal<User[] | null>(null);
  protected readonly listError = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly departments = signal<Department[]>([]);
  protected readonly roles = signal<Role[]>([]);

  // Filters, as chosen in the form; '' means any.
  protected readonly typeFilter = signal('');
  protected readonly departmentFilter = signal('');
  protected readonly activeFilter = signal('');

  protected readonly editing = signal<Editing | null>(null);
  protected readonly form = signal<UserForm>({ ...EMPTY_FORM });
  protected readonly formError = signal<string | null>(null);
  protected readonly saving = signal(false);
  /** The user whose activation is being changed. */
  protected readonly toggling = signal<number | null>(null);
  /** The role being assigned or revoked. */
  protected readonly changingRole = signal<number | null>(null);
  protected readonly roleError = signal<string | null>(null);
  /** The user whose mail client password is being created. */
  protected readonly resettingMail = signal<number | null>(null);
  /** The last mail client password, shown until the card is closed. */
  protected readonly mailAccess = signal<MailClientAccess | null>(null);

  /** Roles the edited user may hold: shared ones and those of their department. */
  protected readonly eligibleRoles = computed(() => {
    const department = this.editing()?.departmentId ?? null;
    return this.roles().filter(
      (role) => role.department_id === null || role.department_id === department,
    );
  });

  constructor() {
    void this.loadOptions();
    void this.search();
  }

  protected departmentName(id: number | null): string {
    if (id === null) return '—';
    return this.departments().find((d) => d.id === id)?.name ?? `#${id}`;
  }

  protected services(user: User): string {
    const services = user.services ?? [];
    return services.length ? services.map((s) => SERVICE_LABELS[s]).join(', ') : '—';
  }

  protected showGroup(group: UserGroup): void {
    if (group === this.group()) return;
    this.group.set(group);
    // Type and department only filter staff, so they do not carry over.
    this.typeFilter.set('');
    this.departmentFilter.set('');
    if (this.editing()?.id === null) this.editing.set(null);
    void this.search();
  }

  protected fullName(user: User): string {
    return user.last_name ? `${user.name} ${user.last_name}` : user.name;
  }

  protected async search(): Promise<void> {
    this.users.set(null);
    this.listError.set(null);
    const filters: UserFilters = {
      group: this.isAdmin() ? this.group() : undefined,
      type: (this.typeFilter() || undefined) as UserType | undefined,
      department_id: this.departmentFilter() ? Number(this.departmentFilter()) : undefined,
      active: this.activeFilter() ? this.activeFilter() === 'true' : undefined,
    };
    try {
      this.users.set(await this.service.list(filters));
    } catch (error) {
      this.listError.set(errorMessage(error, 'Could not load the users. Try again.'));
      this.users.set([]);
    }
  }

  protected clearFilters(): void {
    this.typeFilter.set('');
    this.departmentFilter.set('');
    this.activeFilter.set('');
    void this.search();
  }

  protected startCreating(): void {
    const departments = this.departments();
    this.form.set({
      ...EMPTY_FORM,
      type: this.creatableTypes()[0],
      // A head of department can only pick their own, the only one listed.
      department: !this.isAdmin() && departments.length ? String(departments[0].id) : '',
    });
    this.editing.set({ id: null, departmentId: null, roleIds: [] });
    this.formError.set(null);
    this.roleError.set(null);
    this.notice.set(null);
  }

  protected async startEditing(user: User): Promise<void> {
    this.notice.set(null);
    this.formError.set(null);
    this.roleError.set(null);
    try {
      const details = await this.service.get(user.id);
      this.form.set({
        email: details.email,
        name: details.name,
        lastName: details.last_name ?? '',
        phone: details.phone ?? '',
        department: details.department_id === null ? '' : String(details.department_id),
        type: details.type === 'service' ? 'employee' : details.type,
        password: '',
        collaboratorKind: 'individual',
        taxId: '',
        legalName: '',
      });
      this.editing.set({
        id: details.id,
        departmentId: details.department_id,
        roleIds: details.role_ids,
      });
    } catch (error) {
      this.listError.set(errorMessage(error, 'Could not open the user. Try again.'));
    }
  }

  protected cancelEditing(): void {
    this.editing.set(null);
  }

  protected setField<K extends keyof UserForm>(field: K, value: UserForm[K]): void {
    this.form.update((form) => ({ ...form, [field]: value }));
  }

  protected async save(): Promise<void> {
    const editing = this.editing();
    if (!editing || this.saving()) return;
    const form = this.form();
    const problem = validate(form, editing.id === null);
    if (problem) {
      this.formError.set(problem);
      return;
    }
    this.formError.set(null);
    this.saving.set(true);
    try {
      if (editing.id === null) {
        const created = await this.service.create(newUser(form));
        this.notice.set(`User ${created.email} created.`);
        if (created.type === 'employee') {
          // Roles come after the account exists, so the form stays open on
          // the new employee: a company driver is an employee with a role
          // that holds `routes.drive`.
          this.form.set({ ...form, password: '' });
          this.editing.set({ id: created.id, departmentId: created.department_id, roleIds: [] });
          await this.search();
          return;
        }
      } else {
        const updated = await this.service.update(editing.id, patch(form));
        this.notice.set(`User ${updated.email} saved.`);
      }
      this.editing.set(null);
      await this.search();
    } catch (error) {
      this.formError.set(errorMessage(error, 'Could not save the user. Try again.'));
    } finally {
      this.saving.set(false);
    }
  }

  protected async setActive(user: User, active: boolean): Promise<void> {
    if (this.toggling() !== null) return;
    this.toggling.set(user.id);
    this.notice.set(null);
    this.listError.set(null);
    try {
      const updated = await this.service.update(user.id, { active });
      // The answer has no services: keep those of the list.
      this.users.update((rows) =>
        (rows ?? []).map((row) => (row.id === user.id ? { ...row, ...updated } : row)),
      );
      this.notice.set(`${updated.email} ${active ? 'activated' : 'deactivated'}.`);
    } catch (error) {
      this.listError.set(errorMessage(error, 'Could not change the account. Try again.'));
    } finally {
      this.toggling.set(null);
    }
  }

  /** Only active staff have a mailbox, and only the administrator sets this. */
  protected hasMailbox(user: User): boolean {
    return this.isAdmin() && user.active && (user.type === 'employee' || user.type === 'admin');
  }

  protected async resetMailPassword(user: User): Promise<void> {
    if (this.resettingMail() !== null) return;
    this.resettingMail.set(user.id);
    this.notice.set(null);
    this.listError.set(null);
    this.mailAccess.set(null);
    try {
      this.mailAccess.set(await this.service.mailClientPassword(user.id));
    } catch (error) {
      this.listError.set(errorMessage(error, 'Could not create the mail password. Try again.'));
    } finally {
      this.resettingMail.set(null);
    }
  }

  protected hasRole(roleId: number): boolean {
    return this.editing()?.roleIds.includes(roleId) ?? false;
  }

  protected async toggleRole(role: Role, assign: boolean): Promise<void> {
    const editing = this.editing();
    if (!editing || editing.id === null || this.changingRole() !== null) return;
    this.changingRole.set(role.id);
    this.roleError.set(null);
    try {
      if (assign) await this.service.assignRole(editing.id, role.id);
      else await this.service.revokeRole(editing.id, role.id);
      const roleIds = assign
        ? [...editing.roleIds, role.id]
        : editing.roleIds.filter((id) => id !== role.id);
      this.editing.set({ ...editing, roleIds });
    } catch (error) {
      this.roleError.set(errorMessage(error, 'Could not change the role. Try again.'));
    } finally {
      this.changingRole.set(null);
    }
  }

  private async loadOptions(): Promise<void> {
    // The list still works without them: departments show by id.
    const [departments, roles] = await Promise.allSettled([
      this.service.departments(),
      this.service.roles(),
    ]);
    if (departments.status === 'fulfilled') this.departments.set(departments.value);
    if (roles.status === 'fulfilled') this.roles.set(roles.value);
  }
}

/** The first problem of the form, checked as the API does, or null. */
function validate(form: UserForm, creating: boolean): string | null {
  const email = form.email.trim();
  const [local, domain, ...rest] = email.split('@');
  if (!local || !domain || rest.length || /\s/.test(email) || email.length > USER_LIMITS.email) {
    return 'Enter a valid email.';
  }
  const name = form.name.trim();
  if (!name || name.length > USER_LIMITS.name) {
    return `Enter a name of up to ${USER_LIMITS.name} characters.`;
  }
  if (form.lastName.trim().length > USER_LIMITS.lastName) {
    return `The last name has up to ${USER_LIMITS.lastName} characters.`;
  }
  if (form.phone.trim().length > USER_LIMITS.phone) {
    return `The phone has up to ${USER_LIMITS.phone} characters.`;
  }
  if (form.type === 'employee' && !form.department) {
    return 'Choose the department of the employee.';
  }
  if (creating && form.type === 'collaborator') {
    const taxId = form.taxId.replace(/[\s-]/g, '');
    if (!/^[A-Za-z0-9]{1,15}$/.test(taxId)) {
      return 'Enter the tax ID of the collaborator: up to 15 letters and digits.';
    }
  }
  if (creating && form.password.length < USER_LIMITS.minPassword) {
    return `The password needs at least ${USER_LIMITS.minPassword} characters.`;
  }
  return null;
}

function optional(value: string): string | undefined {
  return value.trim() || undefined;
}

function newUser(form: UserForm): NewUser {
  return {
    email: form.email.trim(),
    name: form.name.trim(),
    last_name: optional(form.lastName),
    phone: optional(form.phone),
    department_id: form.department ? Number(form.department) : undefined,
    type: form.type,
    password: form.password,
    collaborator:
      form.type === 'collaborator'
        ? {
            type: form.collaboratorKind,
            tax_id: form.taxId.trim(),
            legal_name: form.legalName.trim() || `${form.name} ${form.lastName}`.trim(),
          }
        : undefined,
  };
}

function patch(form: UserForm): UserPatch {
  return {
    email: form.email.trim(),
    name: form.name.trim(),
    last_name: optional(form.lastName) ?? null,
    phone: optional(form.phone) ?? null,
    department_id: form.department ? Number(form.department) : null,
  };
}
