import { Component, DestroyRef, inject, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { formatSentAt, MailService, MessageSummary } from '../mail.service';

/** How often the open inbox asks the API for new mail (the API reads Gmail every minute). */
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
      (error) =>
        this.error.set(errorMessage(error, $localize`Could not load your messages. Try again.`)),
    );

    const timer = setInterval(() => void this.refresh(), INBOX_REFRESH_MS);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
  }

  /**
   * Silent refresh: keeps the current list on failure and skips hidden tabs.
   * The list is keyed by message id, so the DOM, scroll and focus are preserved.
   */
  private async refresh(): Promise<void> {
    if (document.visibilityState === 'hidden' || this.messages() === null) return;
    try {
      this.messages.set(await this.mail.inbox());
    } catch {
      // Try again on the next cycle without bothering the user.
    }
  }
}
