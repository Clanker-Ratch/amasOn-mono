import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { MailService, MAX_BODY_LENGTH, MAX_SUBJECT_LENGTH } from '../mail.service';

@Component({
  selector: 'app-compose',
  imports: [ReactiveFormsModule, RouterLink],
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
    return (this.colleagues() ?? []).filter((address) => address.includes(text));
  });
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  constructor() {
    this.mail.colleagues().then(
      (colleagues) => this.colleagues.set(colleagues),
      () => this.error.set('Could not load your colleagues. Try again.'),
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
    if (this.selected().length === 0) {
      this.error.set('Pick at least one colleague.');
      return;
    }
    // Spaces alone are not a subject or a message, as the API checks.
    if (this.form.invalid || !subject.trim() || !body.trim()) {
      this.form.markAllAsTouched();
      this.error.set(`Write a subject (up to ${MAX_SUBJECT_LENGTH} characters) and a message.`);
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.mail.send({ to: this.selected(), subject: subject.trim(), body });
      await this.router.navigate(['/app/mail'], { queryParams: { sent: 1 } });
    } catch {
      this.error.set('Could not send the message. Try again.');
    } finally {
      this.busy.set(false);
    }
  }
}
