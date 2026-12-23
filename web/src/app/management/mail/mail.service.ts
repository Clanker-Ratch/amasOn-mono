import { formatSize } from '../documents/documents.service';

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

  /**
   * Deletes the message from the user's own mailbox for good; the other
   * people keep their copies. Rejects with `MessageNotFoundError` as `message`.
   */
  abstract delete(id: number): Promise<void>;

  /** Sends the message with its `attachments`, if any (COM-09). */
  abstract send(message: NewMessage): Promise<void>;

  /**
   * Sends an email outside the company (COM-03), only to allowed addresses:
   * collaborators, customers and the administrator's allowlist (#552).
   * Rejects with `RecipientNotAllowedError` when one is not, as the API
   * answers 422 `RECIPIENT_NOT_ALLOWED`. Nothing is sent then.
   */
  abstract sendExternal(message: NewMessage): Promise<void>;

  /**
   * Active colleagues whose first name or surname starts with each word of
   * `text` (case and accents ignored), without the user. Never by address.
   */
  abstract findColleagues(text: string): Promise<Colleague[]>;

  /** The file of one attachment of a message the user sent or received. */
  abstract downloadAttachment(messageId: number, attachmentId: number): Promise<Blob>;
}

export interface Colleague {
  /** First name and surname. */
  readonly name: string;
  readonly email: string;
}

/** Lower case, without accents, so "jose" finds "José". */
function fold(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

/** The words of a search, folded; empty when there is nothing to look for. */
export function searchWords(text: string): string[] {
  return fold(text).split(/\s+/).filter(Boolean);
}

/** Whether every word of the search starts a word of the name. */
export function nameMatches(name: string, words: readonly string[]): boolean {
  const parts = fold(name).split(/[\s-]+/);
  return words.every((word) => parts.some((part) => part.startsWith(word)));
}

export interface MessageSummary {
  readonly id: number;
  readonly from: string;
  readonly to: readonly string[];
  readonly inbound_origin?: 'verified' | 'unverified' | 'unverified_identity' | 'unknown';
  readonly subject: string;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly sent_at: string;
  /** Only present when the user is a recipient. */
  readonly read?: boolean;
}

export interface Message extends MessageSummary {
  readonly body: string;
  /** Always present, empty when the message has none. */
  readonly attachments: readonly Attachment[];
}

export interface Attachment {
  readonly id: number;
  readonly name: string;
  readonly mime_type: string;
  readonly size_bytes: number;
}

export interface NewMessage {
  readonly to: readonly string[];
  readonly subject: string;
  readonly body: string;
  readonly attachments?: readonly File[];
}

/** Same limits as the API (`domain::mail`). */
export const MAX_SUBJECT_LENGTH = 200;
export const MAX_BODY_LENGTH = 20_000;

/** Attachment limits of the API (`domain::mail`, COM-09). */
export const MAX_ATTACHMENTS = 5;
export const MAX_ATTACHMENT_BYTES = 10 * 1024 * 1024;
export const MAX_ATTACHMENTS_TOTAL_BYTES = 15 * 1024 * 1024;
/** The types the API accepts, by extension, for the file picker and the checks. */
export const ATTACHMENT_EXTENSIONS: readonly string[] = [
  'pdf',
  'png',
  'jpg',
  'jpeg',
  'gif',
  'webp',
  'txt',
  'csv',
  'docx',
  'xlsx',
  'odt',
  'ods',
];

/**
 * Why these files cannot go with a message, or `null` if they can. The API
 * checks again; this only saves the user an upload that would be refused.
 */
export function attachmentsProblem(files: readonly File[]): string | null {
  if (files.length > MAX_ATTACHMENTS) {
    return $localize`A message can carry at most ${MAX_ATTACHMENTS} files.`;
  }
  const wrongType = files.find((file) => !ATTACHMENT_EXTENSIONS.includes(extension(file.name)));
  if (wrongType) {
    return $localize`${wrongType.name} cannot be attached. Attach PDF, images, text, CSV or office documents.`;
  }
  const tooLarge = files.find((file) => file.size > MAX_ATTACHMENT_BYTES);
  if (tooLarge) {
    return $localize`${tooLarge.name} is larger than ${formatSize(MAX_ATTACHMENT_BYTES)}.`;
  }
  const total = files.reduce((sum, file) => sum + file.size, 0);
  if (total > MAX_ATTACHMENTS_TOTAL_BYTES) {
    return $localize`The files add up to more than ${formatSize(MAX_ATTACHMENTS_TOTAL_BYTES)}.`;
  }
  return null;
}

function extension(name: string): string {
  const dot = name.lastIndexOf('.');
  return dot < 0 ? '' : name.slice(dot + 1).toLowerCase();
}

export class MessageNotFoundError extends Error {
  constructor() {
    super($localize`This message does not exist.`);
    this.name = 'MessageNotFoundError';
  }
}

/** The API answered 422 `RECIPIENT_NOT_ALLOWED`: some recipient is off the allowlist. */
export class RecipientNotAllowedError extends Error {
  constructor(readonly recipients: readonly string[]) {
    super(
      $localize`Not allowed outside addresses: ${recipients.join(', ')}:recipients:. Ask the administrator to add them.`,
    );
    this.name = 'RecipientNotAllowedError';
  }
}

/** The API answered 404: the attachment is gone or the message is not the user's. */
export class AttachmentNotFoundError extends Error {
  constructor() {
    super($localize`This attachment does not exist.`);
    this.name = 'AttachmentNotFoundError';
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
