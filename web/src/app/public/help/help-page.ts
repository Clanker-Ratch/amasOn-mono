import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { homeUrl } from '../../auth/home-url';
import { LanguageSelector } from '../../language/language-selector';
import { HelpTicketsService } from './help-tickets.service';

/** Limits the API checks again. */
const MAX_FILES = 5;
const MAX_FILE_BYTES = 10 * 1024 * 1024;
export const MAX_MESSAGE = 5000;

interface Question {
  readonly question: string;
  readonly answer: string;
}

const FAQ: readonly Question[] = [
  {
    question: $localize`How do I track a shipment?`,
    answer: $localize`Enter its tracking code on the tracking page. You do not need an account.`,
  },
  {
    question: $localize`Do I need an account?`,
    answer: $localize`Only to pay for an order or send a parcel. Browsing the store and tracking a shipment work without one.`,
  },
  {
    question: $localize`How do I send a parcel?`,
    answer: $localize`In Send a parcel, enter its weight, size, origin and destination, pay the price shown and take it to the pickup point you chose.`,
  },
  {
    question: $localize`What if my parcel weighs more than I said?`,
    answer: $localize`The pickup point weighs and measures it. If it differs, we calculate the new price and the shipment goes on once you agree.`,
  },
  {
    question: $localize`How do I become a driver, a pickup point or a seller?`,
    answer: $localize`From your account, in Become a collaborator. Logistics reviews drivers and pickup points; administration reviews sellers.`,
  },
  {
    question: $localize`What happens after I open a ticket?`,
    answer: $localize`You get a ticket number and the administration department reviews it. Keep the number to refer to your ticket.`,
  },
];

/**
 * Help section (#509): frequently asked questions for everyone, and an
 * incident ticket with attached files for any logged-in account.
 */
@Component({
  selector: 'app-help-page',
  imports: [FormsModule, RouterLink, LanguageSelector],
  templateUrl: './help-page.html',
  styleUrl: './help-page.css',
  host: { class: 'brand-store' },
})
export class HelpPage {
  private readonly tickets = inject(HelpTicketsService);
  private readonly auth = inject(AuthService);

  protected readonly faq = FAQ;
  protected readonly maxMessage = MAX_MESSAGE;
  protected readonly user = this.auth.user;
  protected readonly back = computed(() => {
    const user = this.user();
    return user ? homeUrl(user) : '/store';
  });

  protected readonly message = signal('');
  protected readonly files = signal<readonly File[]>([]);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly opened = signal<number | null>(null);

  protected addFiles(input: HTMLInputElement): void {
    const chosen = Array.from(input.files ?? []);
    input.value = '';
    this.error.set(null);
    if (chosen.some((file) => file.size > MAX_FILE_BYTES)) {
      this.error.set($localize`Each file can be at most 10 MB.`);
      return;
    }
    const all = [...this.files(), ...chosen];
    if (all.length > MAX_FILES) {
      this.error.set($localize`You can attach at most 5 files.`);
      return;
    }
    this.files.set(all);
  }

  protected removeFile(index: number): void {
    this.files.update((files) => files.filter((_, i) => i !== index));
  }

  protected async submit(): Promise<void> {
    if (this.busy()) return;
    const message = this.message().trim();
    if (!message) {
      this.error.set($localize`Write what happened.`);
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      const ticket = await this.tickets.open(message, this.files());
      this.opened.set(ticket.number);
      this.message.set('');
      this.files.set([]);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`The ticket could not be sent. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected another(): void {
    this.opened.set(null);
  }

  protected size(bytes: number): string {
    return bytes < 1024 * 1024
      ? `${Math.max(1, Math.round(bytes / 1024))} KB`
      : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  }
}
