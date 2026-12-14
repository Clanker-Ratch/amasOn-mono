import { Injectable, inject } from '@angular/core';
import { AuthService } from '../../auth/auth.service';
import { SAMPLE_PERMISSIONS } from '../../auth/fake-auth.service';
import {
  MailService,
  Message,
  MessageNotFoundError,
  MessageSummary,
  NewMessage,
  RecipientNotApprovedError,
} from './mail.service';
import { TrustedContactsService } from './trusted-contacts.service';

// TODO(#27): sendExternal calls the external mail API of COM-03 once it exists.
// TODO(#17): replace with an implementation that calls /api/v1/messages once
// the mail API is merged. The API needs a way to list the colleagues a user
// can write to; until then they are the sample employees.

interface StoredMessage extends Omit<Message, 'read'> {
  readonly readBy: string[];
}

const STORAGE_KEY = 'amason.fake-mail';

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
  private readonly contacts = inject(TrustedContactsService);

  async inbox(): Promise<MessageSummary[]> {
    const me = this.me();
    return load()
      .filter((message) => message.to.includes(me))
      .sort((a, b) => Date.parse(b.sent_at) - Date.parse(a.sent_at))
      .map(({ body: _body, ...message }) => view(message, me));
  }

  async message(id: number): Promise<Message> {
    return view(this.find(load(), id), this.me());
  }

  async markAsRead(id: number): Promise<void> {
    const messages = load();
    const message = this.find(messages, id);
    if (message.to.includes(this.me()) && !message.readBy.includes(this.me())) {
      message.readBy.push(this.me());
      save(messages);
    }
  }

  async send(message: NewMessage): Promise<void> {
    this.store(message);
  }

  async sendExternal(message: NewMessage): Promise<void> {
    const approved = (await this.contacts.list())
      .filter((contact) => contact.status === 'approved')
      .map((contact) => contact.email);
    const refused = message.to.filter((address) => !approved.includes(address));
    if (refused.length > 0) throw new RecipientNotApprovedError(refused);
    // Nothing leaves the browser: the API sends it over SMTP (Mailpit in development).
    this.store(message);
  }

  private store({ to, subject, body }: NewMessage): void {
    const messages = load();
    messages.push({
      id: Math.max(0, ...messages.map((message) => message.id)) + 1,
      from: this.me(),
      to: [...to],
      subject,
      body,
      sent_at: new Date().toISOString(),
      readBy: [],
    });
    save(messages);
  }

  async colleagues(): Promise<string[]> {
    return Object.keys(SAMPLE_PERMISSIONS)
      .map((department) => `${department}@amason.com`)
      .filter((address) => address !== this.me());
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
      (candidate) => candidate.id === id && (candidate.from === me || candidate.to.includes(me)),
    );
    if (!message) throw new MessageNotFoundError();
    return message;
  }
}

function view<T extends Omit<StoredMessage, 'body'>>(
  { readBy, ...message }: T,
  me: string,
): Omit<T, 'readBy'> & { read?: boolean } {
  return message.to.includes(me) ? { ...message, read: readBy.includes(me) } : message;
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
