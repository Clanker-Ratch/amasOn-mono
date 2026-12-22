import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiDocumentsService } from './api-documents.service';
import { DocumentNotFoundError, NoPermissionError } from './documents.service';

describe('ApiDocumentsService', () => {
  let documents: ApiDocumentsService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiDocumentsService, provideHttpClient(), provideHttpClientTesting()],
    });
    documents = TestBed.inject(ApiDocumentsService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists the folders the user can view', async () => {
    const folders = documents.folders();
    const body = [{ id: 1, parent_id: null, name: 'Invoices', can_edit: false }];

    http.expectOne('/api/v1/folders').flush(body);

    expect(await folders).toEqual(body);
  });

  it('lists the documents of a folder by name', async () => {
    const list = documents.documents(4);
    const document = (id: number, name: string) => ({
      id,
      folder_id: 4,
      name,
      mime_type: 'application/pdf',
      size: 10,
      owner: 'sales@amason.com',
      created_at: '2026-12-15T09:00:00+01:00',
    });

    http
      .expectOne('/api/v1/folders/4/documents')
      .flush([document(1, 'b.pdf'), document(2, 'a.pdf')]);

    expect((await list).map((item) => item.name)).toEqual(['a.pdf', 'b.pdf']);
  });

  it.each([
    ['document', '/api/v1/documents/4'],
    ['folder', '/api/v1/folders/4'],
  ] as const)('renames a %s', async (kind, url) => {
    const renamed = documents.rename(kind, 4, 'New name');

    const request = http.expectOne({ method: 'PATCH', url });
    expect(request.request.body).toEqual({ name: 'New name' });
    request.flush(null);
    await renamed;
  });

  it('uploads a file as multipart with its folder', async () => {
    const file = new File(['%PDF'], 'offer.pdf', { type: 'application/pdf' });
    const upload = documents.upload(4, file);

    const request = http.expectOne({ method: 'POST', url: '/api/v1/documents' });
    const form = request.request.body as FormData;
    expect(form.get('folder_id')).toBe('4');
    expect((form.get('file') as File).name).toBe('offer.pdf');
    request.flush({ id: 5 });
    await upload;
  });

  it('turns a 403 on upload into a permission error', async () => {
    const upload = documents.upload(4, new File(['x'], 'x.txt'));

    http
      .expectOne('/api/v1/documents')
      .flush({ code: 'PERMISSION_DENIED', message: 'Forbidden' }, { status: 403, statusText: '' });

    await expect(upload).rejects.toBeInstanceOf(NoPermissionError);
  });

  it('downloads a document as a file', async () => {
    const download = documents.download(5);

    const request = http.expectOne('/api/v1/documents/5/download');
    expect(request.request.responseType).toBe('blob');
    request.flush(new Blob(['%PDF']));

    expect((await download).size).toBe(4);
  });

  it('deletes a document', async () => {
    const deleted = documents.delete(5);

    http
      .expectOne({ method: 'DELETE', url: '/api/v1/documents/5' })
      .flush(null, { status: 204, statusText: '' });

    await deleted;
  });

  it.each([
    [403, 'PERMISSION_DENIED', NoPermissionError],
    [404, 'NOT_FOUND', DocumentNotFoundError],
  ])('turns a %i on delete into its own error', async (status, code, type) => {
    const deleted = documents.delete(5);

    http
      .expectOne('/api/v1/documents/5')
      .flush({ code, message: 'Refused' }, { status, statusText: '' });

    await expect(deleted).rejects.toBeInstanceOf(type);
  });

  it('keeps the message of any other delete failure', async () => {
    const deleted = documents.delete(5);

    http
      .expectOne('/api/v1/documents/5')
      .flush({ code: 'INTERNAL', message: 'Storage is down' }, { status: 500, statusText: '' });

    await expect(deleted).rejects.toThrow('Storage is down');
  });

  it('creates a folder inside another one', async () => {
    const created = documents.createFolder(2, 'Contracts');

    const request = http.expectOne({ method: 'POST', url: '/api/v1/folders' });
    expect(request.request.body).toEqual({ parent_id: 2, name: 'Contracts' });
    request.flush({
      id: 9,
      parent_id: 2,
      name: 'Contracts',
      can_edit: true,
      drive: 'mine',
      owner: null,
    });

    expect((await created).id).toBe(9);
  });

  it('moves a folder to the trash', async () => {
    const deleted = documents.deleteFolder(2);

    http
      .expectOne({ method: 'DELETE', url: '/api/v1/folders/2' })
      .flush(null, { status: 403, statusText: '' });

    await expect(deleted).rejects.toBeInstanceOf(NoPermissionError);
  });

  it('lists the files shared on their own, by name', async () => {
    const shared = documents.sharedDocuments();

    http.expectOne({ method: 'GET', url: '/api/v1/documents/shared' }).flush([
      {
        id: 2,
        folder_id: 1,
        name: 'b.txt',
        mime_type: 'text/plain',
        size: 1,
        owner: 'x',
        created_at: '',
      },
      {
        id: 1,
        folder_id: 1,
        name: 'a.txt',
        mime_type: 'text/plain',
        size: 1,
        owner: 'x',
        created_at: '',
      },
    ]);

    expect((await shared).map((document) => document.name)).toEqual(['a.txt', 'b.txt']);
  });

  it('reads the trash', async () => {
    const trash = documents.trash();

    http.expectOne({ method: 'GET', url: '/api/v1/trash' }).flush({ folders: [], documents: [] });

    expect(await trash).toEqual({ folders: [], documents: [] });
  });

  it.each([
    ['folder', '/api/v1/trash/folders/4/restore'],
    ['document', '/api/v1/trash/documents/4/restore'],
  ] as const)('restores a %s from the trash', async (kind, url) => {
    const restored = documents.restore(kind, 4);

    http.expectOne({ method: 'POST', url }).flush(null, { status: 404, statusText: '' });

    await expect(restored).rejects.toBeInstanceOf(DocumentNotFoundError);
  });

  it('lists every department to share with', async () => {
    const departments = documents.departments();

    http.expectOne('/api/v1/documents/departments').flush([{ id: 1, name: 'Sales' }]);

    expect(await departments).toEqual([{ id: 1, name: 'Sales' }]);
  });

  it.each([
    ['moveDocument', '/api/v1/documents/5/move'],
    ['moveFolder', '/api/v1/folders/5/move'],
  ] as const)('%s sends the destination folder', async (method, url) => {
    const moved = documents[method](5, 3);

    const request = http.expectOne({ method: 'PATCH', url });
    expect(request.request.body).toEqual({ folder_id: 3 });
    request.flush(null, { status: 204, statusText: '' });

    await moved;
  });

  it('turns a 403 on a move into a permission error', async () => {
    const moved = documents.moveFolder(5, 3);

    http
      .expectOne('/api/v1/folders/5/move')
      .flush({ code: 'PERMISSION_DENIED', message: 'Forbidden' }, { status: 403, statusText: '' });

    await expect(moved).rejects.toBeInstanceOf(NoPermissionError);
  });

  it('lists the roles', async () => {
    const roles = documents.roles();

    http.expectOne('/api/v1/roles').flush([{ id: 7, name: 'Sales', department_id: 2 }]);

    expect(await roles).toEqual([{ id: 7, name: 'Sales', department_id: 2 }]);
  });

  it('grants a role access to a folder', async () => {
    const saved = documents.setPermission(2, 7, 'view');

    const request = http.expectOne({ method: 'PUT', url: '/api/v1/folders/2/permissions/7' });
    expect(request.request.body).toEqual({ access_level: 'view' });
    request.flush(null, { status: 204, statusText: '' });

    await saved;
  });

  it("reads a document's own permissions", async () => {
    const grants = documents.documentPermissions(9);

    http
      .expectOne({ method: 'GET', url: '/api/v1/documents/9/permissions' })
      .flush([{ role_id: 7, access_level: 'view' }]);

    expect(await grants).toEqual([{ role_id: 7, access_level: 'view' }]);
  });

  it("replaces a document's permissions with the whole list", async () => {
    const saved = documents.setDocumentPermissions(9, [{ role_id: 7, access_level: 'edit' }]);

    const request = http.expectOne({ method: 'PUT', url: '/api/v1/documents/9/permissions' });
    expect(request.request.body).toEqual({ permissions: [{ role_id: 7, access_level: 'edit' }] });
    request.flush(null, { status: 204, statusText: '' });

    await saved;
  });

  it.each([
    [403, NoPermissionError],
    [404, DocumentNotFoundError],
  ] as const)('turns a %i on document permissions into its error', async (status, type) => {
    const grants = documents.documentPermissions(9);

    http
      .expectOne('/api/v1/documents/9/permissions')
      .flush({ code: 'ERROR', message: 'No' }, { status, statusText: '' });

    await expect(grants).rejects.toBeInstanceOf(type);
  });

  it.each([
    ['folder', '/api/v1/folders/2/grants'],
    ['document', '/api/v1/documents/2/grants'],
  ] as const)('replaces the grants of a %s with the whole list', async (kind, url) => {
    const saved = documents.setGrants({ kind, id: 2, name: 'x' }, [
      { type: 'user', id: 7, name: 'Ana Ruiz', email: 'ana@amason.com', access_level: 'edit' },
      { type: 'company', id: null, name: null, access_level: 'view' },
    ]);

    const request = http.expectOne({ method: 'PUT', url });
    expect(request.request.body).toEqual({
      grants: [
        { type: 'user', id: 7, access_level: 'edit' },
        { type: 'company', id: null, access_level: 'view' },
      ],
    });
    request.flush(null, { status: 204, statusText: '' });

    await saved;
  });

  it('searches people by the text typed', async () => {
    const people = documents.searchPeople('ana r');

    const request = http.expectOne((req) => req.url === '/api/v1/documents/people');
    expect(request.request.params.get('q')).toBe('ana r');
    request.flush([{ id: 7, name: 'Ana Ruiz', email: 'ana@amason.com', department: null }]);

    expect((await people)[0].name).toBe('Ana Ruiz');
  });
});
