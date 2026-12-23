import { Component, OnInit, computed, inject, input, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { MasterDataForm } from './master-data-form';
import { MasterDataKind } from './kinds';
import { MasterDataService, MasterRecord, PAGE_SIZE } from './master-data.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** One more button on the rows it applies to, given by the page around the list. */
export interface RowAction {
  readonly label: string;
  readonly applies: (record: MasterRecord) => boolean;
  readonly run: (record: MasterRecord) => void;
}

/**
 * The list with search, and the create and edit form, of one kind of master
 * data (WEB-05). Records are deactivated, never deleted. Buttons the user may
 * not use are hidden; the API checks every permission again.
 */
@Component({
  selector: 'app-master-data-page',
  imports: [MasterDataForm, StackedTable],
  templateUrl: './master-data-page.html',
  styleUrl: './master-data-page.css',
})
export class MasterDataPage implements OnInit {
  private readonly service = inject(MasterDataService);
  private readonly auth = inject(AuthService);

  readonly kind = input.required<MasterDataKind>();
  readonly rowAction = input<RowAction | null>(null);

  protected readonly query = signal('');
  protected readonly includeInactive = signal(false);
  protected readonly offset = signal(0);
  protected readonly records = signal<MasterRecord[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);

  /** The record in the form: null when closed, `{ record: null }` for a new one. */
  protected readonly editing = signal<{ record: MasterRecord | null } | null>(null);
  /** The record whose deactivation waits for a second click. */
  protected readonly confirming = signal<number | null>(null);

  protected readonly pageSize = PAGE_SIZE;

  private readonly isAdmin = computed(() => this.auth.user()?.type === 'admin');
  protected readonly canEdit = computed(() => this.auth.hasPermission(this.kind().permission));
  /** Creating and switching on or off; only the administrator for pickup points. */
  protected readonly canControl = computed(() =>
    this.kind().adminControlsAvailability ? this.isAdmin() : this.canEdit(),
  );

  ngOnInit(): void {
    void this.load();
  }

  /** Reads the current page again, after a change made outside the list. */
  reload(): void {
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
    this.editing.set({ record: null });
  }

  protected openEdit(record: MasterRecord): void {
    this.notice.set(null);
    this.editing.set({ record });
  }

  protected close(): void {
    this.editing.set(null);
  }

  protected async onSaved(message: string): Promise<void> {
    this.editing.set(null);
    this.notice.set(message);
    await this.load();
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
      this.error.set(errorMessage(error, $localize`Could not change it. Try again.`));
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
      this.error.set(errorMessage(error, $localize`Could not load the list. Try again.`));
    }
  }
}
