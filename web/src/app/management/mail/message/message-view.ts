import { Component, OnInit, inject, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { formatSize } from '../../documents/documents.service';
import {
  Attachment,
  AttachmentNotFoundError,
  formatSentAt,
  MailService,
  Message,
  MessageNotFoundError,
} from '../mail.service';

@Component({
  selector: 'app-message-view',
  imports: [RouterLink],
  templateUrl: './message-view.html',
  styleUrl: '../mail.css',
})
export class MessageView implements OnInit {
  protected readonly aria = {
    download: (name: string) => $localize`Download ${name}`,
  };

  private readonly mail = inject(MailService);

  /** From the route. */
  readonly id = input.required<string>();

  protected readonly message = signal<Message | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly downloadError = signal<string | null>(null);
  protected readonly formatSentAt = formatSentAt;
  protected readonly formatSize = formatSize;

  async ngOnInit(): Promise<void> {
    try {
      const message = await this.mail.message(Number(this.id()));
      this.message.set(message);
      // Opening a message is reading it. Only recipients have a read flag.
      if (message.read === false) {
        await this.mail.markAsRead(message.id);
        this.message.set({ ...message, read: true });
      }
    } catch (error) {
      this.error.set(
        error instanceof MessageNotFoundError
          ? error.message
          : errorMessage(error, $localize`Could not open the message. Try again.`),
      );
    }
  }

  protected async download(message: Message, attachment: Attachment): Promise<void> {
    this.downloadError.set(null);
    try {
      const blob = await this.mail.downloadAttachment(message.id, attachment.id);
      // The API sends the file without a name: it is the one the message lists.
      const url = URL.createObjectURL(blob);
      const link = Object.assign(document.createElement('a'), {
        href: url,
        download: attachment.name,
      });
      link.click();
      URL.revokeObjectURL(url);
    } catch (error) {
      this.downloadError.set(
        error instanceof AttachmentNotFoundError
          ? error.message
          : errorMessage(error, $localize`Could not download ${attachment.name}. Try again.`),
      );
    }
  }
}
