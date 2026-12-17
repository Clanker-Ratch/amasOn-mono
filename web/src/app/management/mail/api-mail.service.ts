import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
import {
  AttachmentNotFoundError,
  MailService,
  Message,
  MessageNotFoundError,
  MessageSummary,
  NewMessage,
  RecipientNotCollaboratorError,
} from './mail.service';

const MESSAGES_URL = '/api/v1/messages';

/** Internal mail through `/api/v1/messages` (COM-01). */
@Injectable()
export class ApiMailService extends MailService {
  private readonly http = inject(HttpClient);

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
      // The API answers 409 when a recipient is not a registered collaborator.
      // Its body does not say which one, so every recipient is shown to check.
      if (hasStatus(error, 409)) throw new RecipientNotCollaboratorError(message.to);
      throw error;
    }
  }

  /**
   * The API has no directory of colleagues for every employee (`/users` is
   * for administrators), so addresses are typed in the compose form.
   */
  async colleagues(): Promise<string[]> {
    return [];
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
