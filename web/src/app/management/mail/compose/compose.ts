import { Component, OnInit, computed, inject, input, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import {
  attachmentsProblem,
  Colleague,
  MailService,
  MAX_BODY_LENGTH,
  MAX_SUBJECT_LENGTH,
  searchWords,
} from '../mail.service';
import { errorMessage } from '../../../api/api-error';
import { AttachmentPicker } from '../attachments/attachment-picker';
import { replyDraft } from '../reply';

interface Recipient {
  /** Missing for an address typed by hand. */
  readonly name?: string;
  readonly email: string;
}

/** Internal addresses only: external mail has its own page. */
const INTERNAL_ADDRESS = /^[^\s@]+@amason\.com$/;

@Component({
  selector: 'app-compose',
  imports: [ReactiveFormsModule, RouterLink, AttachmentPicker],
  templateUrl: './compose.html',
  styleUrl: '../mail.css',
})
export class Compose implements OnInit {
  private readonly mail = inject(MailService);
  private readonly router = inject(Router);

  /** The message being answered, from the `reply` query parameter. */
  readonly reply = input<string | undefined>();

  protected readonly maxSubject = MAX_SUBJECT_LENGTH;
  protected readonly form = inject(NonNullableFormBuilder).group({
    subject: ['', [Validators.required, Validators.maxLength(MAX_SUBJECT_LENGTH)]],
    body: ['', [Validators.required, Validators.maxLength(MAX_BODY_LENGTH)]],
  });

  private readonly found = signal<Colleague[]>([]);
  /** A colleague picked from the suggestions, or an address typed by hand. */
  protected readonly selected = signal<Recipient[]>([]);
  protected readonly search = signal('');
  /** Colleagues matching the search by name, without those already picked. */
  protected readonly suggestions = computed(() => {
    const picked = this.selected().map((recipient) => recipient.email);
    return this.found().filter((colleague) => !picked.includes(colleague.email));
  });
  protected readonly searching = signal(false);
  /**
   * A typed internal address that is not picked yet. Anyone can be written to
   * by address; the API rejects an address that does not exist.
   */
  protected readonly typed = computed(() => {
    const text = this.search().trim().toLowerCase();
    const picked = this.selected().some((recipient) => recipient.email === text);
    return INTERNAL_ADDRESS.test(text) && !picked ? text : null;
  });
  /** Counts searches, so the answer to an older one never replaces a newer one. */
  private searches = 0;
  protected readonly files = signal<File[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  async ngOnInit(): Promise<void> {
    const id = this.reply();
    if (!id) return;
    try {
      const draft = replyDraft(await this.mail.message(Number(id)));
      this.selected.set(draft.to.map((email) => ({ email })));
      this.form.patchValue({ subject: draft.subject, body: draft.body });
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not open the message to reply to it.`));
    }
  }

  protected find(text: string): void {
    this.search.set(text);
    const search = ++this.searches;
    if (searchWords(text).length === 0) {
      this.found.set([]);
      this.searching.set(false);
      return;
    }
    this.searching.set(true);
    this.mail.findColleagues(text).then(
      (colleagues) => {
        if (search !== this.searches) return;
        this.found.set(colleagues);
        this.searching.set(false);
      },
      (error) => {
        if (search !== this.searches) return;
        this.found.set([]);
        this.searching.set(false);
        this.error.set(
          errorMessage(error, $localize`Could not search your colleagues. Try again.`),
        );
      },
    );
  }

  /** Enter picks the first suggestion, or the typed address, instead of sending. */
  protected pickFirst(event: Event): void {
    event.preventDefault();
    const address = this.typed();
    const first = this.suggestions()[0];
    if (address) this.add({ email: address });
    else if (first) this.add(first);
  }

  protected add(recipient: Recipient): void {
    this.selected.update((selected) => [...selected, recipient]);
    this.find('');
  }

  protected remove(email: string): void {
    this.selected.update((selected) => selected.filter((recipient) => recipient.email !== email));
  }

  protected label({ name, email }: Recipient): string {
    return name ? `${name} (${email})` : email;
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
        to: this.selected().map((recipient) => recipient.email),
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
