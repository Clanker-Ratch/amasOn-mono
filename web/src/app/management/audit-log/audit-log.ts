import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { formatSentAt } from '../mail/mail.service';
import {
  AUDIT_PAGE_SIZE,
  AuditAction,
  AuditCriteria,
  AuditEntry,
  AuditExportFormat,
  AuditLogService,
  PROCESS_ACTIONS,
  RECORD_ACTIONS,
  startOfDay,
} from './audit-log.service';

/** Who the list is narrowed to, picked by clicking a user in it. */
interface UserFilter {
  readonly id: number;
  readonly email: string;
}

/**
 * The log the administrator supervises the company with (AUD-02, AUD-04):
 * completed actions, processes started and abandoned, and failed procedures,
 * newest first. Only the administrator reads it; the API checks it.
 */
@Component({
  selector: 'app-audit-log',
  templateUrl: './audit-log.html',
  styleUrl: './audit-log.css',
})
export class AuditLog {
  private readonly service = inject(AuditLogService);

  protected readonly entries = signal<AuditEntry[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly loadingMore = signal(false);
  /** The format being exported, so its button can say so. */
  protected readonly exporting = signal<AuditExportFormat | null>(null);
  /** False once a page came back shorter than a full one. */
  protected readonly hasMore = signal(false);
  protected readonly user = signal<UserFilter | null>(null);
  protected readonly entity = signal('');
  protected readonly action = signal<AuditAction | ''>('');
  protected readonly from = signal('');
  protected readonly to = signal('');
  protected readonly formatDate = formatSentAt;
  protected readonly exportFormats: readonly AuditExportFormat[] = ['pdf'];
  protected readonly recordActions = RECORD_ACTIONS;
  protected readonly processActions = PROCESS_ACTIONS;

  constructor() {
    void this.search();
  }

  /** Loads the first page again with the current filters. */
  protected async search(): Promise<void> {
    if (!this.validDates()) return;
    this.entries.set(null);
    this.error.set(null);
    await this.load(0);
  }

  protected async loadMore(): Promise<void> {
    this.loadingMore.set(true);
    await this.load(this.entries()?.length ?? 0);
    this.loadingMore.set(false);
  }

  protected filterByUser(entry: AuditEntry): void {
    this.user.set({ id: entry.user_id, email: entry.user_email });
    void this.search();
  }

  protected clearUser(): void {
    this.user.set(null);
    void this.search();
  }

  protected clearFilters(): void {
    this.user.set(null);
    this.entity.set('');
    this.action.set('');
    this.from.set('');
    this.to.set('');
    void this.search();
  }

  /** Downloads every entry that matches the filters on screen. */
  protected async export(format: AuditExportFormat): Promise<void> {
    if (!this.validDates()) return;
    this.error.set(null);
    this.exporting.set(format);
    try {
      const blob = await this.service.export(format, this.criteria());
      const url = URL.createObjectURL(blob);
      const link = Object.assign(document.createElement('a'), {
        href: url,
        download: `audit-log-${new Date().toLocaleDateString('sv')}.${format}`,
      });
      link.click();
      // Firefox and Safari can cancel the download if the URL is revoked
      // in the same task as the click.
      setTimeout(() => URL.revokeObjectURL(url), 0);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not export the audit log. Try again.`));
    } finally {
      this.exporting.set(null);
    }
  }

  private validDates(): boolean {
    if (this.from() && this.to() && this.from() > this.to()) {
      this.error.set($localize`The start date must be on or before the end date.`);
      return false;
    }
    return true;
  }

  private criteria(): AuditCriteria {
    return {
      user: this.user()?.id,
      entity: this.entity().trim() || undefined,
      action: this.action() || undefined,
      from: this.from() ? startOfDay(this.from()) : undefined,
      // The end date is inclusive in the form and exclusive in the API.
      before: this.to() ? startOfDay(this.to(), 1) : undefined,
    };
  }

  private async load(offset: number): Promise<void> {
    try {
      const page = await this.service.entries({
        ...this.criteria(),
        limit: AUDIT_PAGE_SIZE,
        offset,
      });
      this.entries.set([...(offset ? (this.entries() ?? []) : []), ...page]);
      this.hasMore.set(page.length === AUDIT_PAGE_SIZE);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the audit log. Try again.`));
      if (!offset) this.entries.set([]);
    }
  }
}
