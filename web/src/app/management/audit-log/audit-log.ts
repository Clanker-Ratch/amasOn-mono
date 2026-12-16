import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { formatSentAt } from '../mail/mail.service';
import {
  AUDIT_PAGE_SIZE,
  AuditEntry,
  AuditFilters,
  AuditLogService,
  startOfDay,
} from './audit-log.service';

/** Who the list is narrowed to, picked by clicking a user in it. */
interface UserFilter {
  readonly id: number;
  readonly email: string;
}

/**
 * The activity log of the user's department (AUD-02): who did what to which
 * record and when, newest first. Only heads of department open it; the API
 * checks it again and only returns their department's activity.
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
  /** False once a page came back shorter than a full one. */
  protected readonly hasMore = signal(false);
  protected readonly user = signal<UserFilter | null>(null);
  protected readonly entity = signal('');
  protected readonly from = signal('');
  protected readonly to = signal('');
  protected readonly formatDate = formatSentAt;

  constructor() {
    void this.search();
  }

  /** Loads the first page again with the current filters. */
  protected async search(): Promise<void> {
    if (this.from() && this.to() && this.from() > this.to()) {
      this.error.set('The start date must be on or before the end date.');
      return;
    }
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
    this.from.set('');
    this.to.set('');
    void this.search();
  }

  private async load(offset: number): Promise<void> {
    const filters: AuditFilters = {
      user: this.user()?.id,
      entity: this.entity().trim() || undefined,
      from: this.from() ? startOfDay(this.from()) : undefined,
      // The end date is inclusive in the form and exclusive in the API.
      before: this.to() ? startOfDay(this.to(), 1) : undefined,
      limit: AUDIT_PAGE_SIZE,
      offset,
    };
    try {
      const page = await this.service.entries(filters);
      this.entries.set([...(offset ? (this.entries() ?? []) : []), ...page]);
      this.hasMore.set(page.length === AUDIT_PAGE_SIZE);
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not load the audit log. Try again.'));
      if (!offset) this.entries.set([]);
    }
  }
}
