/**
 * Incident tickets of the Help section (#509): `POST /api/v1/help/tickets`
 * in `docs/specification.md`. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class HelpTicketsService {
  /** Opens a ticket with its message and attached files. */
  abstract open(message: string, files: readonly File[]): Promise<OpenedTicket>;
}

export interface OpenedTicket {
  /** The ticket's number, one more than the last one. */
  readonly number: number;
  readonly created_at: string;
  readonly attachments: number;
}
