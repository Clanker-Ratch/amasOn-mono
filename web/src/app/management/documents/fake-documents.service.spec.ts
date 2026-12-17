import { TestBed } from '@angular/core/testing';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import {
  DocumentNotFoundError,
  folderTree,
  formatSize,
  moveTargets,
  NoPermissionError,
} from './documents.service';
import { FakeDocumentsService } from './fake-documents.service';

describe('FakeDocumentsService', () => {
  let auth: AuthService;
  let documents: FakeDocumentsService;

  beforeEach(() => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [{ provide: AuthService, useClass: FakeAuthService }, FakeDocumentsService],
    });
    auth = TestBed.inject(AuthService);
    documents = TestBed.inject(FakeDocumentsService);
  });

  it('lists only the folders the department can view, with edit permission', async () => {
    await auth.login('sales@amason.com', 'secret');

    const folders = await documents.folders();

    expect(folders.map((folder) => folder.name)).toEqual([
      'Company',
      'Customers',
      'Ferretería López',
      'Bodegas Jerez',
    ]);
    expect(folders.find((folder) => folder.name === 'Company')!.can_edit).toBe(false);
    expect(folders.find((folder) => folder.name === 'Customers')!.can_edit).toBe(true);
  });

  it("keeps accounting's invoices away from sales", async () => {
    await auth.login('sales@amason.com', 'secret');

    await expect(documents.documents(6)).rejects.toThrow('does not exist');
    await expect(documents.download(3)).rejects.toThrow('does not exist');
  });

  it('uploads a file and downloads the same content', async () => {
    await auth.login('sales@amason.com', 'secret');

    await documents.upload(4, new File(['Price list'], 'Prices.txt', { type: 'text/plain' }));

    const [uploaded] = await documents.documents(4);
    expect(uploaded).toMatchObject({ name: 'Prices.txt', size: 10, owner: 'sales@amason.com' });
    expect(await (await documents.download(uploaded.id)).text()).toBe('Price list');
  });

  it('refuses an upload to a view-only folder', async () => {
    await auth.login('sales@amason.com', 'secret');

    await expect(documents.upload(1, new File(['x'], 'x.txt'))).rejects.toBeInstanceOf(
      NoPermissionError,
    );
  });

  it('deletes a document from a folder it can edit', async () => {
    await auth.login('sales@amason.com', 'secret');

    await documents.delete(2);

    expect(await documents.documents(3)).toEqual([]);
    await expect(documents.delete(2)).rejects.toBeInstanceOf(DocumentNotFoundError);
  });

  it('refuses a delete in a view-only folder', async () => {
    await auth.login('sales@amason.com', 'secret');

    await expect(documents.delete(1)).rejects.toBeInstanceOf(NoPermissionError);
    expect(await documents.documents(1)).toHaveLength(1);
  });

  it('answers a document in a folder it cannot view as missing', async () => {
    await auth.login('sales@amason.com', 'secret');

    await expect(documents.delete(3)).rejects.toBeInstanceOf(DocumentNotFoundError);
  });
});

describe('folderTree', () => {
  it('nests subfolders and keeps orphans reachable at the top', () => {
    const tree = folderTree([
      { id: 1, parent_id: null, name: 'B', can_edit: false },
      { id: 2, parent_id: 1, name: 'Child', can_edit: false },
      { id: 3, parent_id: 99, name: 'A', can_edit: true },
    ]);

    expect(tree.map((node) => node.name)).toEqual(['A', 'B']);
    expect(tree[1].children.map((node) => node.name)).toEqual(['Child']);
  });
});

describe('formatSize', () => {
  it.each([
    [0, '0 bytes'],
    [2048, '2 KB'],
    [1_572_864, '1.5 MB'],
  ])('shows %i as %s', (bytes, text) => {
    expect(formatSize(bytes)).toBe(text);
  });
});

describe('moveTargets', () => {
  it('offers only editable folders outside the folder and its current parent', () => {
    const folders = [
      { id: 1, parent_id: null, name: 'Root', can_edit: true },
      { id: 2, parent_id: 1, name: 'Moving', can_edit: true },
      { id: 3, parent_id: 2, name: 'Child', can_edit: true },
      { id: 4, parent_id: 3, name: 'Grandchild', can_edit: true },
      { id: 5, parent_id: 1, name: 'Sibling', can_edit: true },
      { id: 6, parent_id: null, name: 'Read only', can_edit: false },
    ];

    expect(moveTargets(folders, folders[1]).map((folder) => folder.name)).toEqual(['Sibling']);
  });
});

describe('FakeDocumentsService folders', () => {
  beforeEach(() => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [FakeDocumentsService, { provide: AuthService, useClass: FakeAuthService }],
    });
  });

  it('lists roles only for heads of department and the administrator', async () => {
    const auth = TestBed.inject(AuthService);
    const documents = TestBed.inject(FakeDocumentsService);

    await auth.login('sales@amason.com', 'secret');
    await expect(documents.roles()).rejects.toBeInstanceOf(NoPermissionError);

    await auth.login('administration@amason.com', 'secret');
    expect((await documents.roles()).map((role) => role.name)).toEqual(['administration']);
  });

  it('never moves a folder into its own subfolder', async () => {
    await TestBed.inject(AuthService).login('sales@amason.com', 'secret');
    const documents = TestBed.inject(FakeDocumentsService);

    await expect(documents.moveFolder(2, 3)).rejects.toThrow('into itself or a subfolder');
  });

  it('keeps the own permissions of a document until they are emptied', async () => {
    await TestBed.inject(AuthService).login('administration@amason.com', 'secret');
    const documents = TestBed.inject(FakeDocumentsService);

    expect(await documents.documentPermissions(1)).toEqual([]);
    await documents.setDocumentPermissions(1, [{ role_id: 2, access_level: 'view' }]);
    expect(await documents.documentPermissions(1)).toEqual([{ role_id: 2, access_level: 'view' }]);
    await documents.setDocumentPermissions(1, []);
    expect(await documents.documentPermissions(1)).toEqual([]);
  });

  it('lets only heads of department and the administrator see document permissions', async () => {
    await TestBed.inject(AuthService).login('sales@amason.com', 'secret');
    const documents = TestBed.inject(FakeDocumentsService);

    await expect(documents.documentPermissions(2)).rejects.toBeInstanceOf(NoPermissionError);
  });

  it('refuses the same role twice on a document', async () => {
    await TestBed.inject(AuthService).login('administration@amason.com', 'secret');
    const documents = TestBed.inject(FakeDocumentsService);

    await expect(
      documents.setDocumentPermissions(1, [
        { role_id: 2, access_level: 'view' },
        { role_id: 2, access_level: 'edit' },
      ]),
    ).rejects.toThrow('only once');
  });
});
