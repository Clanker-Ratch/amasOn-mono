/**
 * Internal mail (WEB-02), in the shape of the API in #85
 * (`/api/v1/messages`). Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class MailService {
  /** Messages the user received, newest first. */
  abstract inbox(): Promise<MessageSummary[]>;

  /** Rejects with `MessageNotFoundError` if it does not exist or is someone else's. */
  abstract message(id: number): Promise<Message>;

  abstract markAsRead(id: number): Promise<void>;

  abstract send(message: NewMessage): Promise<void>;

  /**
   * Sends an email outside the company (COM-03), only to registered
   * collaborators (COM-02). Rejects with `RecipientNotCollaboratorError` when
   * one is not, as the API answers 409. The message stays in the sent folder.
   */
  abstract sendExternal(message: NewMessage): Promise<void>;

  /** Addresses the user can write to, without their own. */
  abstract colleagues(): Promise<string[]>;
}

export interface MessageSummary {
  readonly id: number;
  readonly from: string;
  readonly to: readonly string[];
  readonly subject: string;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly sent_at: string;
  /** Only present when the user is a recipient. */
  readonly read?: boolean;
}

export interface Message extends MessageSummary {
  readonly body: string;
}

export interface NewMessage {
  readonly to: readonly string[];
  readonly subject: string;
  readonly body: string;
}

/** Same limits as the API (`domain::mail`). */
export const MAX_SUBJECT_LENGTH = 200;
export const MAX_BODY_LENGTH = 20_000;

export class MessageNotFoundError extends Error {
  constructor() {
    super('This message does not exist.');
    this.name = 'MessageNotFoundError';
  }
}

/** The API answered 409: some recipients are not registered collaborators. */
export class RecipientNotCollaboratorError extends Error {
  constructor(readonly recipients: readonly string[]) {
    super(`Not registered collaborators: ${recipients.join(', ')}.`);
    this.name = 'RecipientNotCollaboratorError';
  }
}

const dateFormat = new Intl.DateTimeFormat('en-GB', {
  dateStyle: 'medium',
  timeStyle: 'short',
  timeZone: 'Europe/Madrid',
});

/** Shows a date in Madrid time, wherever the browser is. */
export function formatSentAt(sentAt: string): string {
  return dateFormat.format(new Date(sentAt));
}
