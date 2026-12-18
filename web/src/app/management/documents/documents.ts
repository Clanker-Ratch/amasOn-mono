import { NgTemplateOutlet } from '@angular/common';
import {
  Component,
  ElementRef,
  HostListener,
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
  FolderNode,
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
 * The document manager (WEB-04), laid out like a desktop file manager: a
 * collapsible folder tree on the left and, on the right, the path of the open
 * folder, one toolbar with its actions, and its subfolders and documents in
 * one list. Each document has one main action (download, also by clicking its
 * name) and the rest in a "More" menu; every form opens in a dialog.
 * Upload, by dropping files on the folder or picking them, and delete only
 * appear in folders the user can edit; the API checks it again. With
 * `folders.manage` the user creates and deletes folders, anyone who can edit
 * moves files and folders, and the administrator and heads of department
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
  /** From the top-level folder down to the open one, for the breadcrumb. */
  protected readonly path = computed(() => {
    const byId = new Map((this.folders() ?? []).map((folder) => [folder.id, folder]));
    const path: Folder[] = [];
    for (
      let folder: Folder | undefined = this.current() ?? undefined;
      folder;
      folder = byId.get(folder.parent_id ?? -1)
    ) {
      path.unshift(folder);
    }
    return path;
  });
  /** The folders listed above the documents: the open folder's, or the top-level ones. */
  protected readonly subfolders = computed(() => {
    const current = this.currentId();
    return current === null ? this.tree() : (findNode(this.tree(), current)?.children ?? []);
  });
  /** Folders open in the tree; the path to the open folder is always added. */
  protected readonly expanded = signal<ReadonlySet<number>>(new Set());
  /** The open "More" menu: `folder` or the id of a document. */
  protected readonly menu = signal<'folder' | number | null>(null);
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
  private readonly dialog = viewChild<ElementRef<HTMLElement>>('dialog');
  private readonly menuList = viewChild<ElementRef<HTMLElement>>('menuList');

  constructor() {
    // A dialog takes the keyboard focus to its first field, or to the answer of
    // a delete question, so it is not left on the page behind it.
    effect(() => {
      const confirm = this.confirmButton()?.nativeElement;
      const first = this.dialog()?.nativeElement.querySelector<HTMLElement>(
        'input, select, button:not(.close)',
      );
      (confirm ?? first)?.focus();
    });
    effect(() => this.menuList()?.nativeElement.querySelector<HTMLElement>('button')?.focus());
    effect(() => {
      const ancestors = this.path().map((folder) => folder.id);
      untracked(() => this.expanded.update((open) => new Set([...open, ...ancestors])));
    });
    void this.loadFolders();
    effect(() => {
      // Only a change of folder reloads: reloading the folder list after a
      // create or move must not wipe the documents or the notice.
      const folderId = this.currentId();
      this.documents.set(null);
      this.confirming.set(null);
      this.movingDocument.set(null);
      this.menu.set(null);
      if (untracked(this.panel) !== 'new-top-folder') this.panel.set(null);
      if (folderId !== null) void this.loadDocuments(folderId);
    });
  }

  /** Opens a folder, or the list of top-level folders with null. */
  protected open(folder: Folder | null): void {
    this.notice.set(null);
    void this.router.navigate([], { queryParams: { folder: folder?.id } });
  }

  protected toggle(node: FolderNode): void {
    this.expanded.update((open) => {
      const next = new Set(open);
      if (!next.delete(node.id)) next.add(node.id);
      return next;
    });
  }

  protected toggleMenu(event: Event, menu: 'folder' | number): void {
    // The click would reach the document listener below and close it again.
    event.stopPropagation();
    this.menu.update((open) => (open === menu ? null : menu));
  }

  @HostListener('document:click')
  protected closeMenu(): void {
    this.menu.set(null);
  }

  @HostListener('document:keydown.escape')
  protected closeAll(): void {
    this.menu.set(null);
    if (this.working() || this.deleting()) return;
    this.closeDialog();
  }

  protected closeDialog(): void {
    this.panel.set(null);
    this.confirming.set(null);
    this.movingDocument.set(null);
  }

  protected onDragOver(event: DragEvent): void {
    // Without preventDefault the browser opens the file instead of dropping it.
    event.preventDefault();
    this.dragging.set(true);
  }

  /** Leaving for a child row is not leaving the folder. */
  protected onDragLeave(event: DragEvent): void {
    const area = event.currentTarget as HTMLElement;
    if (!area.contains(event.relatedTarget as Node | null)) this.dragging.set(false);
  }

  protected kind(document: DocumentSummary): FileKind {
    return fileKind(document);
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

function findNode(nodes: readonly FolderNode[], id: number): FolderNode | null {
  for (const node of nodes) {
    if (node.id === id) return node;
    const found = findNode(node.children, id);
    if (found) return found;
  }
  return null;
}

/** The label and colour of a document's icon, by its type or else its extension. */
export interface FileKind {
  readonly label: string;
  readonly kind: 'pdf' | 'sheet' | 'text' | 'image' | 'slides' | 'archive' | 'other';
}

export function fileKind(document: Pick<DocumentSummary, 'name' | 'mime_type'>): FileKind {
  const extension = document.name.includes('.')
    ? document.name.split('.').pop()!.toLowerCase()
    : '';
  const mime = document.mime_type.toLowerCase();
  if (mime === 'application/pdf' || extension === 'pdf') return { label: 'PDF', kind: 'pdf' };
  if (mime.startsWith('image/')) return { label: 'IMG', kind: 'image' };
  if (/sheet|excel|csv/.test(mime) || ['xls', 'xlsx', 'csv', 'ods'].includes(extension)) {
    return { label: extension === 'csv' ? 'CSV' : 'XLS', kind: 'sheet' };
  }
  if (/presentation|powerpoint/.test(mime) || ['ppt', 'pptx', 'odp'].includes(extension)) {
    return { label: 'PPT', kind: 'slides' };
  }
  if (
    /word|opendocument\.text|rtf/.test(mime) ||
    ['doc', 'docx', 'odt', 'rtf'].includes(extension)
  ) {
    return { label: 'DOC', kind: 'text' };
  }
  if (/zip|compressed|tar|rar|7z/.test(mime) || ['zip', 'rar', '7z', 'gz'].includes(extension)) {
    return { label: 'ZIP', kind: 'archive' };
  }
  if (mime.startsWith('text/') || extension === 'txt') return { label: 'TXT', kind: 'other' };
  return { label: (extension || 'file').slice(0, 4).toUpperCase(), kind: 'other' };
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
