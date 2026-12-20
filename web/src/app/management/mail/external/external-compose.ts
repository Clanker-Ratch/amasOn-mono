import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import {
  attachmentsProblem,
  MailService,
  MAX_BODY_LENGTH,
  MAX_SUBJECT_LENGTH,
  RecipientNotCollaboratorError,
} from '../mail.service';
import { errorMessage } from '../../../api/api-error';
import { AttachmentPicker } from '../attachments/attachment-picker';

/** An outside address: internal ones go through the internal compose page. */
const EXTERNAL_ADDRESS = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const INTERNAL_DOMAIN = '@amason.com';

/**
 * Writes outside the company (WEB-03). External mail only goes to accounts
 * registered as collaborators (COM-02). The API has no directory of them for
 * every employee, so addresses are typed and the API refuses (409) any that
 * is not a collaborator.
 */
@Component({
  selector: 'app-external-compose',
  imports: [ReactiveFormsModule, RouterLink, AttachmentPicker],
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

  protected readonly selected = signal<string[]>([]);
  protected readonly search = signal('');
  /** A typed outside address that is not picked yet. */
  protected readonly typed = computed(() => {
    const text = this.search().trim().toLowerCase();
    return EXTERNAL_ADDRESS.test(text) &&
      !text.endsWith(INTERNAL_DOMAIN) &&
      !this.selected().includes(text)
      ? text
      : null;
  });
  protected readonly isInternal = computed(() =>
    this.search().trim().toLowerCase().endsWith(INTERNAL_DOMAIN),
  );
  protected readonly refused = signal<readonly string[]>([]);
  protected readonly files = signal<File[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  protected add(address: string): void {
    this.selected.update((selected) => [...selected, address]);
    this.search.set('');
  }

  protected remove(address: string): void {
    this.selected.update((selected) => selected.filter((other) => other !== address));
  }

  protected async submit(): Promise<void> {
    const { subject, body } = this.form.getRawValue();
    this.refused.set([]);
    if (this.selected().length === 0) {
      this.error.set($localize`Add at least one collaborator.`);
      return;
    }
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
      await this.mail.sendExternal({
        to: this.selected(),
        subject: subject.trim(),
        body,
        attachments: this.files(),
      });
      await this.router.navigate(['/app/mail'], { queryParams: { sent: 1 } });
    } catch (error) {
      if (error instanceof RecipientNotCollaboratorError) {
        this.refused.set(error.recipients);
      } else {
        this.error.set(errorMessage(error, $localize`Could not send the email. Try again.`));
      }
    } finally {
      this.busy.set(false);
    }
  }
}
