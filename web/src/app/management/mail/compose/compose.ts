import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import {
  attachmentsProblem,
  MailService,
  MAX_BODY_LENGTH,
  MAX_SUBJECT_LENGTH,
} from '../mail.service';
import { errorMessage } from '../../../api/api-error';
import { AttachmentPicker } from '../attachments/attachment-picker';

/** Internal addresses only: external mail has its own page. */
const INTERNAL_ADDRESS = /^[^\s@]+@amason\.com$/;

@Component({
  selector: 'app-compose',
  imports: [ReactiveFormsModule, RouterLink, AttachmentPicker],
  templateUrl: './compose.html',
  styleUrl: '../mail.css',
})
export class Compose {
  private readonly mail = inject(MailService);
  private readonly router = inject(Router);

  protected readonly maxSubject = MAX_SUBJECT_LENGTH;
  protected readonly form = inject(NonNullableFormBuilder).group({
    subject: ['', [Validators.required, Validators.maxLength(MAX_SUBJECT_LENGTH)]],
    body: ['', [Validators.required, Validators.maxLength(MAX_BODY_LENGTH)]],
  });

  protected readonly colleagues = signal<string[] | null>(null);
  protected readonly selected = signal<string[]>([]);
  protected readonly search = signal('');
  protected readonly matches = computed(() => {
    const text = this.search().trim().toLowerCase();
    // Typed addresses stay in the list, so they can be unticked like the rest.
    const colleagues = this.colleagues() ?? [];
    const typed = this.selected().filter((address) => !colleagues.includes(address));
    return [...colleagues, ...typed].filter((address) => address.includes(text));
  });
  /**
   * A typed internal address that is not in the list yet. The API has no
   * directory of colleagues, so they can be written by hand; the API rejects
   * an address that does not exist.
   */
  protected readonly typed = computed(() => {
    const text = this.search().trim().toLowerCase();
    const known = [...(this.colleagues() ?? []), ...this.selected()];
    return INTERNAL_ADDRESS.test(text) && !known.includes(text) ? text : null;
  });
  protected readonly files = signal<File[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  constructor() {
    this.mail.colleagues().then(
      (colleagues) => this.colleagues.set(colleagues),
      (error) =>
        this.error.set(errorMessage(error, $localize`Could not load your colleagues. Try again.`)),
    );
  }

  protected add(address: string): void {
    this.selected.update((selected) => [...selected, address]);
    this.search.set('');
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
    if (this.selected().length === 0) {
      this.error.set($localize`Pick at least one colleague.`);
      return;
    }
    // Spaces alone are not a subject or a message, as the API checks.
    if (this.form.invalid || !subject.trim() || !body.trim()) {
      this.form.markAllAsTouched();
      this.error.set(
        $localize`Write a subject (up to ${MAX_SUBJECT_LENGTH} characters) and a message.`,
      );
      return;
    }
    // The picker already shows why; sending would only get the API's refusal.
    if (attachmentsProblem(this.files())) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.mail.send({
        to: this.selected(),
        subject: subject.trim(),
        body,
        attachments: this.files(),
      });
      await this.router.navigate(['/app/mail'], { queryParams: { sent: 1 } });
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not send the message. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
