import { Component, DestroyRef, inject, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { LiveNotifications } from '../../notifications/live-notifications';
import { formatSentAt, MailService, MessageSummary } from '../mail.service';

/**
 * How often the open inbox reloads on its own. Mail sent from the web is
 * pushed, but mail from mail clients and the Internet reaches the mail
 * server without the API, so only a reload shows it.
 */
export const INBOX_REFRESH_MS = 45_000;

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

    // The API says when a message from the web reaches this user (ADR 0009),
    // so the list reloads at once. Outside the management layout there is no
    // socket and only the periodic reload runs.
    const live = inject(LiveNotifications, { optional: true });
    const stop = live?.watch(['mail.received'], () => void this.refresh());
    const timer = setInterval(() => {
      if (document.visibilityState !== 'hidden') void this.refresh();
    }, INBOX_REFRESH_MS);
    inject(DestroyRef).onDestroy(() => {
      stop?.();
      clearInterval(timer);
    });
  }

  /**
   * Silent refresh: keeps the current list on failure. The list is keyed by
   * message id, so the DOM, scroll and focus are preserved.
   */
  private async refresh(): Promise<void> {
    if (this.messages() === null) return;
    try {
      this.messages.set(await this.mail.inbox());
    } catch {
      // Try again on the next cycle without bothering the user.
    }
  }
}
