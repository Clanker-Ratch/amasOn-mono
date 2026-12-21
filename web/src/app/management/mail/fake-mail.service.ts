import { Injectable, inject } from '@angular/core';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { SAMPLE_PERMISSIONS } from '../../auth/fake-auth.service';
import {
  Attachment,
  AttachmentNotFoundError,
  attachmentsProblem,
  Colleague,
  MailService,
  Message,
  MessageNotFoundError,
  MessageSummary,
  nameMatches,
  NewMessage,
  RecipientNotCollaboratorError,
  searchWords,
} from './mail.service';

/** Made-up people behind the sample accounts, one per department. */
const SAMPLE_NAMES: Readonly<Record<string, string>> = {
  administration: 'Ana Ruiz',
  logistics: 'Luis Gómez',
  accounting: 'Marta Sanz',
  sales: 'Sara López',
  purchasing: 'Pablo Martín',
  delivery: 'José Núñez',
};

// TODO(#27): sendExternal calls the external mail API of COM-03 once it exists.
// TODO(#17): replace with an implementation that calls /api/v1/messages once
// the mail API is merged. Colleagues are the sample accounts, with made-up names.

interface StoredMessage extends Omit<Message, 'read' | 'attachments'> {
  readonly readBy: string[];
  /** Who deleted their copy; missing until someone does. */
  deletedBy?: string[];
  /** Missing in sample data and in mail stored before attachments existed. */
  readonly attachments?: readonly StoredAttachment[];
}

interface StoredAttachment extends Attachment {
  /** The file as a data URL, so it fits in session storage. */
  readonly content: string;
}

const STORAGE_KEY = 'amason.fake-mail';

/** Sample accounts registered as collaborators: the only external recipients. */
export const SAMPLE_COLLABORATORS: readonly string[] = [
  'driver@transportes-ruiz.es',
  'orders@ferreteria-lopez.es',
];

const SAMPLE_MESSAGES: readonly StoredMessage[] = [
  {
    id: 1,
    from: 'administration@amason.com',
    to: Object.keys(SAMPLE_PERMISSIONS)
      .filter((department) => department !== 'administration')
      .map((department) => `${department}@amason.com`),
    subject: 'Welcome to internal mail',
    body: 'Hello everyone,\n\nFrom today we use this inbox for internal messages.\n\nAdministration',
    sent_at: '2026-12-11T09:00:00+01:00',
    readBy: ['logistics@amason.com'],
  },
  {
    id: 2,
    from: 'logistics@amason.com',
    to: ['administration@amason.com', 'delivery@amason.com'],
    subject: 'Van 3 in the workshop',
    body: 'Van 3 stays in the workshop until Monday.',
    sent_at: '2026-12-11T10:30:00+01:00',
    readBy: [],
  },
];

/**
 * Mail kept in session storage, so it survives a page reload and is shared by
 * the sample employees that log in on the same tab.
 */
@Injectable()
export class FakeMailService extends MailService {
  private readonly auth = inject(AuthService);

  async inbox(): Promise<MessageSummary[]> {
    const me = this.me();
    return load()
      .filter((message) => message.to.includes(me) && !message.deletedBy?.includes(me))
      .sort((a, b) => Date.parse(b.sent_at) - Date.parse(a.sent_at))
      .map(({ body: _body, attachments: _attachments, ...message }) => view(message, me));
  }

  async message(id: number): Promise<Message> {
    const { attachments = [], ...message } = this.find(load(), id);
    // The file stays in storage: the message only lists it, as the API does.
    const listed = attachments.map(({ content: _content, ...attachment }) => attachment);
    return { ...view(message, this.me()), attachments: listed };
  }

  async markAsRead(id: number): Promise<void> {
    const messages = load();
    const message = this.find(messages, id);
    if (message.to.includes(this.me()) && !message.readBy.includes(this.me())) {
      message.readBy.push(this.me());
      save(messages);
    }
  }

  async delete(id: number): Promise<void> {
    const messages = load();
    const message = this.find(messages, id);
    message.deletedBy = [...(message.deletedBy ?? []), this.me()];
    save(messages);
  }

  async send(message: NewMessage): Promise<void> {
    await this.store(message);
  }

  async sendExternal(message: NewMessage): Promise<void> {
    const refused = message.to.filter(
      (address) => !SAMPLE_COLLABORATORS.includes(address.trim().toLowerCase()),
    );
    if (refused.length > 0) throw new RecipientNotCollaboratorError(refused);
    // Nothing leaves the browser: the API sends it over SMTP (Mailpit in development).
    await this.store(message);
  }

  private async store({ to, subject, body, attachments = [] }: NewMessage): Promise<void> {
    // Like the API, files over the limits are refused and nothing is stored.
    const problem = attachmentsProblem(attachments);
    if (problem) throw new ApiError(422, 'INVALID_ATTACHMENT', problem);
    const stored = await Promise.all(
      attachments.map(async (file, index) => ({
        id: index + 1,
        name: file.name,
        mime_type: file.type || 'application/octet-stream',
        size_bytes: file.size,
        content: await dataUrl(file),
      })),
    );
    const messages = load();
    messages.push({
      id: Math.max(0, ...messages.map((message) => message.id)) + 1,
      from: this.me(),
      to: [...to],
      subject,
      body,
      sent_at: new Date().toISOString(),
      readBy: [],
      attachments: stored,
    });
    save(messages);
  }

  async downloadAttachment(messageId: number, attachmentId: number): Promise<Blob> {
    let message: StoredMessage;
    try {
      message = this.find(load(), messageId);
    } catch {
      throw new AttachmentNotFoundError();
    }
    const attachment = message.attachments?.find((candidate) => candidate.id === attachmentId);
    if (!attachment) throw new AttachmentNotFoundError();
    return (await fetch(attachment.content)).blob();
  }

  async findColleagues(text: string): Promise<Colleague[]> {
    const words = searchWords(text);
    if (words.length === 0) return [];
    return Object.keys(SAMPLE_PERMISSIONS)
      .map((department) => ({
        name: SAMPLE_NAMES[department] ?? department,
        email: `${department}@amason.com`,
      }))
      .filter(({ name, email }) => email !== this.me() && nameMatches(name, words));
  }

  private me(): string {
    const user = this.auth.user();
    if (!user) throw new Error('Not logged in.');
    return user.email;
  }

  /** Like the API, someone else's message answers as if it did not exist. */
  private find(messages: StoredMessage[], id: number): StoredMessage {
    const me = this.me();
    const message = messages.find(
      (candidate) =>
        candidate.id === id &&
        (candidate.from === me || candidate.to.includes(me)) &&
        !candidate.deletedBy?.includes(me),
    );
    if (!message) throw new MessageNotFoundError();
    return message;
  }
}

function view<T extends Omit<StoredMessage, 'body' | 'attachments'>>(
  { readBy, ...message }: T,
  me: string,
): Omit<T, 'readBy'> & { read?: boolean } {
  return message.to.includes(me) ? { ...message, read: readBy.includes(me) } : message;
}

function dataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

function load(): StoredMessage[] {
  try {
    const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) ?? 'null') as
      StoredMessage[] | null;
    return Array.isArray(stored) ? stored : structuredClone([...SAMPLE_MESSAGES]);
  } catch {
    return structuredClone([...SAMPLE_MESSAGES]);
  }
}

function save(messages: StoredMessage[]): void {
  sessionStorage.setItem(STORAGE_KEY, JSON.stringify(messages));
}
