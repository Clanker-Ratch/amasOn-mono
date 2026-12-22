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

  it('opens My drive, next to Shared with me, the shared drives and the trash', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');

    expect(names(page, 'button.folder')).toEqual([
      'My drive',
      'Shared with me',
      'Shared drives',
      'Company',
      'Customers',
      'Trash',
    ]);
    expect(names(page, '.breadcrumb li')).toEqual(['My drive']);
    expect(page.querySelector('button.folder.open')!.textContent).toContain('My drive');
    expect(page.textContent).toContain('This folder is empty');
  });

  it('expands a folder in the tree', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');

    page.querySelector<HTMLButtonElement>('button[aria-label="Expand Customers"]')!.click();
    await harness.fixture.whenStable();

    expect(names(page, 'button.folder')).toEqual([
      'My drive',
      'Shared with me',
      'Shared drives',
      'Company',
      'Customers',
      'Bodegas Jerez',
      'Ferretería López',
      'Trash',
    ]);
  });

  it('lists what others shared, with its owner, and opens it', async () => {
    const page = await openAs('sales@amason.com', '/app/documents?view=shared');

    expect(names(page, '.document-list tbody .item-name')).toEqual([
      'Budget 2027',
      'Expense policy.txt',
    ]);
    expect(names(page, '.folder-row .document-owner')).toEqual(['Marta Sanz']);
    page.querySelector<HTMLButtonElement>('.folder-row button')!.click();
    await settle();

    expect(names(page, '.breadcrumb li')).toEqual(['Shared with me', 'Budget 2027']);
    expect(names(page, '.document-list tbody .item-name')).toEqual(['Budget draft.txt']);
    expect(page.textContent).toContain('View only');
  });

  it('opens folders from the list and shows the path to them', async () => {
    const page = await openAs('sales@amason.com', '/app/documents?view=drives');
    expect(names(page, '.document-list tbody .item-name')).toEqual(['Company', 'Customers']);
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
    expect(names(page, '.breadcrumb li')).toEqual([
      'Shared drives',
      'Customers',
      'Ferretería López',
    ]);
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
    async function trash(page: HTMLElement): Promise<void> {
      await openMenu(page, 'Framework agreement.txt');
      page.querySelector<HTMLButtonElement>('button.delete')!.click();
      await harness.fixture.whenStable();
    }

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

    it('moves the document to the trash at once and can undo it', async () => {
      const service = TestBed.inject(DocumentsService);
      const remove = vi.spyOn(service, 'delete');
      const restore = vi.spyOn(service, 'restore');
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await trash(page);

      await vi.waitFor(() => expect(page.textContent).toContain('This folder is empty'));
      expect(remove).toHaveBeenCalledExactlyOnceWith(2);
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Framework agreement.txt moved to the trash.',
      );
      Array.from(page.querySelectorAll<HTMLButtonElement>('[role=status] button'))
        .find((button) => button.textContent!.trim() === 'Undo')!
        .click();

      await vi.waitFor(() =>
        expect(names(page, '.document-list tbody .item-name')).toEqual(['Framework agreement.txt']),
      );
      expect(restore).toHaveBeenCalledExactlyOnceWith('document', 2);
    });

    it.each([
      [new NoPermissionError(), 'You cannot delete documents in this folder.'],
      [new DocumentNotFoundError(), 'Framework agreement.txt no longer exists.'],
      [new Error('offline'), 'Could not move Framework agreement.txt to the trash. Try again.'],
    ])('explains a failure (%s)', async (failure, message) => {
      const service = TestBed.inject(DocumentsService);
      vi.spyOn(service, 'delete').mockRejectedValue(failure);
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      await trash(page);

      await vi.waitFor(() =>
        expect(page.querySelector('[role=alert]')?.textContent).toContain(message),
      );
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

    it('offers new folder, upload and the trash wherever the user can edit', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');

      expect(buttonNamed(page, 'New folder')).toBeDefined();
      expect(page.querySelector('label.upload')).not.toBeNull();
      await openMenu(page);
      expect(names(page, '[role=menu] button')).toEqual(['Rename', 'Move folder', 'Move to trash']);
    });

    it('offers no folder action in a view-only folder', async () => {
      const page = await openAs('administration@amason.com', '/app/documents?folder=5');
      if (page.querySelector('button[aria-label="More folder actions"]')) await openMenu(page);

      expect(buttonNamed(page, 'New folder')).toBeUndefined();
      expect(buttonNamed(page, 'Move to trash')).toBeUndefined();
      expect(buttonNamed(page, 'Move folder')).toBeUndefined();
    });

    it('shares My drive but never moves it to the trash', async () => {
      const page = await openAs('sales@amason.com', '/app/documents');

      await openMenu(page);

      expect(names(page, '[role=menu] button')).toEqual(['Share']);
    });

    it('creates a folder in My drive and opens it', async () => {
      const service = TestBed.inject(DocumentsService);
      const create = vi.spyOn(service, 'createFolder');
      const page = await openAs('sales@amason.com', '/app/documents');

      await press(page, 'New folder');
      expect(page.querySelector('.folder-panel h2')!.textContent).toContain(
        'New folder in My drive',
      );
      const name = page.querySelector<HTMLInputElement>('.folder-panel input')!;
      name.value = 'Contracts';
      await press(page, 'Create');

      await vi.waitFor(() => expect(names(page, 'button.folder')).toContain('Contracts'));
      expect(create).toHaveBeenCalledExactlyOnceWith(expect.any(Number), 'Contracts');
      expect(page.querySelector('button.folder.open')!.textContent).toContain('Contracts');
      expect(names(page, '.breadcrumb li')).toEqual(['My drive', 'Contracts']);
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Folder Contracts created.',
      );
    });

    it('leaves creating shared drives to the administrator', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?view=drives');

      expect(buttonNamed(page, 'New shared drive')).toBeUndefined();
    });

    it('moves a folder to the trash and restores it from there', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=4');

      await openMenu(page);
      await press(page, 'Move to trash');

      await vi.waitFor(() => expect(names(page, 'button.folder')).not.toContain('Bodegas Jerez'));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Bodegas Jerez moved to the trash.',
      );
      await press(page, 'Trash');
      await settle();
      expect(names(page, '.trash-list .item-name')).toEqual(['Bodegas Jerez']);
      page.querySelector<HTMLButtonElement>('button[aria-label="Restore Bodegas Jerez"]')!.click();

      await vi.waitFor(() => expect(page.textContent).toContain('The trash is empty'));
      expect(page.querySelector('[role=status]')!.textContent).toContain('Bodegas Jerez restored.');
    });

    async function rename(page: HTMLElement, name: string): Promise<void> {
      const input = page.querySelector<HTMLInputElement>('[role=dialog] input')!;
      input.value = name;
      await press(page.querySelector<HTMLElement>('[role=dialog]')!, 'Rename');
    }

    it('renames a file, refusing a name with a slash', async () => {
      const service = TestBed.inject(DocumentsService);
      const spy = vi.spyOn(service, 'rename');
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');
      await openMenu(page, 'Framework agreement.txt');
      page
        .querySelector<HTMLButtonElement>('button[aria-label="Rename Framework agreement.txt"]')!
        .click();
      await harness.fixture.whenStable();

      await rename(page, 'a/b');
      expect(page.querySelector('[role=alert]')!.textContent).toContain('without /');
      expect(spy).not.toHaveBeenCalled();

      await rename(page, ' Agreement 2027.txt ');
      await vi.waitFor(() =>
        expect(names(page, '.document-list tbody .item-name')).toEqual(['Agreement 2027.txt']),
      );
      expect(spy).toHaveBeenCalledExactlyOnceWith('document', 2, 'Agreement 2027.txt');
      expect(page.querySelector('[role=dialog]')).toBeNull();
    });

    it('renames the open folder', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');
      await openMenu(page);
      await press(page, 'Rename');

      await rename(page, 'Jerez wines');

      await vi.waitFor(() => expect(names(page, '.breadcrumb li').at(-1)).toBe('Jerez wines'));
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

    it('lets a head of department give a folder to one person found by name', async () => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      const service = TestBed.inject(DocumentsService);
      const save = vi.spyOn(service, 'setGrants');
      const page = await openAs('administration@amason.com', '/app/documents?folder=1');

      await openMenu(page);
      await press(page, 'Share');
      await vi.waitFor(() => expect(page.querySelector('.grant-list')).not.toBeNull());
      const search = page.querySelector<HTMLInputElement>('.person-search input')!;
      search.value = 'ana';
      search.dispatchEvent(new Event('input'));
      await vi.advanceTimersByTimeAsync(300);
      await vi.waitFor(() => expect(names(page, 'button.person span')).toEqual(['Ana Ruiz']));
      page.querySelector<HTMLButtonElement>('button.person')!.click();
      await harness.fixture.whenStable();
      expect(names(page, '.grantee')).toContain('Ana Ruiz ana.ruiz@amason.com');
      await press(page, 'Save');

      await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
      expect(save.mock.calls[0][1]).toContainEqual(
        expect.objectContaining({ type: 'user', id: 21, access_level: 'view' }),
      );
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Access to Company saved.',
      );
      vi.useRealTimers();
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

    async function choose(page: HTMLElement, mode: string): Promise<void> {
      const radio = page.querySelector<HTMLInputElement>(`.segmented input[value=${mode}]`)!;
      radio.click();
      await harness.fixture.whenStable();
    }

    it('in a shared drive, are offered only to heads of department and the administrator', async () => {
      const page = await openAs('sales@amason.com', '/app/documents?folder=3');
      await openMenu(page, 'Framework agreement.txt');

      expect(buttonLabelled(page, 'Share Framework agreement.txt')).toBeNull();
    });

    it('gives a document to a department and to everyone, and saves the whole list', async () => {
      const service = TestBed.inject(DocumentsService);
      const save = vi.spyOn(service, 'setGrants');
      const page = await openAs('administration@amason.com', '/app/documents?folder=1');

      await openMenu(page, 'Holiday calendar 2027.txt');
      buttonLabelled(page, 'Share Holiday calendar 2027.txt')!.click();
      await vi.waitFor(() =>
        expect(page.querySelector('.folder-panel')!.textContent).toContain('Same as its folder'),
      );
      await choose(page, 'department');
      await vi.waitFor(() =>
        expect(names(page, '.folder-panel option')).toContain('administration'),
      );
      page.querySelector<HTMLSelectElement>('.add-grant select')!.value = '2';
      await press(page, 'Add department');
      await choose(page, 'company');
      await press(page, 'Add everyone in the company');
      expect(names(page, '.grantee')).toEqual([
        'Everyone in administration',
        'Everyone in the company',
      ]);
      await press(page, 'Save');

      await vi.waitFor(() =>
        expect(save).toHaveBeenCalledExactlyOnceWith(
          { kind: 'document', id: 1, name: 'Holiday calendar 2027.txt' },
          [
            { type: 'department', id: 2, name: 'administration', access_level: 'view' },
            { type: 'company', id: null, name: null, access_level: 'view' },
          ],
        ),
      );
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Access to Holiday calendar 2027.txt saved.',
      );
    });

    it('returns a document to the access of its folder', async () => {
      const service = TestBed.inject(DocumentsService);
      await TestBed.inject(AuthService).login('administration@amason.com', 'secret');
      const target = { kind: 'document', id: 1, name: 'Holiday calendar 2027.txt' } as const;
      await service.setGrants(target, [
        { type: 'company', id: null, name: null, access_level: 'edit' },
      ]);
      const save = vi.spyOn(service, 'setGrants');
      const page = await openAs('administration@amason.com', '/app/documents?folder=1');

      await openMenu(page, 'Holiday calendar 2027.txt');
      buttonLabelled(page, 'Share Holiday calendar 2027.txt')!.click();
      await vi.waitFor(() => expect(names(page, '.grantee')).toEqual(['Everyone in the company']));
      await press(page, 'Same as folder');

      await vi.waitFor(() => expect(save).toHaveBeenCalledExactlyOnceWith(target, []));
      expect(page.querySelector('[role=status]')!.textContent).toContain(
        'Holiday calendar 2027.txt now uses the access of its folder.',
      );
    });
  });

  it('closes a dialog with Escape without sending anything', async () => {
    const service = TestBed.inject(DocumentsService);
    const move = vi.spyOn(service, 'moveDocument');
    const page = await openAs('sales@amason.com', '/app/documents?folder=3');
    await openMenu(page, 'Framework agreement.txt');
    page
      .querySelector<HTMLButtonElement>('button[aria-label="Move Framework agreement.txt"]')!
      .click();
    await harness.fixture.whenStable();
    expect(page.querySelector('[role=dialog]')).not.toBeNull();

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await harness.fixture.whenStable();

    expect(page.querySelector('[role=dialog]')).toBeNull();
    expect(move).not.toHaveBeenCalled();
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
