import { Component, inject, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { formatSentAt, MailService, MessageSummary } from '../mail.service';

@Component({
  selector: 'app-inbox',
  imports: [RouterLink],
  templateUrl: './inbox.html',
  styleUrl: '../mail.css',
})
export class Inbox {
  private readonly mail = inject(MailService);

  /** Set by the compose page after sending, from the `sent` query parameter. */
  readonly sent = input<string | undefined>();

  protected readonly messages = signal<MessageSummary[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly formatSentAt = formatSentAt;

  constructor() {
    this.mail.inbox().then(
      (messages) => this.messages.set(messages),
      (error) => this.error.set(errorMessage(error, 'Could not load your messages. Try again.')),
    );
  }
}
