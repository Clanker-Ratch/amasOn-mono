/**
 * The activity log of the user's department (AUD-01, AUD-02), in the shape of
 * `GET /api/v1/audit-log` in `docs/specification.md`. Components depend on
 * this class only; `app.config.ts` decides which implementation runs.
 */
export abstract class AuditLogService {
  /**
   * One page of entries, newest first. The API only answers heads of
   * department, and only with the activity of their own department.
   */
  abstract entries(filters: AuditFilters): Promise<AuditEntry[]>;

  /**
   * Every entry that matches, as one CSV or PDF file
   * (`GET /api/v1/audit-log/export`). The API refuses more than 5,000 entries
   * with `EXPORT_TOO_LARGE`, so the user narrows the filters.
   */
  abstract export(format: AuditExportFormat, filters: AuditCriteria): Promise<Blob>;
}

export type AuditExportFormat = 'csv' | 'pdf';

export interface AuditEntry {
  readonly id: number;
  readonly user_id: number;
  /** Who acted. */
  readonly user_email: string;
  /** `create`, `update`, `delete`, `download`... */
  readonly action: string;
  /** Table of the record, such as `document` or `user`. */
  readonly entity: string;
  readonly entity_id: number | null;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly occurred_at: string;
}

/** What to look for, without paging. */
export interface AuditCriteria {
  readonly user?: number;
  readonly entity?: string;
  /** ISO 8601 instant, inclusive. */
  readonly from?: string;
  /** ISO 8601 instant, exclusive. */
  readonly before?: string;
}

export interface AuditFilters extends AuditCriteria {
  readonly limit: number;
  readonly offset: number;
}

/** Entries per page; the API accepts up to 100. */
export const AUDIT_PAGE_SIZE = 50;

/**
 * The instant a date picked in the form starts at, in the browser's time
 * zone, as the API wants it (ISO 8601 with an offset). `days` moves it, so the
 * end of a range can include its whole last day.
 */
export function startOfDay(date: string, days = 0): string {
  const [year, month, day] = date.split('-').map(Number);
  return new Date(year, month - 1, day + days).toISOString();
}
