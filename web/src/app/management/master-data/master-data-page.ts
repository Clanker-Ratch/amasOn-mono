import { Component, OnInit, computed, inject, input, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import {
  Field,
  FormValues,
  MasterDataKind,
  emptyValues,
  isShown,
  recordValues,
  toBody,
} from './kinds';
import { MasterDataService, MasterRecord, PAGE_SIZE } from './master-data.service';

/**
 * The list with search, and the create and edit form, of one kind of master
 * data (WEB-05). Records are deactivated, never deleted. Buttons the user may
 * not use are hidden; the API checks every permission again.
 */
@Component({
  selector: 'app-master-data-page',
  templateUrl: './master-data-page.html',
  styleUrl: './master-data-page.css',
})
export class MasterDataPage implements OnInit {
  private readonly service = inject(MasterDataService);
  private readonly auth = inject(AuthService);

  readonly kind = input.required<MasterDataKind>();

  protected readonly query = signal('');
  protected readonly includeInactive = signal(false);
  protected readonly offset = signal(0);
  protected readonly records = signal<MasterRecord[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);

  /** The record in the form: null when closed, `{ id: null }` for a new one. */
  protected readonly editing = signal<{ id: number | null } | null>(null);
  protected readonly values = signal<FormValues>({});
  protected readonly saving = signal(false);
  protected readonly formError = signal<string | null>(null);
  /** The record whose deactivation waits for a second click. */
  protected readonly confirming = signal<number | null>(null);

  protected readonly pageSize = PAGE_SIZE;

  private readonly isAdmin = computed(() => this.auth.user()?.type === 'admin');
  protected readonly canEdit = computed(() => this.auth.hasPermission(this.kind().permission));
  /** Creating and switching on or off; only the administrator for pickup points. */
  protected readonly canControl = computed(() =>
    this.kind().adminControlsAvailability ? this.isAdmin() : this.canEdit(),
  );
  protected readonly shownFields = computed(() =>
    this.kind().fields.filter((field) => isShown(field, this.values())),
  );

  ngOnInit(): void {
    void this.load();
  }

  protected search(): void {
    this.offset.set(0);
    void this.load();
  }

  protected page(step: -1 | 1): void {
    this.offset.update((offset) => Math.max(0, offset + step * PAGE_SIZE));
    void this.load();
  }

  protected setIncludeInactive(value: boolean): void {
    this.includeInactive.set(value);
    this.search();
  }

  protected openNew(): void {
    this.notice.set(null);
    this.formError.set(null);
    this.values.set(emptyValues(this.kind()));
    this.editing.set({ id: null });
  }

  protected openEdit(record: MasterRecord): void {
    this.notice.set(null);
    this.formError.set(null);
    this.values.set(recordValues(this.kind(), record));
    this.editing.set({ id: record.id });
  }

  protected close(): void {
    this.editing.set(null);
  }

  protected setValue(field: Field, value: string): void {
    this.values.update((values) => ({ ...values, [field.key]: value }));
  }

  protected async save(): Promise<void> {
    const editing = this.editing();
    if (!editing || this.saving()) return;
    const kind = this.kind();
    const body = toBody(kind, this.values());
    this.saving.set(true);
    this.formError.set(null);
    try {
      if (editing.id === null) {
        await this.service.create(kind.resource, body);
        this.notice.set(`The ${kind.singular} was created.`);
      } else {
        await this.service.update(kind.resource, editing.id, body);
        this.notice.set(`The ${kind.singular} was saved.`);
      }
      this.editing.set(null);
      await this.load();
    } catch (error) {
      this.formError.set(errorMessage(error, `Could not save the ${kind.singular}. Try again.`));
    } finally {
      this.saving.set(false);
    }
  }

  protected async deactivate(record: MasterRecord): Promise<void> {
    if (this.confirming() !== record.id) {
      this.confirming.set(record.id);
      return;
    }
    this.confirming.set(null);
    await this.change(() => this.service.deactivate(this.kind().resource, record.id));
  }

  protected async reactivate(record: MasterRecord): Promise<void> {
    await this.change(() => this.service.update(this.kind().resource, record.id, { active: true }));
  }

  private async change(call: () => Promise<unknown>): Promise<void> {
    this.notice.set(null);
    this.error.set(null);
    try {
      await call();
      await this.load();
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not change it. Try again.'));
    }
  }

  private async load(): Promise<void> {
    this.error.set(null);
    try {
      this.records.set(
        await this.service.list(this.kind().resource, {
          q: this.query(),
          includeInactive: this.includeInactive(),
          offset: this.offset(),
        }),
      );
    } catch (error) {
      this.records.update((records) => records ?? []);
      this.error.set(errorMessage(error, 'Could not load the list. Try again.'));
    }
  }
}
