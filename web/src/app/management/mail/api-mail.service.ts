import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { ApiError, apiCall, hasStatus } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import {
  AttachmentNotFoundError,
  Colleague,
  MailService,
  Message,
  MessageNotFoundError,
  MessageSummary,
  NewMessage,
  nameMatches,
  RecipientNotAllowedError,
  searchWords,
} from './mail.service';

const MESSAGES_URL = '/api/v1/messages';
/** Any employee may search people here, as the spec says for #406. */
const PEOPLE_URL = '/api/v1/documents/people';

/** Internal mail through `/api/v1/messages` (COM-01). */
@Injectable()
export class ApiMailService extends MailService {
  private readonly http = inject(HttpClient);
  private readonly auth = inject(AuthService);

  async inbox(): Promise<MessageSummary[]> {
    const messages = await apiCall(
      this.http.get<MessageSummary[]>(MESSAGES_URL, { params: { folder: 'inbox' } }),
    );
    return messages.sort((a, b) => Date.parse(b.sent_at) - Date.parse(a.sent_at));
  }

  async message(id: number): Promise<Message> {
    try {
      return await apiCall(this.http.get<Message>(`${MESSAGES_URL}/${id}`));
    } catch (error) {
      // The API answers 404 for someone else's message too (ADR 0004).
      if (hasStatus(error, 404)) throw new MessageNotFoundError();
      throw error;
    }
  }

  async markAsRead(id: number): Promise<void> {
    await apiCall(this.http.patch(`${MESSAGES_URL}/${id}`, { read: true }));
  }

  async delete(id: number): Promise<void> {
    try {
      await apiCall(this.http.delete(`${MESSAGES_URL}/${id}`));
    } catch (error) {
      if (hasStatus(error, 404)) throw new MessageNotFoundError();
      throw error;
    }
  }

  async send({ to, subject, body, attachments = [] }: NewMessage): Promise<void> {
    const message = { to, subject, body };
    if (attachments.length === 0) {
      await apiCall(this.http.post(MESSAGES_URL, message));
      return;
    }
    // The API takes the same JSON in a `message` field and one `file` field per file.
    const form = new FormData();
    form.append('message', JSON.stringify(message));
    for (const file of attachments) form.append('file', file, file.name);
    await apiCall(this.http.post(MESSAGES_URL, form));
  }

  async sendExternal(message: NewMessage): Promise<void> {
    try {
      await this.send(message);
    } catch (error) {
      // The API answers 422 RECIPIENT_NOT_ALLOWED when a recipient is off the
      // allowlist (#552). Every recipient is shown to check.
      if (error instanceof ApiError && error.code === 'RECIPIENT_NOT_ALLOWED') {
        throw new RecipientNotAllowedError(message.to);
      }
      throw error;
    }
  }

  /**
   * `GET /documents/people` is the only search of employees open to all of
   * them (`/users` is for administrators). It also matches addresses and
   * whole substrings, so the longest word is sent and the answer is narrowed
   * to names here.
   */
  async findColleagues(text: string): Promise<Colleague[]> {
    const words = searchWords(text);
    if (words.length === 0) return [];
    const longest = text
      .trim()
      .split(/\s+/)
      .reduce((a, b) => (b.length > a.length ? b : a))
      .slice(0, 100);
    const people = await apiCall(
      this.http.get<Colleague[]>(PEOPLE_URL, { params: { q: longest } }),
    );
    const me = this.auth.user()?.email.toLowerCase();
    return people
      .filter((person) => person.email.toLowerCase() !== me && nameMatches(person.name, words))
      .map(({ name, email }) => ({ name, email }));
  }

  async downloadAttachment(messageId: number, attachmentId: number): Promise<Blob> {
    try {
      return await apiCall(
        this.http.get(`${MESSAGES_URL}/${messageId}/attachments/${attachmentId}`, {
          responseType: 'blob',
        }),
      );
    } catch (error) {
      // Someone else's message answers 404 as well.
      if (hasStatus(error, 404)) throw new AttachmentNotFoundError();
      throw error;
    }
  }
}
