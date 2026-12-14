import { Component, computed, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { TrustedContact, TrustedContactsService } from '../trusted-contacts.service';

/**
 * The manager's screen for contact requests (WEB-03): approve or reject the
 * pending ones, and see who is already approved or rejected.
 */
@Component({
  selector: 'app-contact-requests',
  imports: [RouterLink],
  templateUrl: './contact-requests.html',
  styleUrl: '../mail.css',
})
export class ContactRequests {
  private readonly service = inject(TrustedContactsService);

  protected readonly contacts = signal<TrustedContact[] | null>(null);
  protected readonly pending = computed(() =>
    (this.contacts() ?? []).filter((contact) => contact.status === 'pending'),
  );
  protected readonly reviewed = computed(() =>
    (this.contacts() ?? []).filter((contact) => contact.status !== 'pending'),
  );
  protected readonly error = signal<string | null>(null);
  /** The contact whose review is being saved, to disable its buttons. */
  protected readonly saving = signal<number | null>(null);

  constructor() {
    this.reload();
  }

  protected async review(contact: TrustedContact, status: 'approved' | 'rejected') {
    this.saving.set(contact.id);
    this.error.set(null);
    try {
      await this.service.review(contact.id, status);
      await this.reload();
    } catch {
      this.error.set(`Could not save the decision on ${contact.email}. Try again.`);
    } finally {
      this.saving.set(null);
    }
  }

  private async reload(): Promise<void> {
    try {
      this.contacts.set(await this.service.list());
    } catch {
      this.error.set('Could not load the contact requests. Try again.');
    }
  }
}
