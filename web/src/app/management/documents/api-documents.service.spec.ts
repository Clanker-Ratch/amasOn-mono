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
});
