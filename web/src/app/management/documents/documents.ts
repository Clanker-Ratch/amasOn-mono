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
  AccessGrant,
  Department,
  DocumentNotFoundError,
  DocumentSummary,
  DocumentsService,
  Folder,
  FolderAccess,
  FolderNode,
  GrantTarget,
  NoPermissionError,
  Person,
  TRASH_DAYS,
  Trash,
  folderTree,
  formatSize,
  moveTargets,
} from './documents.service';
import { AuthService } from '../../auth/auth.service';
import { formatSentAt } from '../mail/mail.service';
import { errorMessage } from '../../api/api-error';

/**
 * The document manager (WEB-04), laid out like Google Drive (#427): on the
 * left, My drive with its folders, Shared with me, the shared drives of
 * departments and the company, and the trash; on the right, the path of the
 * open folder, one toolbar with its actions, and its subfolders and documents
 * in one list. Each document has one main action (download, also by clicking
 * its name) and the rest in a "More" menu; every form opens in a dialog.
 * Upload, new folder, move and delete only appear where the user can edit;
 * the API checks it again. Deleting moves to the trash, with an undo. In a
 * private drive whoever can edit shares; in a shared drive, the
 * administrator and heads of department (DOC-08).
 */
@Component({
  selector: 'app-documents',
  imports: [NgTemplateOutlet],
  templateUrl: './documents.html',
  styleUrls: ['./documents.css', './documents-phone.css'],
})
export class Documents {
  protected readonly aria = {
    remove: (name: string) => $localize`Remove ${name}`,
    restore: (name: string) => $localize`Restore ${name}`,
    download: (name: string) => $localize`Download ${name}`,
    more: (name: string) => $localize`More actions for ${name}`,
    move: (name: string) => $localize`Move ${name}`,
    share: (name: string) => $localize`Share ${name}`,
    trash: (name: string) => $localize`Move ${name} to trash`,
    rename: (name: string) => $localize`Rename ${name}`,
  };

  private readonly service = inject(DocumentsService);
  private readonly router = inject(Router);
  private readonly auth = inject(AuthService);

  /** The open folder, from the `folder` query parameter, so it survives a reload. */
  readonly folder = input<string | undefined>();
  /** Without a folder: `shared`, `drives` or `trash`; My drive otherwise. */
  readonly view = input<string | undefined>();

  protected readonly folders = signal<Folder[] | null>(null);
  protected readonly tree = computed(() => folderTree(this.folders() ?? []));
  /** The root of the user's private drive. */
  protected readonly myDrive = computed(
    () => this.tree().find((node) => node.drive === 'mine' && node.parent_id === null) ?? null,
  );
  /** Top-level folders of the shared drives the user can open. */
  protected readonly sharedDrives = computed(() =>
    this.tree().filter((node) => node.drive === 'shared'),
  );
  /** Folders of other people's drives shared with the user, without their parent. */
  protected readonly sharedWithMe = computed(() =>
    this.tree().filter((node) => node.drive === 'other'),
  );
  protected readonly current = computed(() => {
    const id = this.folder();
    if (id !== undefined) {
      return this.folders()?.find((folder) => String(folder.id) === id) ?? null;
    }
    return this.view() ? null : this.myDrive();
  });
  /** Which part of the sidebar is open. */
  protected readonly section = computed<Section>(() => {
    const folder = this.current();
    if (folder) {
      return folder.drive === 'mine' ? 'mine' : folder.drive === 'shared' ? 'drives' : 'shared';
    }
    const view = this.view();
    return view === 'shared' || view === 'drives' || view === 'trash' ? view : 'mine';
  });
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
  /** The folders listed above the documents: the open folder's, or those of the section. */
  protected readonly subfolders = computed(() => {
    const current = this.currentId();
    if (current !== null) return findNode(this.tree(), current)?.children ?? [];
    switch (this.section()) {
      case 'shared':
        return this.sharedWithMe();
      case 'drives':
        return this.sharedDrives();
      default:
        return [];
    }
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
  /** What was just moved to the trash, to undo it from the notice. */
  protected readonly undo = signal<Trashed | null>(null);
  protected readonly trash = signal<Trash | null>(null);
  protected readonly trashDays = TRASH_DAYS;
  /** The folder action open in the dialog, if any. */
  protected readonly panel = signal<FolderPanel | null>(null);
  /** Parent of the folder being created; null for a shared drive. */
  protected readonly newFolderParent = signal<number | null>(null);
  protected readonly working = signal(false);
  /** The folder or document whose new name is being written, if any. */
  protected readonly renaming = signal<GrantTarget | null>(null);
  /** The document whose row shows where to move it, if any. */
  protected readonly movingDocument = signal<number | null>(null);
  /** The folder or document whose access is open in the dialog, if any. */
  protected readonly grantTarget = signal<GrantTarget | null>(null);
  /** The unsaved list of its grants; null while it loads. */
  protected readonly grantList = signal<AccessGrant[] | null>(null);
  /** What the dialog adds: one person, a department or everyone. */
  protected readonly addMode = signal<'user' | 'department' | 'company'>('user');
  protected readonly people = signal<Person[] | null>(null);
  protected readonly departmentOptions = signal<Department[] | null>(null);
  protected readonly hasCompany = computed(() =>
    (this.grantList() ?? []).some((grant) => grant.type === 'company'),
  );
  private searchTimer: ReturnType<typeof setTimeout> | undefined;
  protected readonly isAdmin = computed(() => this.auth.user()?.type === 'admin');
  /** In a shared drive, the API lets the administrator and heads of department share. */
  private readonly manager = computed(() => {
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
      .sort((a, b) => this.label(a).localeCompare(this.label(b))),
  );
  protected readonly formatSize = formatSize;
  protected readonly formatDate = formatSentAt;

  private readonly dialog = viewChild<ElementRef<HTMLElement>>('dialog');
  private readonly menuList = viewChild<ElementRef<HTMLElement>>('menuList');

  constructor() {
    // A dialog takes the keyboard focus to its first field, so it is not
    // left on the page behind it.
    effect(() => {
      this.dialog()
        ?.nativeElement.querySelector<HTMLElement>('input, select, button:not(.close)')
        ?.focus();
    });
    effect(() => this.menuList()?.nativeElement.querySelector<HTMLElement>('button')?.focus());
    effect(() => {
      const ancestors = this.path().map((folder) => folder.id);
      untracked(() => this.expanded.update((open) => new Set([...open, ...ancestors])));
    });
    void this.loadFolders();
    effect(() => {
      // Only a change of folder or section reloads: reloading the folder list
      // after a create or move must not wipe the documents or the notice.
      const folderId = this.currentId();
      const section = this.section();
      this.documents.set(null);
      this.movingDocument.set(null);
      this.renaming.set(null);
      this.menu.set(null);
      if (untracked(this.panel) !== 'new-drive') this.panel.set(null);
      untracked(() => this.load(folderId, section));
    });
  }

  /** Opens a folder, or My drive with null. */
  protected open(folder: Folder | null): void {
    this.notice.set(null);
    this.undo.set(null);
    void this.router.navigate([], { queryParams: { folder: folder?.id } });
  }

  /** Opens Shared with me, the list of shared drives or the trash. */
  protected openView(view: 'shared' | 'drives' | 'trash'): void {
    this.notice.set(null);
    this.undo.set(null);
    void this.router.navigate([], { queryParams: { view } });
  }

  /** The root of My drive is named after its owner's email in the database. */
  protected twistyLabel(folder: Folder): string {
    return this.expanded().has(folder.id)
      ? $localize`Collapse ${this.label(folder)}`
      : $localize`Expand ${this.label(folder)}`;
  }

  protected label(folder: Folder): string {
    return folder.drive === 'mine' && folder.parent_id === null ? $localize`My drive` : folder.name;
  }

  /** Who can change who opens a folder: see `manager`. */
  protected canShare(folder: Folder): boolean {
    return folder.drive === 'shared' ? this.manager() : folder.can_edit;
  }

  /** The root of a private drive cannot go to the trash. */
  protected canTrash(folder: Folder): boolean {
    return folder.can_edit && !(folder.drive !== 'shared' && folder.parent_id === null);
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
    if (this.working()) return;
    this.closeDialog();
  }

  protected closeDialog(): void {
    this.panel.set(null);
    this.renaming.set(null);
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
      this.error.set(
        errorMessage(error, $localize`Could not download ${document.name}. Try again.`),
      );
    }
  }

  /** Moves a document to the trash at once: the notice offers to undo it. */
  protected async delete(document: DocumentSummary): Promise<void> {
    this.menu.set(null);
    this.error.set(null);
    this.notice.set(null);
    this.undo.set(null);
    try {
      await this.service.delete(document.id);
      this.notice.set($localize`${document.name} moved to the trash.`);
      this.undo.set({ kind: 'document', id: document.id, name: document.name });
    } catch (error) {
      this.error.set(deleteError(error, document.name));
    }
    // Also after a failure: a 404 means the list on screen is out of date.
    this.load(this.currentId(), this.section());
  }

  /** Brings back what is in the trash, from the trash or from the undo of the notice. */
  protected async restore(item: Trashed): Promise<void> {
    this.error.set(null);
    this.notice.set(null);
    this.undo.set(null);
    try {
      await this.service.restore(item.kind, item.id);
      this.notice.set(`${item.name} restored.`);
    } catch (error) {
      this.error.set(
        error instanceof DocumentNotFoundError
          ? $localize`${item.name}:name: is no longer in the trash.`
          : errorMessage(error, $localize`Could not restore ${item.name}. Try again.`),
      );
    }
    await this.loadFolders();
    this.load(this.currentId(), this.section());
  }

  protected openPanel(panel: FolderPanel): void {
    this.menu.set(null);
    this.error.set(null);
    this.notice.set(null);
    this.newFolderParent.set(panel === 'new-drive' ? null : (this.current()?.id ?? null));
    this.panel.set(panel);
  }

  /** Opens the access dialog of the open folder or of one of its documents. */
  protected async openGrants(target: GrantTarget): Promise<void> {
    this.openPanel('grants');
    this.grantTarget.set(target);
    this.grantList.set(null);
    this.people.set(null);
    this.addMode.set('user');
    if (this.departmentOptions() === null) {
      this.service.departments().then(
        (departments) => this.departmentOptions.set(departments),
        () => this.departmentOptions.set([]),
      );
    }
    try {
      this.grantList.set(await this.service.grants(target));
    } catch (error) {
      this.panel.set(null);
      this.error.set(grantsError(error, target.name));
    }
  }

  /** Searches people a moment after the user stops typing. */
  protected searchPeople(text: string): void {
    clearTimeout(this.searchTimer);
    if (!text.trim()) {
      this.people.set(null);
      return;
    }
    this.searchTimer = setTimeout(async () => {
      try {
        this.people.set(await this.service.searchPeople(text.trim()));
      } catch (error) {
        this.error.set(errorMessage(error, $localize`Could not search people. Try again.`));
      }
    }, 250);
  }

  protected isListed(type: AccessGrant['type'], id: number | null): boolean {
    return (this.grantList() ?? []).some((grant) => grant.type === type && grant.id === id);
  }

  protected addPerson(person: Person): void {
    this.addListed({ type: 'user', id: person.id, name: person.name, email: person.email });
    this.people.set(null);
  }

  protected addDepartment(departmentId: string): void {
    const department = this.departmentOptions()?.find((item) => item.id === Number(departmentId));
    if (department)
      this.addListed({ type: 'department', id: department.id, name: department.name });
  }

  protected addCompany(): void {
    this.addListed({ type: 'company', id: null, name: null });
  }

  protected changeLevel(grant: AccessGrant, access: string): void {
    this.grantList.update((grants) =>
      (grants ?? []).map((item) =>
        item === grant ? { ...item, access_level: access as FolderAccess } : item,
      ),
    );
  }

  protected removeListed(grant: AccessGrant): void {
    this.grantList.update((grants) => (grants ?? []).filter((item) => item !== grant));
  }

  protected grantLabel(grant: AccessGrant): string {
    switch (grant.type) {
      case 'company':
        return $localize`Everyone in the company`;
      case 'department':
        return grant.name
          ? $localize`Everyone in ${grant.name}`
          : $localize`Everyone in a department`;
      case 'role':
        return $localize`Role: ${grant.name ?? grant.id}`;
      default:
        return grant.name ?? $localize`Person ${grant.id}`;
    }
  }

  /** Saves the whole list; an empty one returns a document to its folder's access. */
  protected async saveGrants(grants: readonly AccessGrant[]): Promise<void> {
    const target = this.grantTarget();
    if (!target) return;
    await this.run(
      async () => {
        await this.service.setGrants(target, grants);
        return grants.length || target.kind === 'folder'
          ? $localize`Access to ${target.name} saved.`
          : $localize`${target.name} now uses the access of its folder.`;
      },
      $localize`Could not save the access to ${target.name}. Try again.`,
    );
  }

  private addListed(grant: Omit<AccessGrant, 'access_level'>): void {
    if (this.isListed(grant.type, grant.id)) return;
    this.grantList.update((grants) => [...(grants ?? []), { ...grant, access_level: 'view' }]);
  }

  protected async createFolder(name: string): Promise<void> {
    if (!name.trim()) {
      this.error.set($localize`Write a name for the folder.`);
      return;
    }
    await this.run(
      async () => {
        const folder = await this.service.createFolder(this.newFolderParent(), name.trim());
        await this.loadFolders();
        this.open(folder);
        return $localize`Folder ${folder.name} created.`;
      },
      $localize`Could not create the folder. Try again.`,
    );
  }

  /** Moves the open folder to the trash and goes up to its parent. */
  protected async deleteFolder(folder: Folder): Promise<void> {
    await this.run(
      async () => {
        await this.service.deleteFolder(folder.id);
        await this.loadFolders();
        const parent = this.folders()?.find((candidate) => candidate.id === folder.parent_id);
        void this.router.navigate([], {
          queryParams: parent ? { folder: parent.id } : { view: 'drives' },
        });
        return $localize`${folder.name} moved to the trash.`;
      },
      $localize`Could not move ${folder.name} to the trash. Try again.`,
    );
    if (!this.error()) this.undo.set({ kind: 'folder', id: folder.id, name: folder.name });
  }

  protected openRename(target: GrantTarget): void {
    this.menu.set(null);
    this.error.set(null);
    this.notice.set(null);
    this.renaming.set(target);
  }

  protected async rename(target: GrantTarget, typed: string): Promise<void> {
    const name = typed.trim();
    // The limits of the API, to say why before asking it.
    if (!name || name === '.' || name === '..' || /[/\\]/.test(name)) {
      this.error.set($localize`Write a name without / or \\.`);
      return;
    }
    const folderId = this.currentId();
    await this.run(
      async () => {
        await this.service.rename(target.kind, target.id, name);
        if (target.kind === 'folder') await this.loadFolders();
        this.renaming.set(null);
        return $localize`${target.name} renamed to ${name}.`;
      },
      $localize`Could not rename ${target.name}. Try again.`,
    );
    if (target.kind === 'document' && folderId !== null) await this.loadDocuments(folderId);
  }

  protected async moveFolder(folder: Folder, targetId: string): Promise<void> {
    if (!targetId) return;
    await this.run(
      async () => {
        await this.service.moveFolder(folder.id, Number(targetId));
        await this.loadFolders();
        return $localize`Folder ${folder.name} moved.`;
      },
      $localize`Could not move ${folder.name}. Try again.`,
    );
  }

  protected async moveDocument(document: DocumentSummary, targetId: string): Promise<void> {
    const folder = this.current();
    if (!folder || !targetId) return;
    const target = this.folders()?.find((candidate) => candidate.id === Number(targetId));
    await this.run(
      async () => {
        await this.service.moveDocument(document.id, Number(targetId));
        return target
          ? $localize`${document.name} moved to ${this.label(target)}.`
          : $localize`${document.name} moved to the folder.`;
      },
      $localize`Could not move ${document.name}. Try again.`,
    );
    this.movingDocument.set(null);
    await this.loadDocuments(folder.id);
  }

  /** Runs a folder action, closes its panel on success and shows the outcome. */
  private async run(action: () => Promise<string>, fallback: string): Promise<void> {
    this.working.set(true);
    this.error.set(null);
    this.notice.set(null);
    this.undo.set(null);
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
      this.error.set(errorMessage(error, $localize`Could not load the folders. Try again.`));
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
        const reason = errorMessage(error, '');
        failed.push(reason ? `${file.name} (${reason})` : file.name);
      }
    }
    this.uploading.set(false);
    if (failed.length)
      this.error.set($localize`Could not upload ${failed.join(', ')}:files:. Try again.`);
    const uploaded = files.length - failed.length;
    if (uploaded) {
      this.notice.set(
        uploaded === 1 ? $localize`1 file uploaded.` : $localize`${uploaded} files uploaded.`,
      );
    }
    await this.loadDocuments(folder.id);
  }

  /** Loads what the open folder or section lists besides its folders. */
  private load(folderId: number | null, section: Section): void {
    if (folderId !== null) void this.loadDocuments(folderId);
    else if (section === 'shared') void this.loadDocuments(null);
    else if (section === 'trash') void this.loadTrash();
    else if (section === 'drives') this.documents.set([]);
  }

  /** The documents of a folder, or with null those shared with the user on their own. */
  private async loadDocuments(folderId: number | null): Promise<void> {
    try {
      this.documents.set(
        await (folderId === null
          ? this.service.sharedDocuments()
          : this.service.documents(folderId)),
      );
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the documents. Try again.`));
    }
  }

  private async loadTrash(): Promise<void> {
    this.trash.set(null);
    try {
      this.trash.set(await this.service.trash());
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the trash. Try again.`));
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

type FolderPanel = 'new-drive' | 'new-folder' | 'move-folder' | 'grants';

type Section = 'mine' | 'shared' | 'drives' | 'trash';

/** Something in the trash, to restore it. */
interface Trashed {
  readonly kind: 'folder' | 'document';
  readonly id: number;
  readonly name: string;
}

function grantsError(error: unknown, name: string): string {
  if (error instanceof NoPermissionError) return $localize`You cannot share ${name}:name:.`;
  if (error instanceof DocumentNotFoundError) return $localize`${name}:name: no longer exists.`;
  return errorMessage(error, $localize`Could not load who can open ${name}. Try again.`);
}

function folderError(error: unknown, fallback: string): string {
  if (error instanceof NoPermissionError)
    return $localize`You do not have permission to do that here.`;
  if (error instanceof DocumentNotFoundError) return error.message;
  return errorMessage(error, fallback);
}

function deleteError(error: unknown, name: string): string {
  if (error instanceof NoPermissionError)
    return $localize`You cannot delete documents in this folder.`;
  if (error instanceof DocumentNotFoundError) return $localize`${name}:name: no longer exists.`;
  return errorMessage(error, $localize`Could not move ${name} to the trash. Try again.`);
}
