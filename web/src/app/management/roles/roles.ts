import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { Department, Role } from '../users/users.service';
import { Permission, RoleDetails, RoleFields, RolesService } from './roles.service';

@Component({
  selector: 'app-roles',
  templateUrl: './roles.html',
  styleUrl: './roles.css',
})
export class Roles {
  protected readonly aria = {
    edit: (name: string) => $localize`Edit ${name}`,
    remove: (name: string) => $localize`Delete ${name}`,
  };

  private readonly service = inject(RolesService);
  protected readonly roles = signal<Role[] | null>(null);
  protected readonly departments = signal<Department[]>([]);
  protected readonly permissions = signal<Permission[]>([]);
  protected readonly editing = signal<RoleDetails | null>(null);
  protected readonly creating = signal(false);
  protected readonly deleting = signal<Role | null>(null);
  protected readonly name = signal('');
  protected readonly description = signal('');
  protected readonly department = signal('');
  protected readonly selected = signal<number[]>([]);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly eligiblePermissions = computed(() => {
    const role = this.editing();
    return this.permissions().filter(
      (permission) =>
        role?.permission_ids.includes(permission.id) ||
        role?.department_id === null ||
        permission.department_id === null ||
        permission.department_id === role?.department_id,
    );
  });

  constructor() {
    void this.load();
  }

  protected async load(): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      const [roles, departments, permissions] = await Promise.all([
        this.service.list(),
        this.service.departments(),
        this.service.permissions(),
      ]);
      this.roles.set(roles);
      this.departments.set(departments);
      this.permissions.set(permissions);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load roles. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected departmentName(id: number | null): string {
    return id === null
      ? $localize`All departments`
      : (this.departments().find((d) => d.id === id)?.name ?? `#${id}`);
  }

  protected startCreating(): void {
    this.resetFeedback();
    this.creating.set(true);
    this.editing.set(null);
    this.name.set('');
    this.description.set('');
    this.department.set('');
    this.selected.set([]);
  }

  protected async startEditing(role: Role): Promise<void> {
    this.resetFeedback();
    this.busy.set(true);
    try {
      this.showRole(await this.service.get(role.id));
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not open the role. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected cancel(): void {
    this.creating.set(false);
    this.editing.set(null);
    this.deleting.set(null);
    this.resetFeedback();
  }

  protected async saveRole(): Promise<void> {
    if (this.busy()) return;
    this.resetFeedback();
    const role: RoleFields = {
      name: this.name().trim(),
      description: this.description().trim() || null,
      department_id: this.department() ? Number(this.department()) : null,
    };
    if (!role.name || role.name.length > 60 || (role.description?.length ?? 0) > 255) {
      this.error.set(
        $localize`Enter a role name of up to 60 characters and a description of up to 255.`,
      );
      return;
    }
    this.busy.set(true);
    try {
      const current = this.editing();
      const saved = current
        ? await this.service.update(current.id, role)
        : await this.service.create(role);
      this.showRole(saved);
      this.updateList(saved);
      this.notice.set(
        current ? $localize`Role updated.` : $localize`Role created. Choose its permissions below.`,
      );
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not save the role. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected setPermission(id: number, selected: boolean): void {
    this.selected.update((ids) => (selected ? [...ids, id] : ids.filter((value) => value !== id)));
  }

  protected async savePermissions(): Promise<void> {
    const role = this.editing();
    if (!role || this.busy()) return;
    this.resetFeedback();
    this.busy.set(true);
    try {
      const saved = await this.service.replacePermissions(role.id, this.selected());
      this.editing.set(saved);
      this.selected.set([...saved.permission_ids]);
      this.notice.set($localize`Permissions saved. Affected users will use their updated access.`);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not save the permissions. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected confirmDelete(role: Role): void {
    this.resetFeedback();
    this.deleting.set(role);
  }

  protected async deleteRole(): Promise<void> {
    const role = this.deleting();
    if (!role || this.busy()) return;
    this.resetFeedback();
    this.busy.set(true);
    try {
      await this.service.delete(role.id);
      this.roles.update((items) => (items ?? []).filter((item) => item.id !== role.id));
      this.deleting.set(null);
      this.notice.set($localize`Role deleted.`);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not delete the role. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  private showRole(role: RoleDetails): void {
    this.creating.set(false);
    this.editing.set(role);
    this.name.set(role.name);
    this.description.set(role.description ?? '');
    this.department.set(role.department_id === null ? '' : String(role.department_id));
    this.selected.set([...role.permission_ids]);
  }

  private updateList(role: Role): void {
    this.roles.update((items) =>
      [...(items ?? []).filter((item) => item.id !== role.id), role].sort((a, b) => a.id - b.id),
    );
  }

  private resetFeedback(): void {
    this.error.set(null);
    this.notice.set(null);
  }
}
