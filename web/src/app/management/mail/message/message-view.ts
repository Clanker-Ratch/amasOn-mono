import { Component, OnInit, inject, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { formatSentAt, MailService, Message, MessageNotFoundError } from '../mail.service';

@Component({
  selector: 'app-message-view',
  imports: [RouterLink],
  templateUrl: './message-view.html',
  styleUrl: '../mail.css',
})
export class MessageView implements OnInit {
  private readonly mail = inject(MailService);

  /** From the route. */
  readonly id = input.required<string>();

  protected readonly message = signal<Message | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly formatSentAt = formatSentAt;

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
          : errorMessage(error, 'Could not open the message. Try again.'),
      );
    }
  }
}
