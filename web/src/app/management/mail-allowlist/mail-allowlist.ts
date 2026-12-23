import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { AllowedEntry, MailAllowlistService } from './mail-allowlist.service';

/**
 * The administrator's mail allowlist (#552): the outside domains and
 * addresses employees may write to and receive mail from. Collaborators and
 * customers need no entry: their account already allows them.
 */
@Component({
  selector: 'app-mail-allowlist',
  templateUrl: './mail-allowlist.html',
  styleUrl: './mail-allowlist.css',
})
export class MailAllowlist {
  protected readonly aria = {
    remove: (entry: string) => $localize`Remove ${entry}`,
  };

  private readonly service = inject(MailAllowlistService);
  protected readonly entries = signal<AllowedEntry[] | null>(null);
  protected readonly draft = signal('');
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);

  constructor() {
    void this.load();
  }

  protected async load(): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      this.entries.set(await this.service.list());
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the allowlist. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected async add(): Promise<void> {
    const entry = this.draft().trim();
    if (!entry || this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    this.notice.set(null);
    try {
      const saved = await this.service.add(entry);
      // The server sorts the list; keep the same order without a reload.
      this.entries.update((entries) =>
        [...(entries ?? []), saved].sort((a, b) => a.entry.localeCompare(b.entry)),
      );
      this.draft.set('');
      this.notice.set($localize`${saved.entry} can now send and receive mail.`);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not add the entry. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected async remove(item: AllowedEntry): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    this.notice.set(null);
    try {
      await this.service.remove(item.entry);
      this.entries.update((entries) => (entries ?? []).filter((e) => e.entry !== item.entry));
      this.notice.set($localize`${item.entry} was removed from the allowlist.`);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not remove the entry. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
