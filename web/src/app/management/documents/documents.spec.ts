import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { DocumentNotFoundError, DocumentsService, NoPermissionError } from './documents.service';
import { FakeDocumentsService } from './fake-documents.service';
import { fileKind } from './documents';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

describe('Documents page', () => {
  let harness: RouterTestingHarness;

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: DocumentsService, useClass: FakeDocumentsService },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string, url: string): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl(url);
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  const names = (page: HTMLElement, selector: string) =>
    Array.from(page.querySelectorAll(selector)).map((element) => element.textContent!.trim());

  /** Opens a "More" menu: the folder's, or a document's by its name. */
  async function openMenu(page: HTMLElement, documentName?: string): Promise<void> {
    const label = documentName ? `More actions for ${documentName}` : 'More folder actions';
    page.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!.click();
    await harness.fixture.whenStable();
  }

  it('shows the top-level folders the user can view, collapsed', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');

    expect(names(page, 'button.folder')).toEqual(['All folders', 'Company', 'Customers']);
    expect(names(page, '.document-list tbody .item-name')).toEqual(['Company', 'Customers']);
  });

  it('expands a folder in the tree', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');

    page.querySelector<HTMLButtonElement>('button[aria-label="Expand Customers"]')!.click();
    await harness.fixture.whenStable();

    expect(names(page, 'button.folder')).toEqual([
      'All folders',
      'Company',
      'Customers',
      'Bodegas Jerez',
      'Ferretería López',
    ]);
  });

  it('opens folders from the list and shows the path to them', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');
    const openItem = async (name: string) => {
      Array.from(page.querySelectorAll<HTMLButtonElement>('.folder-row button'))
        .find((button) => button.textContent!.includes(name))!
        .click();
      await settle();
    };

    await openItem('Customers');
    await openItem('Ferretería');

    expect(names(page, '.document-list tbody .item-name')).toEqual(['Framework agreement.txt']);
    expect(page.querySelector('button.folder.open')!.textContent).toContain('Ferretería');
    expect(names(page, '.breadcrumb li')).toEqual(['All folders', 'Customers', 'Ferretería López']);
  });

  it('hides the upload in a view-only folder', async () => {
    const page = await openAs('sales@amason.com', '/app/documents?folder=1');

    expect(page.querySelector('.drop-zone')).toBeNull();
    expect(page.textContent).toContain('View only');
    expect(names(page, '.document-list tbody .item-name')).toEqual(['Holiday calendar 2027.txt']);
  });

  it('uploads the files dropped on the folder', async () => {
    const page = await openAs('sales@amason.com', '/app/documents?folder=4');
    expect(page.textContent).toContain('This folder is empty');

    const drop = new Event('drop', { cancelable: true });
    Object.defineProperty(drop, 'dataTransfer', {
      value: { files: [new File(['a'], 'Order 12.txt'), new File(['b'], 'Order 13.txt')] },
    });
    page.querySelector('.drop-zone')!.dispatchEvent(drop);

    await vi.waitFor(() =>
      expect(names(page, '.document-list tbody .item-name')).toEqual([
        'Order 12.txt',
        'Order 13.txt',
      ]),
    );
    expect(drop.defaultPrevented).toBe(true);
    expect(page.querySelector('[role=status]')!.textContent).toContain('2 files uploaded');
  });

  it('downloads a document through the service', async () => {
    const createObjectURL = vi.fn(() => 'blob:test');
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() }));
    const page = await openAs('sales@amason.com', '/app/documents?folder=3');

    page.querySelector<HTMLButtonElement>('.document-list button')!.click();

    await vi.waitFor(() => expect(createObjectURL).toHaveBeenCalledOnce());
    vi.unstubAllGlobals();
  });

  describe('delete', () => {
    async function askToDelete(page: HTMLElement): Promise<void> {
      await openMenu(page, 'Framework agreement.txt');
      page.querySelector<HTMLButtonElement>('button.delete')!.click();
      await harness.fixture.whenStable();
    }

    const button = (page: HTMLElement, text: string) =>
      Array.from(page.querySelectorAll<HTMLButtonElement>('.confirm-delete button')).find(
        (candidate) => candidate.textContent!.trim() === text,
      )!;

    it('is not offered in a view-only folder', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=1');
      await openMenu(page, 'Holiday calendar 2027.txt');

      expect(names(page, '[role=menu] button')).toEqual(['Download']);
      expect(page.querySelector('button.delete')).toBeNull();
    });

    it('looks destructive, unlike Download, and keeps the full name reachable', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');
      await openMenu(page, 'Framework agreement.txt');

      expect(page.querySelector('button.delete')!.classList).toContain('danger-text');
      expect(page.querySelector('.document-name')!.getAttribute('title')).toBe(
        'Framework agreement.txt',
      );
    });

    it('asks first, naming the document, and cancelling sends nothing', async () => {
      const service = TestBed.inject(DocumentsService);
      const remove = vi.spyOn(service, 'delete');
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await askToDelete(page);
      expect(page.querySelector('.confirm-delete')!.textContent).toContain(
        'Delete Framework agreement.txt?',
      );
      expect(window.document.activeElement).toBe(button(page, 'Delete'));

      button(page, 'Cancel').click();
      await harness.fixture.whenStable();

      expect(remove).not.toHaveBeenCalled();
      expect(page.querySelector('.confirm-delete')).toBeNull();
      expect(names(page, '.document-list tbody .item-name')).toEqual(['Framework agreement.txt']);
    });

    it('deletes after confirming and refreshes the list', async () => {
      const service = TestBed.inject(DocumentsService);
      const remove = vi.spyOn(service, 'delete');
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await askToDelete(page);
      button(page, 'Delete').click();

      await vi.waitFor(() => expect(page.textContent).toContain('This folder is empty'));
      expect(remove).toHaveBeenCalledExactlyOnceWith(2);
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Framework agreement.txt deleted.',
      );
    });

    it.each([
      [new NoPermissionError(), 'You cannot delete documents in this folder.'],
      [new DocumentNotFoundError(), 'Framework agreement.txt no longer exists.'],
      [new Error('offline'), 'Could not delete Framework agreement.txt. Try again.'],
    ])('explains a failure (%s)', async (failure, message) => {
      const service = TestBed.inject(DocumentsService);
      vi.spyOn(service, 'delete').mockRejectedValue(failure);
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await askToDelete(page);
      button(page, 'Delete').click();

      await vi.waitFor(() =>
        expect(page.querySelector('[role=alert]')?.textContent).toContain(message),
      );
      expect(page.querySelector('.confirm-delete')).toBeNull();
    });
  });

  describe('folders', () => {
    const buttonNamed = (page: HTMLElement, text: string) =>
      Array.from(page.querySelectorAll<HTMLButtonElement>('button')).find(
        (candidate) => candidate.textContent!.trim() === text,
      );

    async function press(page: HTMLElement, text: string): Promise<void> {
      buttonNamed(page, text)!.click();
      await harness.fixture.whenStable();
    }

    it('offers create, delete and permissions only with their permissions', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      expect(buttonNamed(page, 'New folder')).toBeUndefined();
      expect(buttonNamed(page, 'Upload')).toBeUndefined();
      await openMenu(page);
      expect(buttonNamed(page, 'Delete folder')).toBeUndefined();
      expect(buttonNamed(page, 'Permissions')).toBeUndefined();
      expect(buttonNamed(page, 'Move folder')).toBeDefined();
    });

    it('offers no folder action in a view-only folder', async () => {
      const page = await openAs('administration@amason.com', '/app/documents?folder=5');
      if (page.querySelector('button[aria-label="More folder actions"]')) await openMenu(page);

      expect(buttonNamed(page, 'New folder')).toBeUndefined();
      expect(buttonNamed(page, 'Delete folder')).toBeUndefined();
      expect(buttonNamed(page, 'Move folder')).toBeUndefined();
    });

    it('creates a subfolder with the role picked and opens it', async () => {
      const service = TestBed.inject(DocumentsService);
      const create = vi.spyOn(service, 'createFolder');
      const page = await openAs('administration@amason.com', '/app/documents?folder=2');

      await press(page, 'New folder');
      await vi.waitFor(() => expect(page.querySelector('.folder-panel option')).not.toBeNull());
      const name = page.querySelector<HTMLInputElement>('.folder-panel input')!;
      name.value = 'Contracts';
      await press(page, 'Create');

      await vi.waitFor(() => expect(names(page, 'button.folder')).toContain('Contracts'));
      expect(create).toHaveBeenCalledExactlyOnceWith(2, 'Contracts', 4);
      expect(page.querySelector('button.folder.open')!.textContent).toContain('Contracts');
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Folder Contracts created.',
      );
    });

    it('explains that a folder with content cannot be deleted', async () => {
      const page = await openAs('administration@amason.com', '/app/documents?folder=2');

      await openMenu(page);
      await press(page, 'Delete folder');
      expect(page.querySelector('.folder-panel')!.textContent).toContain(
        'Delete the folder Customers?',
      );
      await press(page, 'Delete folder');

      await vi.waitFor(() =>
        expect(page.querySelector('[role=alert]')?.textContent).toContain(
          'Only an empty folder can be deleted',
        ),
      );
      expect(names(page, 'button.folder')).toContain('Customers');
    });

    it('deletes an empty folder', async () => {
      const page = await openAs('administration@amason.com', '/app/documents?folder=4');

      await openMenu(page);
      await press(page, 'Delete folder');
      await press(page, 'Delete folder');

      await vi.waitFor(() => expect(names(page, 'button.folder')).not.toContain('Bodegas Jerez'));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Folder Bodegas Jerez deleted.',
      );
    });

    it('moves a folder into another one it can edit', async () => {
      const service = TestBed.inject(DocumentsService);
      const move = vi.spyOn(service, 'moveFolder');
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await openMenu(page);
      await press(page, 'Move folder');
      const options = names(page, '.folder-panel option');
      expect(options).toEqual(['Bodegas Jerez']);
      await press(page, 'Move');

      await vi.waitFor(() => expect(move).toHaveBeenCalledExactlyOnceWith(3, 4));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Folder Ferretería López moved.',
      );
    });

    it('moves a document to another folder', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await openMenu(page, 'Framework agreement.txt');
      await press(page, 'Move');
      const target = page.querySelector<HTMLSelectElement>('.move-document select')!;
      target.value = '4';
      await press(page, 'Move');

      await vi.waitFor(() => expect(page.textContent).toContain('This folder is empty'));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Framework agreement.txt moved to Bodegas Jerez.',
      );
    });

    it('lets a head of department grant a role access to a folder', async () => {
      const service = TestBed.inject(DocumentsService);
      const grant = vi.spyOn(service, 'setPermission');
      const page = await openAs('administration@amason.com', '/app/documents?folder=1');

      await openMenu(page);
      await press(page, 'Permissions');
      await vi.waitFor(() =>
        expect(names(page, '.folder-panel option')).toContain('administration'),
      );
      await press(page, 'Save');

      await vi.waitFor(() => expect(grant).toHaveBeenCalledExactlyOnceWith(1, 4, 'view'));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'administration can now view Company.',
      );
    });
  });

  describe('document permissions', () => {
    const buttonLabelled = (page: HTMLElement, label: string) =>
      page.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);

    async function press(page: HTMLElement, text: string): Promise<void> {
      Array.from(page.querySelectorAll<HTMLButtonElement>('.folder-panel button'))
        .find((candidate) => candidate.textContent!.trim() === text)!
        .click();
      await harness.fixture.whenStable();
    }

    it('are offered only to heads of department and the administrator', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');
      await openMenu(page, 'Framework agreement.txt');

      expect(buttonLabelled(page, 'Permissions of Framework agreement.txt')).toBeNull();
    });

    it('gives a document a role of its own and saves the whole list', async () => {
      const service = TestBed.inject(DocumentsService);
      const save = vi.spyOn(service, 'setDocumentPermissions');
      const page = await openAs('administration@amason.com', '/app/documents?folder=1');

      await openMenu(page, 'Holiday calendar 2027.txt');
      buttonLabelled(page, 'Permissions of Holiday calendar 2027.txt')!.click();
      await vi.waitFor(() =>
        expect(page.querySelector('.folder-panel')!.textContent).toContain(
          'It uses the permissions of its folder',
        ),
      );
      await vi.waitFor(() =>
        expect(names(page, '.folder-panel option')).toContain('administration'),
      );
      await press(page, 'Add role');
      expect(names(page, '.grant-list li > span')).toEqual(['administration']);
      await press(page, 'Save');

      await vi.waitFor(() =>
        expect(save).toHaveBeenCalledExactlyOnceWith(1, [{ role_id: 4, access_level: 'view' }]),
      );
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Permissions of Holiday calendar 2027.txt saved.',
      );
    });

    it('returns a document to the permissions of its folder', async () => {
      const service = TestBed.inject(DocumentsService);
      await TestBed.inject(AuthService).login('administration@amason.com', 'secret');
      await service.setDocumentPermissions(1, [{ role_id: 4, access_level: 'edit' }]);
      const save = vi.spyOn(service, 'setDocumentPermissions');
      const page = await openAs('administration@amason.com', '/app/documents?folder=1');

      await openMenu(page, 'Holiday calendar 2027.txt');
      buttonLabelled(page, 'Permissions of Holiday calendar 2027.txt')!.click();
      await vi.waitFor(() =>
        expect(names(page, '.grant-list li > span')).toEqual(['administration']),
      );
      await press(page, 'Remove');
      expect(page.querySelector('.grant-list')).toBeNull();
      await press(page, 'Use folder permissions');

      await vi.waitFor(() => expect(save).toHaveBeenCalledExactlyOnceWith(1, []));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Holiday calendar 2027.txt now uses the permissions of its folder.',
      );
    });
  });

  it('closes a dialog with Escape without sending anything', async () => {
    const service = TestBed.inject(DocumentsService);
    const remove = vi.spyOn(service, 'delete');
    const page = await openAs('sales@amason.com', '/app/documents?folder=3');
    await openMenu(page, 'Framework agreement.txt');
    page.querySelector<HTMLButtonElement>('button.delete')!.click();
    await harness.fixture.whenStable();

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await harness.fixture.whenStable();

    expect(page.querySelector('[role=alertdialog]')).toBeNull();
    expect(remove).not.toHaveBeenCalled();
  });
});

describe('fileKind', () => {
  it.each([
    ['offer.pdf', 'application/pdf', 'PDF'],
    ['prices.xlsx', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'XLS'],
    ['export.csv', 'text/csv', 'CSV'],
    [
      'notes.docx',
      'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      'DOC',
    ],
    ['photo.jpg', 'image/jpeg', 'IMG'],
    ['backup.zip', 'application/zip', 'ZIP'],
    ['readme.txt', 'text/plain', 'TXT'],
    ['drawing.dwg', 'application/octet-stream', 'DWG'],
    ['scan.pdf', 'application/octet-stream', 'PDF'],
  ])('labels %s (%s) as %s', (name, mime, label) => {
    expect(fileKind({ name, mime_type: mime }).label).toBe(label);
  });
});
