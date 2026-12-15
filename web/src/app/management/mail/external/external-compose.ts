import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import {
  MailService,
  MAX_BODY_LENGTH,
  MAX_SUBJECT_LENGTH,
  RecipientNotApprovedError,
} from '../mail.service';
import { TrustedContact, TrustedContactsService } from '../trusted-contacts.service';
import { errorMessage } from '../../../api/api-error';

/**
 * Writes to customers and suppliers outside the company (WEB-03). Only
 * approved trusted contacts can be picked; an address that is not one gets a
 * warning instead of a checkbox.
 */
@Component({
  selector: 'app-external-compose',
  imports: [ReactiveFormsModule, RouterLink],
  templateUrl: './external-compose.html',
  styleUrl: '../mail.css',
})
export class ExternalCompose {
  private readonly mail = inject(MailService);
  private readonly router = inject(Router);

  protected readonly maxSubject = MAX_SUBJECT_LENGTH;
  protected readonly form = inject(NonNullableFormBuilder).group({
    subject: ['', [Validators.required, Validators.maxLength(MAX_SUBJECT_LENGTH)]],
    body: ['', [Validators.required, Validators.maxLength(MAX_BODY_LENGTH)]],
  });

  protected readonly contacts = signal<TrustedContact[] | null>(null);
  protected readonly approved = computed(() =>
    (this.contacts() ?? []).filter((contact) => contact.status === 'approved'),
  );
  protected readonly selected = signal<string[]>([]);
  protected readonly search = signal('');
  protected readonly matches = computed(() => {
    const text = this.search().trim().toLowerCase();
    return this.approved().filter((contact) =>
      [contact.email, contact.name, contact.company.name].some((value) =>
        value.toLowerCase().includes(text),
      ),
    );
  });
  /**
   * An address typed in the search box that is a known contact but not an
   * approved one, or not a contact at all: the user is told why they cannot
   * write to it.
   */
  protected readonly notApproved = computed(() => {
    const text = this.search().trim().toLowerCase();
    if (!text.includes('@')) return null;
    if (this.approved().some((contact) => contact.email === text)) return null;
    const known = (this.contacts() ?? []).find((contact) => contact.email === text);
    return { email: text, status: known?.status ?? null };
  });
  protected readonly refused = signal<readonly string[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  constructor() {
    inject(TrustedContactsService)
      .list()
      .then(
        (contacts) => this.contacts.set(contacts),
        () => this.error.set('Could not load the trusted contacts. Try again.'),
      );
  }

  protected toggle(address: string): void {
    this.selected.update((selected) =>
      selected.includes(address)
        ? selected.filter((other) => other !== address)
        : [...selected, address],
    );
  }

  protected async submit(): Promise<void> {
    const { subject, body } = this.form.getRawValue();
    this.refused.set([]);
    if (this.selected().length === 0) {
      this.error.set('Pick at least one approved contact.');
      return;
    }
    if (this.form.invalid || !subject.trim() || !body.trim()) {
      this.form.markAllAsTouched();
      this.error.set(`Write a subject (up to ${MAX_SUBJECT_LENGTH} characters) and a message.`);
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.mail.sendExternal({ to: this.selected(), subject: subject.trim(), body });
      await this.router.navigate(['/app/mail'], { queryParams: { sent: 1 } });
    } catch (error) {
      // A contact can be rejected between loading the page and sending.
      if (error instanceof RecipientNotApprovedError) {
        this.refused.set(error.recipients);
      } else {
        this.error.set(errorMessage(error, 'Could not send the email. Try again.'));
      }
    } finally {
      this.busy.set(false);
    }
  }
}
