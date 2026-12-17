/**
 * The alerts of the logged-in employee (NOT-01), in the shape of
 * `GET /api/v1/alerts` in `docs/specification.md`. Components depend on this
 * class only; `app.config.ts` decides which implementation runs.
 */
export abstract class AlertsService {
  /**
   * The 50 newest alerts, newest first, and the unread count of all of them.
   * With `unread`, only the unread ones are listed.
   */
  abstract list(unread?: boolean): Promise<AlertList>;

  /** Marks one alert as read. Reading it again is not an error. */
  abstract markRead(id: number): Promise<void>;
}

export interface AlertList {
  /** Every unread alert of the caller, not only the ones listed. */
  readonly unread: number;
  readonly alerts: readonly Alert[];
}

export interface Alert {
  readonly id: number;
  readonly type: string;
  readonly entity: string;
  readonly entity_id: number;
  readonly message: string;
  readonly is_read: boolean;
  readonly created_at: string;
}

const dateFormat = new Intl.DateTimeFormat('en-GB', {
  dateStyle: 'medium',
  timeStyle: 'short',
  timeZone: 'Europe/Madrid',
});

/** Shows when an alert was created in Madrid time, wherever the browser is. */
export function formatCreatedAt(createdAt: string): string {
  return dateFormat.format(new Date(createdAt));
}
