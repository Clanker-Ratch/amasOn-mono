/**
 * Daily dashboard (PAN-01), in the shape of `GET /api/v1/dashboard/today` in
 * `docs/specification.md`. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class DashboardService {
  abstract today(): Promise<Dashboard>;
}

export interface Dashboard {
  /** The Madrid day summarized, `YYYY-MM-DD`. */
  readonly date: string;
  /** Only for who manages shipments. */
  readonly shipments?: ShipmentSummary;
  /** Only for who issues invoices. */
  readonly invoices?: InvoiceSummary;
  /** The tasks the caller can act on, also those with nothing left. */
  readonly pending: readonly PendingTask[];
  /** Parts the API could not compute: `shipments`, `invoices` or a task code. */
  readonly unavailable?: readonly string[];
}

/** Shipments that reached each status today. */
export interface ShipmentSummary {
  readonly registered: number;
  readonly delivered: number;
  readonly incidents: number;
}

export interface InvoiceSummary {
  /** Issued today, voided ones left out. */
  readonly issued: number;
  readonly issued_cents: number;
  /** Every overdue invoice, whatever its issue date. */
  readonly overdue: number;
}

export interface PendingTask {
  readonly task: string;
  readonly count: number;
}

/** How the home page names a task and where it is done. */
export interface TaskView {
  readonly label: string;
  /** Section of the management web; none for the alerts, which live in the bell. */
  readonly path?: string;
}

export const TASK_VIEWS: Readonly<Record<string, TaskView>> = {
  unread_alerts: { label: $localize`Unread alerts` },
  collaborator_applications: {
    label: $localize`Collaborator applications to review`,
    path: 'collaborators',
  },
  agreements_negotiating: { label: $localize`Seller agreements in negotiation`, path: 'sellers' },
  seller_payouts: { label: $localize`Sellers waiting for a payout`, path: 'payouts' },
};
