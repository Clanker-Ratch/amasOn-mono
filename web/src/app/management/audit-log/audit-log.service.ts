/**
 * The log the administrator supervises the company with (AUD-01 to AUD-04),
 * in the shape of
 * `GET /api/v1/audit-log` in `docs/specification.md`. Components depend on
 * this class only; `app.config.ts` decides which implementation runs.
 */
export abstract class AuditLogService {
  /**
   * One page of entries, newest first. Only the administrator reads the log.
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

/** Completed actions on a record. */
export const RECORD_ACTIONS = [
  'create',
  'update',
  'delete',
  'read',
  'download',
  'login',
  'login_failed',
] as const;

/**
 * What happened to a process. In these entries the entity is the block, such
 * as `shipments`, and `process` names the process.
 */
export const PROCESS_ACTIONS = ['started', 'abandoned', 'failed'] as const;

/** A request the API refused with 403. The entity is the block and `process` the request. */
export const DENIED_ACTION = 'denied';

export type AuditAction =
  (typeof RECORD_ACTIONS)[number] | (typeof PROCESS_ACTIONS)[number] | typeof DENIED_ACTION;

/** Whether an entry is a success or an error (`denied`, `login_failed` or `failed`). */
export type AuditResult = 'success' | 'error';

/** The actions the API counts as errors for the `result` filter. */
export const ERROR_ACTIONS: readonly AuditAction[] = [DENIED_ACTION, 'login_failed', 'failed'];

export interface AuditEntry {
  readonly id: number;
  readonly user_id: number;
  /** Who acted. */
  readonly user_email: string;
  readonly action: AuditAction;
  /** Table of the record, such as `document`, or the block of a process. */
  readonly entity: string;
  readonly entity_id: number | null;
  /** Name of the process in started, abandoned and failed entries. */
  readonly process: string | null;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly occurred_at: string;
}

/** What to look for, without paging. */
export interface AuditCriteria {
  readonly user?: number;
  /** Table of the record, or block of the process. */
  readonly entity?: string;
  readonly action?: AuditAction;
  readonly result?: AuditResult;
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
