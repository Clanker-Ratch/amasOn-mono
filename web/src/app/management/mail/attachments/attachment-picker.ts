import { Component, computed, model } from '@angular/core';
import { formatSize } from '../../documents/documents.service';
import {
  ATTACHMENT_EXTENSIONS,
  attachmentsProblem,
  MAX_ATTACHMENT_BYTES,
  MAX_ATTACHMENTS,
  MAX_ATTACHMENTS_TOTAL_BYTES,
} from '../mail.service';

/** Picks the files of a new message and says when they break the API's limits (COM-10). */
@Component({
  selector: 'app-attachment-picker',
  templateUrl: './attachment-picker.html',
  styleUrl: '../mail.css',
})
export class AttachmentPicker {
  protected readonly aria = {
    remove: (name: string) => $localize`Remove ${name}`,
  };

  readonly files = model<File[]>([]);

  /** Shown before sending, so the form can refuse to send. */
  readonly problem = computed(() => attachmentsProblem(this.files()));

  protected readonly accept = ATTACHMENT_EXTENSIONS.map((extension) => `.${extension}`).join(',');
  protected readonly limits = $localize`Up to ${MAX_ATTACHMENTS} files of ${formatSize(MAX_ATTACHMENT_BYTES)} each, ${formatSize(MAX_ATTACHMENTS_TOTAL_BYTES)} in total.`;
  protected readonly formatSize = formatSize;

  protected onPick(input: HTMLInputElement): void {
    const picked = Array.from(input.files ?? []);
    this.files.update((files) => [...files, ...picked]);
    // Lets the same file be picked again after it was removed.
    input.value = '';
  }

  protected remove(index: number): void {
    this.files.update((files) => files.filter((_, other) => other !== index));
  }
}
