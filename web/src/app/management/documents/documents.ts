import { NgTemplateOutlet } from '@angular/common';
import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Router } from '@angular/router';
import {
  DocumentNotFoundError,
  DocumentSummary,
  DocumentsService,
  Folder,
  NoPermissionError,
  folderTree,
  formatSize,
} from './documents.service';
import { formatSentAt } from '../mail/mail.service';
import { ApiError, errorMessage } from '../../api/api-error';

/**
 * The document manager (WEB-04): the folder tree on the left, the documents of
 * the open folder on the right. Upload, by dragging files or picking them, and
 * delete only appear in folders the user can edit; the API checks it again.
 */
@Component({
  selector: 'app-documents',
  imports: [NgTemplateOutlet],
  templateUrl: './documents.html',
  styleUrl: './documents.css',
})
export class Documents {
  private readonly service = inject(DocumentsService);
  private readonly router = inject(Router);

  /** The open folder, from the `folder` query parameter, so it survives a reload. */
  readonly folder = input<string | undefined>();

  protected readonly folders = signal<Folder[] | null>(null);
  protected readonly tree = computed(() => folderTree(this.folders() ?? []));
  protected readonly current = computed(
    () => this.folders()?.find((folder) => String(folder.id) === this.folder()) ?? null,
  );
  protected readonly documents = signal<DocumentSummary[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly uploading = signal(false);
  protected readonly dragging = signal(false);
  /** The document whose row asks to confirm the delete, if any. */
  protected readonly confirming = signal<number | null>(null);
  protected readonly deleting = signal(false);
  protected readonly formatSize = formatSize;
  protected readonly formatDate = formatSentAt;

  private readonly confirmButton = viewChild<ElementRef<HTMLButtonElement>>('confirmDelete');

  constructor() {
    // The Delete button the user pressed is replaced by the question, so keyboard
    // focus moves to its answer instead of getting lost.
    effect(() => this.confirmButton()?.nativeElement.focus());
    this.service.folders().then(
      (folders) => this.folders.set(folders),
      (error) => this.error.set(errorMessage(error, 'Could not load the folders. Try again.')),
    );
    effect(() => {
      const folder = this.current();
      this.documents.set(null);
      this.notice.set(null);
      this.confirming.set(null);
      if (folder) void this.loadDocuments(folder.id);
    });
  }

  protected open(folder: Folder): void {
    void this.router.navigate([], { queryParams: { folder: folder.id } });
  }

  protected onDragOver(event: DragEvent): void {
    // Without preventDefault the browser opens the file instead of dropping it.
    event.preventDefault();
    this.dragging.set(true);
  }

  protected onDrop(event: DragEvent): void {
    event.preventDefault();
    this.dragging.set(false);
    void this.upload(Array.from(event.dataTransfer?.files ?? []));
  }

  protected onPick(input: HTMLInputElement): void {
    void this.upload(Array.from(input.files ?? []));
    input.value = '';
  }

  protected async download(document: DocumentSummary): Promise<void> {
    this.error.set(null);
    try {
      const blob = await this.service.download(document.id);
      const url = URL.createObjectURL(blob);
      const link = Object.assign(window.document.createElement('a'), {
        href: url,
        download: document.name,
      });
      link.click();
      URL.revokeObjectURL(url);
    } catch (error) {
      this.error.set(errorMessage(error, `Could not download ${document.name}. Try again.`));
    }
  }

  /** Sent only after the user confirmed in the document's row. */
  protected async delete(document: DocumentSummary): Promise<void> {
    const folder = this.current();
    if (!folder) return;
    this.deleting.set(true);
    this.error.set(null);
    this.notice.set(null);
    try {
      await this.service.delete(document.id);
      this.notice.set(`${document.name} deleted.`);
    } catch (error) {
      this.error.set(deleteError(error, document.name));
    }
    this.deleting.set(false);
    this.confirming.set(null);
    // Also after a failure: a 404 means the list on screen is out of date.
    await this.loadDocuments(folder.id);
  }

  private async upload(files: File[]): Promise<void> {
    const folder = this.current();
    if (!folder?.can_edit || files.length === 0) return;
    this.uploading.set(true);
    this.error.set(null);
    this.notice.set(null);
    const failed: string[] = [];
    for (const file of files) {
      try {
        await this.service.upload(folder.id, file);
      } catch (error) {
        failed.push(error instanceof ApiError ? `${file.name} (${error.message})` : file.name);
      }
    }
    this.uploading.set(false);
    if (failed.length) this.error.set(`Could not upload ${failed.join(', ')}. Try again.`);
    const uploaded = files.length - failed.length;
    if (uploaded) this.notice.set(`${uploaded} ${uploaded === 1 ? 'file' : 'files'} uploaded.`);
    await this.loadDocuments(folder.id);
  }

  private async loadDocuments(folderId: number): Promise<void> {
    try {
      this.documents.set(await this.service.documents(folderId));
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not load the documents. Try again.'));
    }
  }
}

function deleteError(error: unknown, name: string): string {
  if (error instanceof NoPermissionError) return 'You cannot delete documents in this folder.';
  if (error instanceof DocumentNotFoundError) return `${name} no longer exists.`;
  return errorMessage(error, `Could not delete ${name}. Try again.`);
}
