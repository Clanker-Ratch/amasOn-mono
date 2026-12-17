import { NgTemplateOutlet } from '@angular/common';
import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { Router } from '@angular/router';
import {
  DocumentGrant,
  DocumentNotFoundError,
  DocumentSummary,
  DocumentsService,
  Folder,
  FolderAccess,
  FolderNotEmptyError,
  NoPermissionError,
  Role,
  folderTree,
  formatSize,
  moveTargets,
} from './documents.service';
import { AuthService } from '../../auth/auth.service';
import { formatSentAt } from '../mail/mail.service';
import { ApiError, errorMessage } from '../../api/api-error';

/**
 * The document manager (WEB-04): the folder tree on the left, the documents of
 * the open folder on the right. Upload, by dragging files or picking them, and
 * delete only appear in folders the user can edit; the API checks it again.
 * With `folders.manage` the user creates and deletes folders, anyone who can
 * edit moves files and folders, and the administrator and heads of department
 * grant access to folders and to single documents (DOC-08).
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
  private readonly auth = inject(AuthService);

  /** The open folder, from the `folder` query parameter, so it survives a reload. */
  readonly folder = input<string | undefined>();

  protected readonly folders = signal<Folder[] | null>(null);
  protected readonly tree = computed(() => folderTree(this.folders() ?? []));
  protected readonly current = computed(
    () => this.folders()?.find((folder) => String(folder.id) === this.folder()) ?? null,
  );
  private readonly currentId = computed(() => this.current()?.id ?? null);
  protected readonly documents = signal<DocumentSummary[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly uploading = signal(false);
  protected readonly dragging = signal(false);
  /** The document whose row asks to confirm the delete, if any. */
  protected readonly confirming = signal<number | null>(null);
  protected readonly deleting = signal(false);
  /** The folder action open above the folders, if any. */
  protected readonly panel = signal<FolderPanel | null>(null);
  /** Parent of the folder being created; null for a top-level one. */
  protected readonly newFolderParent = signal<number | null>(null);
  protected readonly roles = signal<Role[] | null>(null);
  protected readonly working = signal(false);
  /** The document whose row shows where to move it, if any. */
  protected readonly movingDocument = signal<number | null>(null);
  /** The document whose own permissions are open in the panel, if any. */
  protected readonly grantsDocument = signal<DocumentSummary | null>(null);
  /** The unsaved list of that document's grants; null while it loads. */
  protected readonly documentGrants = signal<DocumentGrant[] | null>(null);
  /** Roles not in the list yet, the ones that can still be added. */
  protected readonly rolesToAdd = computed(() => {
    const listed = new Set((this.documentGrants() ?? []).map((grant) => grant.role_id));
    return (this.roles() ?? []).filter((role) => !listed.has(role.id));
  });
  protected readonly canManageFolders = computed(() => this.auth.hasPermission('folders.manage'));
  protected readonly isAdmin = computed(() => this.auth.user()?.type === 'admin');
  /** The API lets the administrator and heads of department grant folder access. */
  protected readonly canGrant = computed(() => {
    const user = this.auth.user();
    return !!user && (user.type === 'admin' || user.is_department_head);
  });
  protected readonly folderTargets = computed(() => {
    const folder = this.current();
    return folder ? moveTargets(this.folders() ?? [], folder) : [];
  });
  protected readonly documentTargets = computed(() =>
    (this.folders() ?? [])
      .filter((folder) => folder.can_edit && folder.id !== this.current()?.id)
      .sort((a, b) => a.name.localeCompare(b.name)),
  );
  protected readonly formatSize = formatSize;
  protected readonly formatDate = formatSentAt;

  private readonly confirmButton = viewChild<ElementRef<HTMLButtonElement>>('confirmDelete');

  constructor() {
    // The Delete button the user pressed is replaced by the question, so keyboard
    // focus moves to its answer instead of getting lost.
    effect(() => this.confirmButton()?.nativeElement.focus());
    void this.loadFolders();
    effect(() => {
      // Only a change of folder reloads: reloading the folder list after a
      // create or move must not wipe the documents or the notice.
      const folderId = this.currentId();
      this.documents.set(null);
      this.confirming.set(null);
      this.movingDocument.set(null);
      if (untracked(this.panel) !== 'new-top-folder') this.panel.set(null);
      if (folderId !== null) void this.loadDocuments(folderId);
    });
  }

  protected open(folder: Folder): void {
    this.notice.set(null);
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

  /** Opens a folder action, loading the roles the first time one needs them. */
  protected openPanel(panel: FolderPanel): void {
    this.error.set(null);
    this.notice.set(null);
    this.newFolderParent.set(panel === 'new-top-folder' ? null : (this.current()?.id ?? null));
    this.panel.set(panel);
    if (panel === 'new-top-folder' || panel === 'new-folder' || panel === 'permissions') {
      this.loadRoles();
    }
  }

  /** Opens the panel with the document's own permissions, which replace its folder's. */
  protected async openDocumentPermissions(document: DocumentSummary): Promise<void> {
    this.openPanel('document-permissions');
    this.grantsDocument.set(document);
    this.documentGrants.set(null);
    this.loadRoles();
    try {
      this.documentGrants.set(await this.service.documentPermissions(document.id));
    } catch (error) {
      this.panel.set(null);
      this.error.set(documentPermissionError(error, document.name));
    }
  }

  protected roleName(roleId: number): string {
    return this.roles()?.find((role) => role.id === roleId)?.name ?? `Role ${roleId}`;
  }

  protected addGrant(roleId: string, access: string): void {
    if (!roleId) return;
    this.documentGrants.update((grants) => [
      ...(grants ?? []),
      { role_id: Number(roleId), access_level: access as FolderAccess },
    ]);
  }

  protected changeGrant(roleId: number, access: string): void {
    this.documentGrants.update((grants) =>
      (grants ?? []).map((grant) =>
        grant.role_id === roleId ? { ...grant, access_level: access as FolderAccess } : grant,
      ),
    );
  }

  protected removeGrant(roleId: number): void {
    this.documentGrants.update((grants) =>
      (grants ?? []).filter((grant) => grant.role_id !== roleId),
    );
  }

  /** Saves the whole list; an empty one returns the document to its folder's grants. */
  protected async saveDocumentPermissions(grants: DocumentGrant[]): Promise<void> {
    const document = this.grantsDocument();
    if (!document) return;
    await this.run(async () => {
      await this.service.setDocumentPermissions(document.id, grants);
      return grants.length
        ? `Permissions of ${document.name} saved.`
        : `${document.name} now uses the permissions of its folder.`;
    }, `Could not save the permissions of ${document.name}. Try again.`);
  }

  private loadRoles(): void {
    if (this.roles() !== null) return;
    this.service.roles().then(
      (roles) => this.roles.set(roles),
      (error) =>
        this.error.set(
          error instanceof NoPermissionError
            ? 'Only the administrator and heads of department can pick a role.'
            : errorMessage(error, 'Could not load the roles. Try again.'),
        ),
    );
  }

  protected async createFolder(name: string, roleId: string): Promise<void> {
    if (!name.trim() || !roleId) {
      this.error.set('Write a name and pick the role that can edit the folder.');
      return;
    }
    await this.run(async () => {
      const folder = await this.service.createFolder(
        this.newFolderParent(),
        name.trim(),
        Number(roleId),
      );
      await this.loadFolders();
      this.open(folder);
      return `Folder ${folder.name} created.`;
    }, 'Could not create the folder. Try again.');
  }

  protected async deleteFolder(folder: Folder): Promise<void> {
    await this.run(async () => {
      await this.service.deleteFolder(folder.id);
      await this.loadFolders();
      void this.router.navigate([], {
        queryParams: { folder: folder.parent_id ?? undefined },
      });
      return `Folder ${folder.name} deleted.`;
    }, `Could not delete ${folder.name}. Try again.`);
  }

  protected async moveFolder(folder: Folder, targetId: string): Promise<void> {
    if (!targetId) return;
    await this.run(async () => {
      await this.service.moveFolder(folder.id, Number(targetId));
      await this.loadFolders();
      return `Folder ${folder.name} moved.`;
    }, `Could not move ${folder.name}. Try again.`);
  }

  protected async moveDocument(document: DocumentSummary, targetId: string): Promise<void> {
    const folder = this.current();
    if (!folder || !targetId) return;
    const target = this.folders()?.find((candidate) => candidate.id === Number(targetId));
    await this.run(async () => {
      await this.service.moveDocument(document.id, Number(targetId));
      return `${document.name} moved to ${target?.name ?? 'the folder'}.`;
    }, `Could not move ${document.name}. Try again.`);
    this.movingDocument.set(null);
    await this.loadDocuments(folder.id);
  }

  protected async savePermission(folder: Folder, roleId: string, access: string): Promise<void> {
    if (!roleId) {
      this.error.set('Pick a role.');
      return;
    }
    const role = this.roles()?.find((candidate) => candidate.id === Number(roleId));
    await this.run(async () => {
      await this.service.setPermission(folder.id, Number(roleId), access as FolderAccess);
      return `${role?.name ?? 'The role'} can now ${access} ${folder.name}.`;
    }, 'Could not save the permission. Try again.');
  }

  /** Runs a folder action, closes its panel on success and shows the outcome. */
  private async run(action: () => Promise<string>, fallback: string): Promise<void> {
    this.working.set(true);
    this.error.set(null);
    this.notice.set(null);
    try {
      const notice = await action();
      this.panel.set(null);
      this.notice.set(notice);
    } catch (error) {
      this.error.set(folderError(error, fallback));
    } finally {
      this.working.set(false);
    }
  }

  private async loadFolders(): Promise<void> {
    try {
      this.folders.set(await this.service.folders());
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not load the folders. Try again.'));
    }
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

type FolderPanel =
  | 'new-top-folder'
  | 'new-folder'
  | 'delete-folder'
  | 'move-folder'
  | 'permissions'
  | 'document-permissions';

function documentPermissionError(error: unknown, name: string): string {
  if (error instanceof NoPermissionError) {
    return `Only the administrator and the head of its department can change who sees ${name}.`;
  }
  if (error instanceof DocumentNotFoundError) return `${name} no longer exists.`;
  return errorMessage(error, `Could not load the permissions of ${name}. Try again.`);
}

function folderError(error: unknown, fallback: string): string {
  if (error instanceof NoPermissionError) return 'You do not have permission to do that here.';
  if (error instanceof DocumentNotFoundError) return error.message;
  if (error instanceof FolderNotEmptyError) return error.message;
  return errorMessage(error, fallback);
}

function deleteError(error: unknown, name: string): string {
  if (error instanceof NoPermissionError) return 'You cannot delete documents in this folder.';
  if (error instanceof DocumentNotFoundError) return `${name} no longer exists.`;
  return errorMessage(error, `Could not delete ${name}. Try again.`);
}
